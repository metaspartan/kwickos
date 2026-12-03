package main

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"testing"
	"time"
)

func noBackoff(t *testing.T) {
	t.Helper()
	backoffSleep = func(time.Duration) {}
	t.Cleanup(func() { backoffSleep = time.Sleep })
}

func payload(n int) ([]byte, string) {
	b := bytes.Repeat([]byte("kwick-agents "), n)
	s := sha256.Sum256(b)
	return b, hex.EncodeToString(s[:])
}

func TestDownloadRetriesFlakyServer(t *testing.T) {
	h := testEnv(t)
	noBackoff(t)
	data, sum := payload(1000)
	var n atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if n.Add(1) <= 2 {
			w.WriteHeader(503)
			return
		}
		w.Write(data)
	}))
	defer srv.Close()
	dest := filepath.Join(h, "dl", sum)
	if err := download(srv.URL+"/a.tar.gz", sum, int64(len(data)), dest); err != nil {
		t.Fatal(err)
	}
	if n.Load() != 3 {
		t.Fatalf("requests %d", n.Load())
	}
	if b, _ := os.ReadFile(dest); !bytes.Equal(b, data) {
		t.Fatal("content")
	}
}

func TestDownloadResumesAfterDrop(t *testing.T) {
	h := testEnv(t)
	noBackoff(t)
	data, sum := payload(20000)
	var ranges []string
	var mu sync.Mutex
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		mu.Lock()
		ranges = append(ranges, r.Header.Get("Range"))
		first := len(ranges) == 1
		mu.Unlock()
		if first {
			w.Header().Set("Content-Length", strconv.Itoa(len(data)))
			w.Write(data[:len(data)/2])
			w.(http.Flusher).Flush()
			panic(http.ErrAbortHandler)
		}
		var off int
		fmt.Sscanf(r.Header.Get("Range"), "bytes=%d-", &off)
		w.Header().Set("Content-Range", fmt.Sprintf("bytes %d-%d/%d", off, len(data)-1, len(data)))
		w.Header().Set("Content-Length", strconv.Itoa(len(data)-off))
		w.WriteHeader(206)
		w.Write(data[off:])
	}))
	defer srv.Close()
	dest := filepath.Join(h, "dl", sum)
	if err := download(srv.URL+"/b", sum, int64(len(data)), dest); err != nil {
		t.Fatal(err)
	}
	if len(ranges) != 2 || ranges[0] != "" || !strings.HasPrefix(ranges[1], "bytes=") || ranges[1] == "bytes=0-" {
		t.Fatalf("ranges %q", ranges)
	}
	if b, _ := os.ReadFile(dest); !bytes.Equal(b, data) {
		t.Fatal("resumed content differs")
	}
	if exists(dest + ".part") {
		t.Fatal("part left behind")
	}
}

func TestDownloadChecksumMismatchIsFinal(t *testing.T) {
	h := testEnv(t)
	noBackoff(t)
	var n atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		n.Add(1)
		w.Write([]byte("tampered"))
	}))
	defer srv.Close()
	_, sum := payload(10)
	dest := filepath.Join(h, "dl", sum)
	err := download(srv.URL, sum, 0, dest)
	var hm hashMismatch
	if !errors.As(err, &hm) || n.Load() != 1 || exists(dest) || exists(dest+".part") {
		t.Fatalf("%v requests=%d", err, n.Load())
	}
}

func TestDownloadStallTimesOutAndRetries(t *testing.T) {
	h := testEnv(t)
	noBackoff(t)
	old := stallTimeout
	stallTimeout = 200 * time.Millisecond
	defer func() { stallTimeout = old }()
	data, sum := payload(500)
	var n atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if n.Add(1) == 1 {
			w.Header().Set("Content-Length", strconv.Itoa(len(data)))
			w.Write(data[:10])
			w.(http.Flusher).Flush()
			select {
			case <-r.Context().Done():
			case <-time.After(5 * time.Second):
			}
			return
		}
		w.Write(data)
	}))
	defer srv.Close()
	start := time.Now()
	if err := download(srv.URL, sum, int64(len(data)), filepath.Join(h, "dl", sum)); err != nil {
		t.Fatal(err)
	}
	if time.Since(start) > 4*time.Second || n.Load() < 2 {
		t.Fatalf("took %s, %d requests", time.Since(start), n.Load())
	}
}

func TestDownloadNotFoundIsNotRetried(t *testing.T) {
	h := testEnv(t)
	noBackoff(t)
	var n atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		n.Add(1)
		w.WriteHeader(404)
	}))
	defer srv.Close()
	_, sum := payload(3)
	if err := download(srv.URL, sum, 0, filepath.Join(h, sum)); err == nil || n.Load() != 1 {
		t.Fatalf("%v %d", err, n.Load())
	}
}

func TestDownloadOfflineAndDiskFull(t *testing.T) {
	h := testEnv(t)
	noBackoff(t)
	var n atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { n.Add(1) }))
	defer srv.Close()
	_, sum := payload(3)
	t.Setenv(offlineEnv, "1")
	if err := download(srv.URL, sum, 10, filepath.Join(h, sum)); err == nil || !strings.Contains(err.Error(), "offline mode") {
		t.Fatalf("%v", err)
	}
	if _, err := fetchText(srv.URL, 10); err == nil {
		t.Fatal("fetchText in offline mode")
	}
	t.Setenv(offlineEnv, "")
	statfsFree = func(string) (int64, error) { return 1 << 20, nil }
	defer func() { statfsFree = defaultStatfs }()
	if err := download(srv.URL, sum, 500<<20, filepath.Join(h, sum)); err == nil || !strings.Contains(err.Error(), "not enough free space") {
		t.Fatalf("%v", err)
	}
	if n.Load() != 0 {
		t.Fatal("no request expected")
	}
}

func TestClassifyNetErrOffline(t *testing.T) {
	dir := t.TempDir()
	route := filepath.Join(dir, "route")
	os.WriteFile(route, []byte("Iface\tDestination\tGateway\nlo\t0000007F\t00000000\n"), 0o644)
	old := routeFiles
	routeFiles = []string{route}
	defer func() { routeFiles = old }()
	err := classifyNetErr("https://example.invalid/x", &net.DNSError{Err: "no such host", Name: "example.invalid"})
	var ne netError
	if !errors.As(err, &ne) || ne.kind != "offline" || retryable(err) {
		t.Fatalf("%v", err)
	}
	os.WriteFile(route, []byte("Iface\tDestination\tGateway\neth0\t00000000\t0101A8C0\n"), 0o644)
	err = classifyNetErr("https://example.invalid/x", &net.DNSError{Err: "no such host", Name: "example.invalid"})
	if !errors.As(err, &ne) || ne.kind != "dns" || !retryable(err) {
		t.Fatalf("%v", err)
	}
	if !retryable(httpStatusErr{503, ""}) || retryable(httpStatusErr{404, ""}) || !retryable(httpStatusErr{429, ""}) {
		t.Fatal("status retry rules")
	}
}

func TestBackoffGrowsAndCaps(t *testing.T) {
	prev := time.Duration(0)
	for i := 0; i < 4; i++ {
		d := backoff(i, time.Second, 30*time.Second)
		if d < prev || d > 30*time.Second {
			t.Fatalf("attempt %d: %s after %s", i, d, prev)
		}
		prev = d
	}
	if d := backoff(20, time.Second, 30*time.Second); d > 30*time.Second || d < 20*time.Second {
		t.Fatalf("cap %s", d)
	}
}

func TestCorruptStateRestoredFromBackup(t *testing.T) {
	testEnv(t)
	sc := userScope()
	st := &State{Schema: 1, Agents: map[string]*Installed{"codex": {Name: "codex", Version: "1"}}}
	if err := saveState(sc, st); err != nil {
		t.Fatal(err)
	}
	st.Agents["goose"] = &Installed{Name: "goose", Version: "2"}
	saveState(sc, st)
	p := filepath.Join(sc.State, "state.json")
	os.WriteFile(p, []byte(`{"schema":1,"agents":{"codex":`), 0o644)
	got := loadState(sc)
	if got.Agents["codex"] == nil || got.Agents["goose"] != nil {
		t.Fatalf("want the backup (codex only): %+v", got.Agents)
	}
	m, _ := filepath.Glob(p + ".corrupt-*")
	if len(m) != 1 {
		t.Fatalf("damaged file not kept: %v", m)
	}
	if c := checkConfigFiles(); len(c) == 0 || !c[0].OK {
		t.Fatalf("%+v", c)
	}
}

func TestCorruptConfigWithoutBackupResets(t *testing.T) {
	testEnv(t)
	p := grantsPath(userScope())
	os.MkdirAll(filepath.Dir(p), 0o700)
	os.WriteFile(p, []byte("not json"), 0o600)
	var bad []configCheck
	for _, c := range checkConfigFiles() {
		if !c.OK {
			bad = append(bad, c)
		}
	}
	if len(bad) != 1 || bad[0].Path != p || bad[0].Backup {
		t.Fatalf("%+v", bad)
	}
	rep := repairConfigFiles()
	if len(rep) != 1 || rep[0].Action != "reset to defaults" || exists(p) {
		t.Fatalf("%+v", rep)
	}
	g := loadGrants()
	if g.Agents == nil {
		t.Fatal("defaults")
	}
	if err := setGrant("codex", "files.read", "allow"); err != nil {
		t.Fatal(err)
	}
	if loadGrants().Agents["codex"].Caps["files.read"] != "allow" {
		t.Fatal("grant not saved")
	}
}

func TestFileLockSerializesAndTimesOut(t *testing.T) {
	h := testEnv(t)
	lock := filepath.Join(h, "x.lock")
	held := make(chan struct{})
	release := make(chan struct{})
	go withFileLock(lock, time.Second, func() error {
		close(held)
		<-release
		return nil
	})
	<-held
	err := withFileLock(lock, 100*time.Millisecond, func() error { return nil })
	if err == nil || !strings.Contains(err.Error(), "another kwick-agents command") {
		t.Fatalf("%v", err)
	}
	close(release)
	if err := withFileLock(lock, 2*time.Second, func() error { return nil }); err != nil {
		t.Fatal(err)
	}
}

func TestConcurrentGrantWritersKeepEveryChange(t *testing.T) {
	testEnv(t)
	caps := []string{"files.read", "files.write", "notify", "apps.launch", "settings.write", "system.read"}
	var wg sync.WaitGroup
	for _, c := range caps {
		wg.Add(1)
		go func(c string) {
			defer wg.Done()
			if err := setGrant("goose", c, "deny"); err != nil {
				t.Error(err)
			}
		}(c)
	}
	wg.Wait()
	got := loadGrants().Agents["goose"].Caps
	for _, c := range caps {
		if got[c] != "deny" {
			t.Fatalf("lost %s: %v", c, got)
		}
	}
}

func TestWriteFileAtomicLeavesNoTemp(t *testing.T) {
	h := testEnv(t)
	p := filepath.Join(h, "ro", "f.json")
	os.MkdirAll(filepath.Dir(p), 0o755)
	if err := writeFileAtomic(p, []byte("1"), 0o600); err != nil {
		t.Fatal(err)
	}
	m, _ := filepath.Glob(p + ".tmp-*")
	if len(m) != 0 {
		t.Fatalf("%v", m)
	}
	e := friendlyWriteErr(p, &os.PathError{Op: "write", Path: p, Err: syscall.ENOSPC})
	if !strings.Contains(e.Error(), "disk is full") || !isNoSpace(e) {
		t.Fatalf("%v", e)
	}
	e = friendlyWriteErr(p, &os.PathError{Op: "open", Path: p, Err: syscall.EACCES})
	if !strings.Contains(e.Error(), "permission denied") {
		t.Fatalf("%v", e)
	}
}

func TestPortOwnerAndConflict(t *testing.T) {
	l, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Skip(err)
	}
	defer l.Close()
	port := l.Addr().(*net.TCPAddr).Port
	pid, name := portOwner(port)
	if pid != os.Getpid() || name == "" {
		t.Fatalf("owner %d %q", pid, name)
	}
	err = portConflict(port)
	if err == nil || !strings.Contains(err.Error(), strconv.Itoa(os.Getpid())) {
		t.Fatalf("%v", err)
	}
	l.Close()
	if err := portConflict(port); err != nil {
		t.Fatalf("free port reported busy: %v", err)
	}
}

func TestBwrapHints(t *testing.T) {
	for in, want := range map[string]string{
		"bwrap: No permissions to creating new namespace, likely because the kernel does not allow non-privileged user namespaces": "namespace",
		"bwrap: Can't mount proc on /newroot/proc: Operation not permitted":                                                        "",
		"bwrap: execvp /opt/x: No such file or directory":                                                                          "reinstall",
		"something else": "",
	} {
		got := bwrapHint(in)
		if want == "" && strings.Contains(in, "something") && got != "" {
			t.Errorf("%q -> %q", in, got)
		}
		if want != "" && !strings.Contains(strings.ToLower(got), want) {
			t.Errorf("%q -> %q", in, got)
		}
	}
}

func fakeCatalog(srvURL, sum string, size int) *Catalog {
	e := &Entry{Name: "fakeagent", Title: "Fake", Kind: "agent", Method: "binary", Version: "1.0", Bin: map[string]string{"fakeagent": "fakeagent"},
		Assets: map[string]Asset{"any": {URL: srvURL, SHA256: sum, Size: int64(size), Format: "raw"}}}
	return &Catalog{Entries: []*Entry{e}, byName: map[string]*Entry{"fakeagent": e}}
}

func TestInstallFailureRollsBackReinstall(t *testing.T) {
	testEnv(t)
	noBackoff(t)
	data, sum := payload(100)
	good := true
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if good {
			w.Write(data)
		} else {
			w.Write([]byte("evil"))
		}
	}))
	defer srv.Close()
	c := fakeCatalog(srv.URL, sum, len(data))
	sc := userScope()
	e := c.byName["fakeagent"]
	if err := trackedInstall(c, sc, loadState(sc), e, opts{}, "install"); err != nil {
		t.Fatal(err)
	}
	in := loadState(sc).Agents["fakeagent"]
	if in == nil || exists(installMarker(in.Dir)) {
		t.Fatalf("%+v", in)
	}
	if h, _ := installHealth(e, in); h != "ok" {
		t.Fatal(h)
	}
	ss := listSessions(logFilter{Agent: "fakeagent"})
	if len(ss) != 1 || ss[0].Kind != "install" || ss[0].State != "ok" {
		t.Fatalf("%+v", ss)
	}
	st := loadState(sc)
	delete(st.Agents, "fakeagent")
	saveState(sc, st)
	os.RemoveAll(filepath.Join(sc.Data, "downloads"))
	good = false
	if err := trackedInstall(c, sc, loadState(sc), e, opts{}, "install"); err == nil {
		t.Fatal("tampered download installed")
	}
	if b, err := os.ReadFile(filepath.Join(in.Dir, "fakeagent")); err != nil || !bytes.Equal(b, data) {
		t.Fatalf("previous files not restored: %v", err)
	}
	m, _ := filepath.Glob(in.Dir + ".old-*")
	if len(m) != 0 {
		t.Fatalf("%v", m)
	}
	p := readInstallProgress("fakeagent")
	if p == nil || p.State != "failed" || !strings.Contains(p.Error, "sha256") {
		t.Fatalf("%+v", p)
	}
	ss = listSessions(logFilter{Agent: "fakeagent"})
	if len(ss) != 2 || ss[0].State != "failed" {
		t.Fatalf("%+v", ss)
	}
}

func TestRecoverInterruptedInstalls(t *testing.T) {
	testEnv(t)
	sc := userScope()
	dir := filepath.Join(sc.Data, "pkgs", "codex", "1.0")
	os.MkdirAll(dir, 0o755)
	os.WriteFile(installMarker(dir), []byte("x"), 0o644)
	aside := dir + ".old-42"
	os.MkdirAll(aside, 0o755)
	os.WriteFile(filepath.Join(aside, "codex"), []byte("good"), 0o755)
	partial := filepath.Join(sc.Data, "pkgs", "goose", "2.0")
	os.MkdirAll(partial, 0o755)
	os.WriteFile(installMarker(partial), []byte("x"), 0o644)
	saveState(sc, &State{Schema: 1, Agents: map[string]*Installed{"codex": {Name: "codex", Version: "1.0", Dir: dir}}})
	if p := pendingRecovery(sc); len(p) != 3 {
		t.Fatalf("%v", p)
	}
	notes := recoverInstalls(sc)
	if len(notes) != 2 {
		t.Fatalf("%v", notes)
	}
	if b, _ := os.ReadFile(filepath.Join(dir, "codex")); string(b) != "good" || exists(aside) || exists(partial) {
		t.Fatal("not recovered")
	}
	if p := pendingRecovery(sc); len(p) != 0 {
		t.Fatalf("%v", p)
	}
}

func TestDoctorReportsAndFixes(t *testing.T) {
	testEnv(t)
	probeSandbox = func() (string, error) {
		return "bwrap: No permissions to creating new namespace", errors.New("exit 1")
	}
	defer func() { probeSandbox = defaultProbe }()
	p := grantsPath(userScope())
	os.MkdirAll(filepath.Dir(p), 0o700)
	os.WriteFile(p, []byte("{"), 0o600)
	sc := userScope()
	partial := filepath.Join(sc.Data, "pkgs", "goose", "2.0")
	os.MkdirAll(partial, 0o755)
	os.WriteFile(installMarker(partial), []byte("x"), 0o644)
	byName := func(cs []check) map[string]check {
		m := map[string]check{}
		for _, c := range cs {
			m[c.Name] = c
		}
		return m
	}
	cs := byName(doctorChecks())
	if cs["settings files"].OK || cs["settings files"].Fix != "kwick-agents doctor --fix" {
		t.Fatalf("%+v", cs["settings files"])
	}
	if cs["installs"].OK || cs["installs"].Fix == "" {
		t.Fatalf("%+v", cs["installs"])
	}
	if cs["bubblewrap"].OK || cs["bubblewrap"].Hint == "" {
		t.Fatalf("%+v", cs["bubblewrap"])
	}
	if !cs["activity log"].OK {
		t.Fatalf("%+v", cs["activity log"])
	}
	r := doctorFix()
	if len(r.Configs) != 1 || len(r.Restored) != 1 {
		t.Fatalf("%+v", r)
	}
	cs = byName(doctorChecks())
	if !cs["settings files"].OK || !cs["installs"].OK {
		t.Fatalf("%+v %+v", cs["settings files"], cs["installs"])
	}
}
