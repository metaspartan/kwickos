package main

import (
	"archive/tar"
	"archive/zip"
	"compress/bzip2"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"path"
	"path/filepath"
	"strings"
	"sync/atomic"
	"time"

	"github.com/klauspost/compress/zstd"
)

var httpClient = &http.Client{Timeout: 0, Transport: &http.Transport{Proxy: http.ProxyFromEnvironment, TLSClientConfig: pqTLSConfig(), ForceAttemptHTTP2: true, TLSHandshakeTimeout: 30 * time.Second, ResponseHeaderTimeout: 60 * time.Second}}

type progress struct {
	total, done int64
	last        time.Time
	lastFile    time.Time
	label       string
	tty         bool
}

func (p *progress) Write(b []byte) (int, error) {
	p.done += int64(len(b))
	if time.Since(p.lastFile) > 500*time.Millisecond {
		p.lastFile = time.Now()
		setInstallProgress("downloading", p.label, p.done, p.total, "")
	}
	if p.tty && time.Since(p.last) > 200*time.Millisecond {
		p.last = time.Now()
		if p.total > 0 {
			fmt.Fprintf(os.Stderr, "\r  %s %5.1f%% of %s", p.label, float64(p.done)*100/float64(p.total), humanBytes(p.total))
		} else {
			fmt.Fprintf(os.Stderr, "\r  %s %s", p.label, humanBytes(p.done))
		}
	}
	return len(b), nil
}

func humanBytes(n int64) string {
	f := float64(n)
	for _, u := range []string{"B", "KB", "MB", "GB"} {
		if f < 1024 || u == "GB" {
			if u == "B" {
				return fmt.Sprintf("%d B", n)
			}
			return fmt.Sprintf("%.1f %s", f, u)
		}
		f /= 1024
	}
	return ""
}

func download(url, want string, size int64, dest string) error {
	want = strings.ToLower(want)
	if len(want) != 64 {
		return fmt.Errorf("refusing to download %s without a pinned sha256", url)
	}
	if err := os.MkdirAll(filepath.Dir(dest), 0o755); err != nil {
		return err
	}
	if f, err := os.Open(dest); err == nil {
		h := sha256.New()
		io.Copy(h, f)
		f.Close()
		if hex.EncodeToString(h.Sum(nil)) == want {
			return nil
		}
		os.Remove(dest)
	}
	if offlineMode() {
		return netError{"offline", fmt.Sprintf("offline mode (%s=1): %s is not in the download cache; turn offline mode off to download it", offlineEnv, path.Base(url)), nil}
	}
	have := int64(0)
	if st, err := os.Stat(dest + ".part"); err == nil {
		have = st.Size()
	}
	if size > 0 {
		if err := ensureSpace(filepath.Dir(dest), size-have, path.Base(url)); err != nil {
			return err
		}
	}
	var lastErr error
	for attempt := 0; attempt < downloadAttempts; attempt++ {
		if attempt > 0 {
			d := backoff(attempt-1, time.Second, 30*time.Second)
			say("  %v; retrying in %s (attempt %d of %d)", lastErr, d.Round(time.Second), attempt+1, downloadAttempts)
			backoffSleep(d)
		}
		lastErr = downloadOnce(url, want, size, dest)
		if lastErr == nil {
			return nil
		}
		var hm hashMismatch
		if errors.As(lastErr, &hm) || !retryable(lastErr) {
			return lastErr
		}
	}
	if exists(dest + ".part") {
		return fmt.Errorf("%v; the partial download is kept and continues next time", lastErr)
	}
	return lastErr
}

var (
	downloadAttempts = 5
	stallTimeout     = 90 * time.Second
)

type hashMismatch struct{ url, got, want string }

func (h hashMismatch) Error() string {
	return fmt.Sprintf("sha256 mismatch for %s: got %s, want %s; nothing was installed", h.url, h.got, h.want)
}

type stallReader struct {
	r     io.Reader
	timer *time.Timer
	d     time.Duration
}

func (s *stallReader) Read(b []byte) (int, error) {
	n, err := s.r.Read(b)
	if n > 0 {
		s.timer.Reset(s.d)
	}
	return n, err
}

func downloadOnce(url, want string, size int64, dest string) error {
	part := dest + ".part"
	var off int64
	if st, err := os.Lstat(part); err == nil {
		if st.Mode().IsRegular() && (size <= 0 || st.Size() < size) {
			off = st.Size()
		} else {
			os.Remove(part)
		}
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	req, err := http.NewRequestWithContext(ctx, "GET", url, nil)
	if err != nil {
		return err
	}
	req.Header.Set("User-Agent", "kwick-agents/"+version)
	if off > 0 {
		req.Header.Set("Range", fmt.Sprintf("bytes=%d-", off))
	}
	var stalled atomic.Bool
	timer := time.AfterFunc(stallTimeout, func() { stalled.Store(true); cancel() })
	defer timer.Stop()
	resp, err := httpClient.Do(req)
	if err != nil {
		if stalled.Load() {
			return netError{"timeout", fmt.Sprintf("the download from %s stalled", req.URL.Host), err}
		}
		return classifyNetErr(url, err)
	}
	defer resp.Body.Close()
	flags := os.O_CREATE | os.O_WRONLY
	switch resp.StatusCode {
	case 206:
		flags |= os.O_APPEND
	case 200:
		flags |= os.O_TRUNC
		off = 0
	case 416:
		os.Remove(part)
		return netError{"reset", "the server rejected the resume request; starting over", nil}
	default:
		return httpStatusErr{resp.StatusCode, fmt.Sprintf("download failed: %s returned %s", url, resp.Status)}
	}
	h := sha256.New()
	if off > 0 {
		pf, err := os.Open(part)
		if err != nil {
			return err
		}
		_, err = io.Copy(h, pf)
		pf.Close()
		if err != nil {
			return err
		}
		say("  resuming %s at %s", path.Base(url), humanBytes(off))
	}
	f, err := os.OpenFile(part, flags, 0o644)
	if err != nil {
		return friendlyWriteErr(part, err)
	}
	total := resp.ContentLength
	if total > 0 {
		total += off
	} else {
		total = size
	}
	p := &progress{total: total, done: off, label: path.Base(url), tty: isTerminal(2)}
	_, err = io.Copy(io.MultiWriter(f, h, p), &stallReader{r: resp.Body, timer: timer, d: stallTimeout})
	if p.tty {
		fmt.Fprint(os.Stderr, "\r\033[K")
	}
	if err == nil {
		err = f.Sync()
	}
	cerr := f.Close()
	if err != nil {
		if isNoSpace(err) {
			os.Remove(part)
			return friendlyWriteErr(part, err)
		}
		if stalled.Load() {
			return netError{"timeout", fmt.Sprintf("the download from %s stalled for %s", req.URL.Host, stallTimeout), err}
		}
		return classifyNetErr(url, err)
	}
	if cerr != nil {
		return friendlyWriteErr(part, cerr)
	}
	got := hex.EncodeToString(h.Sum(nil))
	if got != want {
		os.Remove(part)
		return hashMismatch{url, got, want}
	}
	return os.Rename(part, dest)
}

var fetchAttempts = 3

func fetchText(url string, limit int64) (string, error) {
	if offlineMode() {
		return "", netError{"offline", fmt.Sprintf("offline mode (%s=1): not fetching %s", offlineEnv, url), nil}
	}
	var lastErr error
	for attempt := 0; attempt < fetchAttempts; attempt++ {
		if attempt > 0 {
			backoffSleep(backoff(attempt-1, time.Second, 10*time.Second))
		}
		var s string
		s, lastErr = fetchTextOnce(url, limit)
		if lastErr == nil {
			return s, nil
		}
		if !retryable(lastErr) {
			break
		}
	}
	return "", lastErr
}

func fetchTextOnce(url string, limit int64) (string, error) {
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return "", err
	}
	req.Header.Set("User-Agent", "kwick-agents/"+version)
	hfAuth(req)
	c := &http.Client{Timeout: 60 * time.Second}
	resp, err := c.Do(req)
	if err != nil {
		return "", classifyNetErr(url, err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != 200 {
		return "", httpStatusErr{resp.StatusCode, fmt.Sprintf("%s returned %s", url, resp.Status)}
	}
	b, err := io.ReadAll(io.LimitReader(resp.Body, limit))
	if err != nil {
		return "", classifyNetErr(url, err)
	}
	return string(b), nil
}

func safeJoin(root, rel string) (string, error) {
	rel = path.Clean("/" + strings.ReplaceAll(rel, "\\", "/"))
	if rel == "/" {
		return root, nil
	}
	return filepath.Join(root, filepath.FromSlash(rel[1:])), nil
}

func stripRename(name string, strip int, rename map[string]string) (string, bool) {
	name = strings.TrimPrefix(path.Clean("/"+name), "/")
	if name == "" || name == "." {
		return "", false
	}
	parts := strings.Split(name, "/")
	if len(parts) <= strip {
		return "", false
	}
	rel := strings.Join(parts[strip:], "/")
	if r, ok := rename[rel]; ok {
		rel = r
	}
	return rel, true
}

func extract(archive, format, dest string, strip int, rename map[string]string) error {
	if err := os.MkdirAll(dest, 0o755); err != nil {
		return err
	}
	if format == "zip" {
		return extractZip(archive, dest, strip, rename)
	}
	f, err := os.Open(archive)
	if err != nil {
		return err
	}
	defer f.Close()
	var r io.Reader
	switch format {
	case "tar.gz", "tgz":
		gz, err := gzip.NewReader(f)
		if err != nil {
			return err
		}
		defer gz.Close()
		r = gz
	case "tar.bz2":
		r = bzip2.NewReader(f)
	case "tar.zst":
		zr, err := zstd.NewReader(f)
		if err != nil {
			return err
		}
		defer zr.Close()
		r = zr
	case "tar":
		r = f
	default:
		return fmt.Errorf("unknown archive format %q", format)
	}
	tr := tar.NewReader(r)
	type link struct{ path, target string }
	var hard []link
	for {
		h, err := tr.Next()
		if err == io.EOF {
			break
		}
		if err != nil {
			return fmt.Errorf("reading %s: %v", filepath.Base(archive), err)
		}
		rel, ok := stripRename(h.Name, strip, rename)
		if !ok {
			continue
		}
		p, _ := safeJoin(dest, rel)
		mode := os.FileMode(h.Mode).Perm() | 0o200
		switch h.Typeflag {
		case tar.TypeDir:
			if err := os.MkdirAll(p, mode|0o700); err != nil {
				return err
			}
		case tar.TypeReg:
			if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
				return err
			}
			os.Remove(p)
			w, err := os.OpenFile(p, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, mode)
			if err != nil {
				return err
			}
			if _, err := io.Copy(w, tr); err != nil {
				w.Close()
				return err
			}
			if err := w.Close(); err != nil {
				return err
			}
		case tar.TypeSymlink:
			t := h.Linkname
			if filepath.IsAbs(t) {
				continue
			}
			resolved := path.Clean(path.Join(path.Dir("/"+rel), t))
			if strings.HasPrefix(resolved, "/..") {
				continue
			}
			os.MkdirAll(filepath.Dir(p), 0o755)
			os.Remove(p)
			if err := os.Symlink(t, p); err != nil {
				return err
			}
		case tar.TypeLink:
			trel, ok := stripRename(h.Linkname, strip, rename)
			if ok {
				hard = append(hard, link{p, trel})
			}
		}
	}
	for _, l := range hard {
		src, _ := safeJoin(dest, l.target)
		os.Remove(l.path)
		if err := os.Link(src, l.path); err != nil {
			return err
		}
	}
	return nil
}

func extractZip(archive, dest string, strip int, rename map[string]string) error {
	zr, err := zip.OpenReader(archive)
	if err != nil {
		return err
	}
	defer zr.Close()
	for _, f := range zr.File {
		rel, ok := stripRename(f.Name, strip, rename)
		if !ok {
			continue
		}
		p, _ := safeJoin(dest, rel)
		if f.FileInfo().IsDir() {
			os.MkdirAll(p, 0o755)
			continue
		}
		mode := f.Mode()
		if mode&os.ModeSymlink != 0 {
			rc, err := f.Open()
			if err != nil {
				return err
			}
			t, _ := io.ReadAll(io.LimitReader(rc, 4096))
			rc.Close()
			if filepath.IsAbs(string(t)) {
				continue
			}
			os.MkdirAll(filepath.Dir(p), 0o755)
			os.Remove(p)
			if err := os.Symlink(string(t), p); err != nil {
				return err
			}
			continue
		}
		perm := mode.Perm() | 0o200
		if perm&0o111 == 0 && perm&0o400 == 0 {
			perm = 0o644
		}
		os.MkdirAll(filepath.Dir(p), 0o755)
		rc, err := f.Open()
		if err != nil {
			return err
		}
		os.Remove(p)
		w, err := os.OpenFile(p, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, perm)
		if err != nil {
			rc.Close()
			return err
		}
		_, err = io.Copy(w, rc)
		rc.Close()
		if cerr := w.Close(); err == nil {
			err = cerr
		}
		if err != nil {
			return err
		}
	}
	return nil
}
