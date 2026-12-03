package main

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"net"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"sync/atomic"
	"syscall"
	"time"
)

var (
	tmpSeq        atomic.Int64
	lastRecovered []string
)

type writeErr struct {
	msg string
	err error
}

func (w writeErr) Error() string { return w.msg }
func (w writeErr) Unwrap() error { return w.err }

func friendlyWriteErr(path string, err error) error {
	if err == nil {
		return nil
	}
	var we writeErr
	if errors.As(err, &we) {
		return err
	}
	if isNoSpace(err) {
		free := ""
		if n, ferr := diskFree(filepath.Dir(path)); ferr == nil {
			free = ", " + humanBytes(n) + " free"
		}
		return writeErr{fmt.Sprintf("the disk is full: cannot write %s%s. Free some space (Settings > Storage) and try again", shortPath(path), free), err}
	}
	if errors.Is(err, syscall.EROFS) {
		return writeErr{fmt.Sprintf("cannot write %s: the file system is read-only", shortPath(path)), err}
	}
	if errors.Is(err, fs.ErrPermission) {
		return writeErr{fmt.Sprintf("cannot write %s: permission denied (check the owner of %s)", shortPath(path), shortPath(filepath.Dir(path))), err}
	}
	return err
}

var statfsFree = defaultStatfs

func defaultStatfs(p string) (int64, error) {
	var st syscall.Statfs_t
	for {
		err := syscall.Statfs(p, &st)
		if err == nil {
			return int64(st.Bavail) * int64(st.Bsize), nil
		}
		if !errors.Is(err, fs.ErrNotExist) {
			return 0, err
		}
		parent := filepath.Dir(p)
		if parent == p {
			return 0, err
		}
		p = parent
	}
}

func diskFree(p string) (int64, error) { return statfsFree(p) }

const spaceMargin = 64 << 20

func ensureSpace(dir string, need int64, what string) error {
	if need <= 0 {
		return nil
	}
	free, err := diskFree(dir)
	if err != nil {
		return nil
	}
	if free < need+spaceMargin {
		return fmt.Errorf("not enough free space for %s in %s: needs about %s, %s free. Free some space (Settings > Storage) and try again", what, shortPath(dir), humanBytes(need+spaceMargin), humanBytes(free))
	}
	return nil
}

func withFileLock(path string, timeout time.Duration, fn func() error) error {
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return friendlyWriteErr(path, err)
	}
	f, err := os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return friendlyWriteErr(path, err)
	}
	defer f.Close()
	deadline := time.Now().Add(timeout)
	for {
		err = syscall.Flock(int(f.Fd()), syscall.LOCK_EX|syscall.LOCK_NB)
		if err == nil {
			break
		}
		if !errors.Is(err, syscall.EWOULDBLOCK) {
			return err
		}
		if time.Now().After(deadline) {
			return fmt.Errorf("another kwick-agents command is changing %s; try again in a moment", shortPath(strings.TrimSuffix(path, ".lock")))
		}
		time.Sleep(50 * time.Millisecond)
	}
	defer syscall.Flock(int(f.Fd()), syscall.LOCK_UN)
	return fn()
}

func writeConfigJSON(path string, v any, mode fs.FileMode) error {
	b, err := json.MarshalIndent(v, "", "  ")
	if err != nil {
		return err
	}
	if old, err := os.ReadFile(path); err == nil && json.Valid(old) && len(old) > 0 {
		writeFileAtomic(path+".bak", old, mode)
	}
	return writeFileAtomic(path, append(b, '\n'), mode)
}

type configRepair struct {
	Path   string `json:"path"`
	Action string `json:"action"`
	Moved  string `json:"moved,omitempty"`
}

var lastRepairs []configRepair

func loadConfigJSON(path string, v any) error {
	b, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	if len(strings.TrimSpace(string(b))) == 0 {
		return repairConfig(path, v, "empty")
	}
	if err := json.Unmarshal(b, v); err != nil {
		return repairConfig(path, v, err.Error())
	}
	return nil
}

func repairConfig(path string, v any, why string) error {
	st, _ := os.Stat(path)
	mode := fs.FileMode(0o600)
	if st != nil {
		mode = st.Mode().Perm()
	}
	moved := fmt.Sprintf("%s.corrupt-%s", path, time.Now().UTC().Format("20060102T150405Z"))
	if err := os.Rename(path, moved); err != nil {
		moved = ""
	}
	rep := configRepair{Path: path, Moved: moved}
	if bak, err := os.ReadFile(path + ".bak"); err == nil && json.Unmarshal(bak, v) == nil {
		writeFileAtomic(path, bak, mode)
		rep.Action = "restored from backup"
		warnf("%s was damaged (%s); restored the last good copy, the damaged file is %s", shortPath(path), why, shortPath(moved))
		lastRepairs = append(lastRepairs, rep)
		return nil
	}
	rep.Action = "reset to defaults"
	lastRepairs = append(lastRepairs, rep)
	warnf("%s was damaged (%s) and had no backup; using defaults, the damaged file is %s", shortPath(path), why, shortPath(moved))
	return fmt.Errorf("%s was damaged: %s", shortPath(path), why)
}

func configFiles() []string {
	us := userScope()
	out := []string{
		filepath.Join(us.State, "state.json"),
		grantsPath(us),
		filepath.Join(inferConfigDir(), "config.json"),
		keyIndexPath(),
	}
	if ents, err := os.ReadDir(filepath.Join(us.Config, "agents")); err == nil {
		for _, e := range ents {
			if strings.HasSuffix(e.Name(), ".json") {
				out = append(out, filepath.Join(us.Config, "agents", e.Name()))
			}
		}
	}
	return out
}

type configCheck struct {
	Path    string `json:"path"`
	OK      bool   `json:"ok"`
	Problem string `json:"problem,omitempty"`
	Backup  bool   `json:"backup"`
}

func checkConfigFiles() []configCheck {
	var out []configCheck
	for _, p := range configFiles() {
		b, err := os.ReadFile(p)
		if errors.Is(err, fs.ErrNotExist) {
			continue
		}
		c := configCheck{Path: p, OK: true, Backup: exists(p + ".bak")}
		var v any
		if err != nil {
			c.OK, c.Problem = false, err.Error()
		} else if len(strings.TrimSpace(string(b))) == 0 {
			c.OK, c.Problem = false, "empty file"
		} else if err := json.Unmarshal(b, &v); err != nil {
			c.OK, c.Problem = false, err.Error()
		} else if _, isObj := v.(map[string]any); !isObj {
			c.OK, c.Problem = false, "not a JSON object"
		}
		out = append(out, c)
	}
	return out
}

func repairConfigFiles() []configRepair {
	lastRepairs = nil
	for _, c := range checkConfigFiles() {
		if c.OK {
			continue
		}
		var v map[string]any
		repairConfig(c.Path, &v, c.Problem)
	}
	return lastRepairs
}

func bwrapHint(out string) string {
	l := strings.ToLower(out)
	switch {
	case strings.Contains(l, "no permissions to creat") || strings.Contains(l, "setting up uid map") || strings.Contains(l, "creating new namespace failed") || strings.Contains(l, "operation not permitted"):
		if v := readTrim("/proc/sys/kernel/apparmor_restrict_unprivileged_userns"); v == "1" {
			return "AppArmor blocks unprivileged user namespaces; allow them with: sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0 (or install the bwrap AppArmor profile)"
		}
		if v := readTrim("/proc/sys/kernel/unprivileged_userns_clone"); v == "0" {
			return "unprivileged user namespaces are off; turn them on with: sudo sysctl -w kernel.unprivileged_userns_clone=1"
		}
		if v := readTrim("/proc/sys/user/max_user_namespaces"); v == "0" {
			return "user namespaces are disabled; turn them on with: sudo sysctl -w user.max_user_namespaces=15000"
		}
		return "the kernel refused to create a sandbox (user namespaces); inside a container or VM, allow nested namespaces, or run the agent with --no-sandbox"
	case strings.Contains(l, "no such file or directory") && strings.Contains(l, "execvp"):
		return "the program to start is missing inside the sandbox; reinstall the agent (kwick-agents install NAME)"
	case strings.Contains(l, "can't mount proc") || strings.Contains(l, "mount proc"):
		return "the kernel did not allow mounting /proc in the sandbox (often inside containers); run with --no-sandbox"
	case strings.Contains(l, "permission denied"):
		return "a folder given to the sandbox is not readable; check the permissions of the project folder"
	}
	return ""
}

var probeSandbox = defaultProbe

func defaultProbe() (string, error) {
	bw := lookPath("bwrap")
	if bw == "" {
		return "", fmt.Errorf("bubblewrap is not installed (sudo apt install bubblewrap)")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	out, err := exec.CommandContext(ctx, bw, "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--unshare-all", "--die-with-parent", "--new-session", "true").CombinedOutput()
	return strings.TrimSpace(string(out)), err
}

func portOwner(port int) (int, string) {
	inodes := map[string]bool{}
	for _, f := range []string{"/proc/net/tcp", "/proc/net/tcp6"} {
		fh, err := os.Open(f)
		if err != nil {
			continue
		}
		sc := bufio.NewScanner(fh)
		for sc.Scan() {
			fl := strings.Fields(sc.Text())
			if len(fl) < 10 || fl[3] != "0A" {
				continue
			}
			i := strings.LastIndexByte(fl[1], ':')
			if i < 0 {
				continue
			}
			p, err := strconv.ParseInt(fl[1][i+1:], 16, 32)
			if err == nil && int(p) == port {
				inodes[fl[9]] = true
			}
		}
		fh.Close()
	}
	if len(inodes) == 0 {
		return 0, ""
	}
	procs, _ := os.ReadDir("/proc")
	for _, pd := range procs {
		pid, err := strconv.Atoi(pd.Name())
		if err != nil {
			continue
		}
		fds, err := os.ReadDir(filepath.Join("/proc", pd.Name(), "fd"))
		if err != nil {
			continue
		}
		for _, fd := range fds {
			t, err := os.Readlink(filepath.Join("/proc", pd.Name(), "fd", fd.Name()))
			if err != nil || !strings.HasPrefix(t, "socket:[") {
				continue
			}
			if inodes[strings.TrimSuffix(strings.TrimPrefix(t, "socket:["), "]")] {
				return pid, readTrim(filepath.Join("/proc", pd.Name(), "comm"))
			}
		}
	}
	return 0, ""
}

func portConflict(port int) error {
	if !portBusy(port) {
		return nil
	}
	pid, name := portOwner(port)
	who := "another program"
	if pid > 0 {
		who = fmt.Sprintf("%s (pid %d)", name, pid)
		if pid > 0 && strings.Contains(readTrim(fmt.Sprintf("/proc/%d/cmdline", pid)), "kwick") {
			who += ", a leftover local model server"
		}
	}
	return fmt.Errorf("port %d is already in use by %s. Stop it (kill %d), or stop the program that uses the port, then start the server again", port, who, pid)
}

var notifySend = func(args ...string) error {
	if lookPath("notify-send") == "" {
		return fmt.Errorf("no notify-send")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	return exec.CommandContext(ctx, "notify-send", args...).Run()
}

func notifyUser(title, body, urgency string) {
	if os.Getenv("DBUS_SESSION_BUS_ADDRESS") == "" && os.Getenv("WAYLAND_DISPLAY") == "" && os.Getenv("DISPLAY") == "" {
		return
	}
	if urgency == "" {
		urgency = "normal"
	}
	go notifySend("--app-name=KwickOS Agents", "--icon=dialog-warning", "--urgency="+urgency, title, clip(redactString(body), 400))
}

var offlineEnv = "KWICK_AGENTS_OFFLINE"

func offlineMode() bool {
	v := strings.ToLower(os.Getenv(offlineEnv))
	return v == "1" || v == "yes" || v == "true"
}

var routeFiles = []string{"/proc/net/route", "/proc/net/ipv6_route"}

func hasDefaultRoute() bool {
	seen := false
	for _, f := range routeFiles {
		b, err := os.ReadFile(f)
		if err != nil {
			continue
		}
		seen = true
		for _, line := range strings.Split(string(b), "\n") {
			fl := strings.Fields(line)
			if len(fl) >= 3 && fl[1] == "00000000" && fl[0] != "lo" {
				return true
			}
			if len(fl) >= 10 && fl[0] == strings.Repeat("0", 32) && fl[1] == "00" && fl[9] != "lo" {
				return true
			}
		}
	}
	return !seen
}

type netError struct {
	kind string
	msg  string
	err  error
}

func (n netError) Error() string { return n.msg }
func (n netError) Unwrap() error { return n.err }

func classifyNetErr(u string, err error) error {
	if err == nil {
		return nil
	}
	host := u
	if p, perr := url.Parse(u); perr == nil && p.Host != "" {
		host = p.Host
	}
	var dns *net.DNSError
	var op *net.OpError
	switch {
	case errors.As(err, &dns):
		if !hasDefaultRoute() {
			return netError{"offline", "this computer is offline (no network route); connect to a network and try again", err}
		}
		return netError{"dns", fmt.Sprintf("cannot resolve %s: check your connection or DNS settings", host), err}
	case errors.Is(err, context.DeadlineExceeded) || os.IsTimeout(err) || strings.Contains(err.Error(), "Client.Timeout"):
		return netError{"timeout", fmt.Sprintf("%s did not answer in time; the network may be slow or down", host), err}
	case errors.Is(err, syscall.ECONNREFUSED):
		return netError{"refused", fmt.Sprintf("%s refused the connection", host), err}
	case errors.Is(err, syscall.ENETUNREACH) || errors.Is(err, syscall.EHOSTUNREACH):
		return netError{"offline", "the network is unreachable; connect to a network and try again", err}
	case errors.Is(err, syscall.ECONNRESET) || strings.Contains(err.Error(), "connection reset") || strings.Contains(err.Error(), "unexpected EOF"):
		return netError{"reset", fmt.Sprintf("the connection to %s was interrupted", host), err}
	case errors.As(err, &op):
		return netError{"net", fmt.Sprintf("network error talking to %s: %v", host, op.Err), err}
	}
	return err
}

func retryable(err error) bool {
	var ne netError
	if errors.As(err, &ne) {
		return ne.kind != "offline"
	}
	var hs httpStatusErr
	if errors.As(err, &hs) {
		return hs.code == 408 || hs.code == 425 || hs.code == 429 || hs.code >= 500
	}
	return !isNoSpace(err)
}

type httpStatusErr struct {
	code int
	msg  string
}

func (h httpStatusErr) Error() string { return h.msg }

var backoffSleep = time.Sleep

func backoff(attempt int, base, max time.Duration) time.Duration {
	d := base << uint(attempt)
	if d > max || d <= 0 {
		d = max
	}
	j := time.Duration(time.Now().UnixNano() % int64(d/4+1))
	return d - d/8 + j/2
}

func installMarker(dir string) string { return filepath.Join(dir, ".kwick-incomplete") }

func recoverInstalls(sc Scope) []string {
	var notes []string
	st := loadState(sc)
	inUse := map[string]bool{}
	for _, in := range st.Agents {
		inUse[in.Dir] = true
	}
	for _, kind := range []string{"pkgs", "runtimes"} {
		root := filepath.Join(sc.Data, kind)
		names, err := os.ReadDir(root)
		if err != nil {
			continue
		}
		for _, n := range names {
			vers, err := os.ReadDir(filepath.Join(root, n.Name()))
			if err != nil {
				continue
			}
			var olds []string
			for _, v := range vers {
				if strings.Contains(v.Name(), ".old-") {
					olds = append(olds, v.Name())
				}
			}
			sort.Strings(olds)
			for _, v := range vers {
				dir := filepath.Join(root, n.Name(), v.Name())
				if strings.Contains(v.Name(), ".old-") || !exists(installMarker(dir)) {
					continue
				}
				restored := false
				for i := len(olds) - 1; i >= 0; i-- {
					if strings.HasPrefix(olds[i], v.Name()+".old-") {
						os.RemoveAll(dir)
						if os.Rename(filepath.Join(root, n.Name(), olds[i]), dir) == nil {
							notes = append(notes, fmt.Sprintf("%s %s: an interrupted reinstall was rolled back", n.Name(), v.Name()))
							restored = true
						}
						break
					}
				}
				if restored {
					continue
				}
				os.RemoveAll(dir)
				if inUse[dir] {
					notes = append(notes, fmt.Sprintf("%s %s: the install was interrupted and its files were incomplete; install it again (kwick-agents install %s)", n.Name(), v.Name(), n.Name()))
				} else {
					notes = append(notes, fmt.Sprintf("%s %s: removed the files of an interrupted install", n.Name(), v.Name()))
				}
			}
			for _, o := range olds {
				p := filepath.Join(root, n.Name(), o)
				if exists(p) {
					base := strings.SplitN(o, ".old-", 2)[0]
					if exists(filepath.Join(root, n.Name(), base)) {
						os.RemoveAll(p)
					}
				}
			}
		}
	}
	dl := filepath.Join(sc.Data, "downloads")
	if ents, err := os.ReadDir(dl); err == nil {
		for _, e := range ents {
			if info, err := e.Info(); err == nil && strings.HasSuffix(e.Name(), ".part") && time.Since(info.ModTime()) > 7*24*time.Hour {
				os.Remove(filepath.Join(dl, e.Name()))
			}
		}
	}
	return notes
}

func pendingRecovery(sc Scope) []string {
	var out []string
	for _, kind := range []string{"pkgs", "runtimes"} {
		root := filepath.Join(sc.Data, kind)
		names, _ := os.ReadDir(root)
		for _, n := range names {
			vers, _ := os.ReadDir(filepath.Join(root, n.Name()))
			for _, v := range vers {
				dir := filepath.Join(root, n.Name(), v.Name())
				if strings.Contains(v.Name(), ".old-") || exists(installMarker(dir)) {
					out = append(out, n.Name()+" "+v.Name())
				}
			}
		}
	}
	return out
}
