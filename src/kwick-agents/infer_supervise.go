package main

import (
	"bytes"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/godbus/dbus/v5"
)

type svcHealth struct {
	State     string `json:"state"`
	Engine    string `json:"engine,omitempty"`
	PID       int    `json:"pid,omitempty"`
	ChildPID  int    `json:"child_pid,omitempty"`
	Restarts  int    `json:"restarts"`
	LastExit  string `json:"last_exit,omitempty"`
	Reason    string `json:"reason,omitempty"`
	Hint      string `json:"hint,omitempty"`
	OOM       bool   `json:"oom,omitempty"`
	CrashedAt string `json:"crashed_at,omitempty"`
	Since     string `json:"since"`
	Updated   string `json:"updated"`
}

func healthPath() string { return filepath.Join(inferRunDir(), "health.json") }

func writeHealth(h svcHealth) {
	h.Updated = nowStamp()
	if h.Since == "" {
		h.Since = h.Updated
	}
	h.PID = os.Getpid()
	os.MkdirAll(inferRunDir(), 0o700)
	writeJSONFile(healthPath(), h, 0o600)
}

func readHealth() *svcHealth {
	var h svcHealth
	if readJSONFile(healthPath(), &h) != nil || h.State == "" {
		return nil
	}
	if (h.State == "running" || h.State == "starting" || h.State == "restarting") && !pidAlive(h.PID) {
		h.State = "crashed"
		if h.Reason == "" {
			h.Reason = "the supervisor stopped unexpectedly"
		}
	}
	return &h
}

var (
	llamaPromptRe = regexp.MustCompile(`prompt eval time\s*=\s*([0-9.]+)\s*ms\s*/\s*([0-9]+)\s*tokens.*?([0-9.]+)\s*tokens per second`)
	llamaEvalRe   = regexp.MustCompile(`^\s*(?:\S+\s+)?eval time\s*=\s*([0-9.]+)\s*ms\s*/\s*([0-9]+)\s*(?:tokens|runs).*?([0-9.]+)\s*tokens per second`)
	llamaTotalRe  = regexp.MustCompile(`total time\s*=\s*([0-9.]+)\s*ms\s*/\s*([0-9]+)\s*tokens`)
	vllmRe        = regexp.MustCompile(`Avg prompt throughput:\s*([0-9.]+)\s*tokens/s,\s*Avg generation throughput:\s*([0-9.]+)\s*tokens/s,\s*Running:\s*([0-9]+)\s*reqs(?:,\s*Swapped:\s*[0-9]+\s*reqs)?,\s*(?:Pending|Waiting):\s*([0-9]+)\s*reqs(?:,\s*GPU KV cache usage:\s*([0-9.]+)%)?`)
	sglangRe      = regexp.MustCompile(`Decode batch.*?#running-req:\s*([0-9]+).*?gen throughput \(token/s\):\s*([0-9.]+).*?#queue-req:\s*([0-9]+)`)
	sglangPreRe   = regexp.MustCompile(`Prefill batch.*?#new-token:\s*([0-9]+).*?#queue-req:\s*([0-9]+)`)
	oomRe         = regexp.MustCompile(`(?i)(out of memory|CUDA_ERROR_OUT_OF_MEMORY|OutOfMemoryError|cudaMalloc failed|hipMalloc failed|ErrorOutOfDeviceMemory|failed to allocate|unable to allocate|std::bad_alloc|cannot allocate memory|not enough memory|insufficient memory)`)
	crashRe       = regexp.MustCompile(`(Segmentation fault|core dumped|terminate called|GGML_ASSERT|Traceback \(most recent call last\)|Aborted|Illegal instruction|panic:|Fatal Python error|RuntimeError:|CUDA error)`)
	portRe        = regexp.MustCompile(`(?i)(address already in use|couldn't bind|could not bind|failed to bind|bind failed|error binding)`)
	errLineRe     = regexp.MustCompile(`(?i)(^|\s)(error|err|fatal)[\]:\s]`)
)

type engineTap struct {
	out     io.Writer
	log     *engineLogger
	mu      sync.Mutex
	buf     []byte
	pending map[string]float64
	oom     string
	crash   string
	port    string
	lastErr string
	errAt   time.Time
}

func newEngineTap(out io.Writer, l *engineLogger) *engineTap {
	return &engineTap{out: out, log: l, pending: map[string]float64{}}
}

func (t *engineTap) Write(b []byte) (int, error) {
	if t.out != nil {
		t.out.Write(b)
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	t.buf = append(t.buf, b...)
	for {
		i := bytes.IndexByte(t.buf, '\n')
		if i < 0 {
			if len(t.buf) > 64<<10 {
				t.buf = t.buf[:0]
			}
			break
		}
		line := strings.TrimRight(string(t.buf[:i]), "\r")
		t.buf = t.buf[i+1:]
		t.line(line)
	}
	return len(b), nil
}

func atof(s string) float64 {
	f, _ := strconv.ParseFloat(s, 64)
	return f
}

func (t *engineTap) line(l string) {
	if m := llamaPromptRe.FindStringSubmatch(l); m != nil {
		t.pending["prompt_ms"] = atof(m[1])
		t.pending["prompt_tokens"] = atof(m[2])
		t.pending["prompt_tps"] = atof(m[3])
		return
	}
	if m := llamaEvalRe.FindStringSubmatch(l); m != nil && !strings.Contains(l, "prompt eval") {
		t.pending["gen_ms"] = atof(m[1])
		t.pending["gen_tokens"] = atof(m[2])
		t.pending["gen_tps"] = atof(m[3])
		return
	}
	if m := llamaTotalRe.FindStringSubmatch(l); m != nil {
		d := map[string]any{"total_ms": atof(m[1]), "total_tokens": atof(m[2])}
		for k, v := range t.pending {
			d[k] = v
		}
		t.pending = map[string]float64{}
		t.log.log(actEvent{Event: "request", Duration: atof(m[1]), Data: d})
		return
	}
	if m := vllmRe.FindStringSubmatch(l); m != nil {
		d := map[string]any{"prompt_tps": atof(m[1]), "gen_tps": atof(m[2]), "running": atof(m[3]), "queued": atof(m[4])}
		if m[5] != "" {
			d["kv_cache_pct"] = atof(m[5])
		}
		if atof(m[1]) > 0 || atof(m[2]) > 0 || atof(m[4]) > 0 {
			t.log.log(actEvent{Event: "throughput", Data: d})
		}
		return
	}
	if m := sglangRe.FindStringSubmatch(l); m != nil {
		t.log.log(actEvent{Event: "throughput", Data: map[string]any{"running": atof(m[1]), "gen_tps": atof(m[2]), "queued": atof(m[3])}})
		return
	}
	if m := sglangPreRe.FindStringSubmatch(l); m != nil {
		t.log.log(actEvent{Event: "prefill", Data: map[string]any{"prompt_tokens": atof(m[1]), "queued": atof(m[2])}})
		return
	}
	switch {
	case oomRe.MatchString(l):
		if t.oom == "" {
			t.oom = clip(l, 300)
			t.log.log(actEvent{Event: "oom", Level: "error", Message: "the engine ran out of memory", Error: clip(l, 300)})
		}
	case portRe.MatchString(l):
		t.port = clip(l, 300)
		t.log.log(actEvent{Event: "port-conflict", Level: "error", Error: clip(l, 300)})
	case crashRe.MatchString(l):
		if t.crash == "" {
			t.crash = clip(l, 300)
		}
		t.log.log(actEvent{Event: "error", Level: "error", Error: clip(l, 300)})
	case errLineRe.MatchString(l):
		t.lastErr = clip(l, 300)
		if time.Since(t.errAt) > time.Second {
			t.errAt = time.Now()
			t.log.log(actEvent{Event: "error", Level: "error", Error: clip(l, 300)})
		}
	}
}

func (t *engineTap) reset() {
	t.mu.Lock()
	t.oom, t.crash, t.port, t.lastErr = "", "", "", ""
	t.pending = map[string]float64{}
	t.mu.Unlock()
}

type exitInfo struct {
	Reason string
	Hint   string
	OOM    bool
	Port   bool
	Hang   bool
}

func kernelOOMKilled(pid int) bool {
	if pid <= 0 || lookPath("journalctl") == "" {
		return false
	}
	out, err := exec.Command("journalctl", "-k", "--since", "-5min", "--no-pager", "-q", "-g", "Killed process "+strconv.Itoa(pid)).Output()
	return err == nil && len(bytes.TrimSpace(out)) > 0
}

var oomKilled = kernelOOMKilled

func classifyExit(title string, err error, t *engineTap, pid int, hang bool) exitInfo {
	t.mu.Lock()
	oom, crash, port, last := t.oom, t.crash, t.port, t.lastErr
	t.mu.Unlock()
	var x exitInfo
	sig := syscall.Signal(0)
	code := 0
	var ee *exec.ExitError
	if errors.As(err, &ee) {
		if ws, ok := ee.Sys().(syscall.WaitStatus); ok && ws.Signaled() {
			sig = ws.Signal()
		} else {
			code = ee.ExitCode()
		}
	} else if err != nil {
		code = -1
	}
	switch {
	case hang:
		x.Hang = true
		x.Reason = title + " stopped answering health checks and was restarted"
		x.Hint = "a request may have hung the engine; if it keeps happening, try a smaller model or context"
	case port != "":
		x.Port = true
		x.Reason = title + " could not listen on its port: " + port
		x.Hint = "another program uses the port; stop it and start the server again"
	case oom != "":
		x.OOM = true
		x.Reason = title + " ran out of memory: " + oom
		x.Hint = "choose a smaller model or quantization, a shorter context, or close programs that use the GPU"
	case sig == syscall.SIGKILL && oomKilled(pid):
		x.OOM = true
		x.Reason = title + " was killed by the kernel because the computer ran out of memory"
		x.Hint = "choose a smaller model or a shorter context"
	case sig == syscall.SIGKILL:
		x.Reason = title + " was killed (signal 9), possibly by the out-of-memory killer"
		x.Hint = "if memory is tight, choose a smaller model or a shorter context"
	case sig != 0:
		x.Reason = fmt.Sprintf("%s crashed (%s)", title, sig)
		if crash != "" {
			x.Reason += ": " + crash
		}
	case crash != "":
		x.Reason = fmt.Sprintf("%s crashed (exit status %d): %s", title, code, crash)
	case code != 0:
		x.Reason = fmt.Sprintf("%s exited with status %d", title, code)
		if last != "" {
			x.Reason += ": " + last
		}
	default:
		x.Reason = title + " exited"
	}
	if x.Hint == "" {
		if h := bwrapHint(crash + " " + last); h != "" {
			x.Hint = h
		}
	}
	return x
}

type supervisor struct {
	title       string
	engine      string
	start       func(tap *engineTap) (*exec.Cmd, error)
	health      func() bool
	reload      func() error
	preflight   func() error
	logger      *engineLogger
	out         io.Writer
	sig         <-chan os.Signal
	sleep       <-chan bool
	gone        <-chan struct{}
	notify      func(title, body string)
	maxFails    int
	window      time.Duration
	backoffBase time.Duration
	backoffMax  time.Duration
	healthEvery time.Duration
	healthFails int
	startGrace  time.Duration
	stopWait    time.Duration
	resumeGrace time.Duration
}

func (s *supervisor) setHealth(h svcHealth) {
	h.Engine = s.engine
	writeHealth(h)
}

func (s *supervisor) stopChild(c *exec.Cmd, done <-chan error) error {
	if c.Process == nil {
		return nil
	}
	c.Process.Signal(syscall.SIGTERM)
	select {
	case err := <-done:
		return err
	case <-time.After(s.stopWait):
		c.Process.Kill()
		return <-done
	}
}

func (s *supervisor) run() int {
	var fails []time.Time
	restarts := 0
	notified := map[string]bool{}
	tap := newEngineTap(s.out, s.logger)
	since := nowStamp()
loop:
	for {
		if s.preflight != nil {
			if err := s.preflight(); err != nil {
				s.logger.log(actEvent{Event: "error", Level: "error", Error: err.Error()})
				s.setHealth(svcHealth{State: "failed", Restarts: restarts, Reason: err.Error(), Since: since})
				s.notify("Local model server did not start", err.Error())
				fmt.Fprintf(os.Stderr, "%s kwick-inference: %v\n", nowStamp(), err)
				return 1
			}
		}
		tap.reset()
		c, err := s.start(tap)
		if err != nil {
			msg := fmt.Sprintf("cannot start %s: %v", s.title, err)
			s.logger.log(actEvent{Event: "error", Level: "error", Error: msg})
			s.setHealth(svcHealth{State: "failed", Restarts: restarts, Reason: msg, Hint: bwrapHint(err.Error()), Since: since})
			s.notify("Local model server did not start", msg)
			warnf("%s", msg)
			return 1
		}
		started := time.Now()
		s.logger.log(actEvent{Event: "start", Message: s.title + " started", Data: map[string]any{"pid": c.Process.Pid, "restarts": restarts}})
		s.setHealth(svcHealth{State: "starting", ChildPID: c.Process.Pid, Restarts: restarts, Since: since})
		done := make(chan error, 1)
		go func() { done <- c.Wait() }()
		ticker := time.NewTicker(s.healthEvery)
		healthyOnce := false
		misses := 0
		var resumedAt, suspendedAt time.Time
		var exitErr error
		hang := false
	watch:
		for {
			select {
			case sg := <-s.sig:
				ticker.Stop()
				s.stopChild(c, done)
				if sg == syscall.SIGHUP {
					s.logger.log(actEvent{Event: "reload", Message: "reloading the configuration"})
					if s.reload != nil {
						if err := s.reload(); err != nil {
							s.logger.log(actEvent{Event: "error", Level: "error", Error: "reload: " + err.Error()})
						}
					}
					restarts++
					continue loop
				}
				s.logger.log(actEvent{Event: "stop", Message: "stopped by " + sg.String(), OK: boolp(true), Duration: float64(time.Since(started).Milliseconds())})
				s.setHealth(svcHealth{State: "stopped", Restarts: restarts, Reason: "stopped by " + sg.String(), Since: since})
				fmt.Fprintf(os.Stderr, "%s kwick-inference: stopped\n", nowStamp())
				return 0
			case <-s.gone:
				ticker.Stop()
				s.stopChild(c, done)
				s.logger.log(actEvent{Event: "stop", Message: "the desktop session ended", OK: boolp(true)})
				s.setHealth(svcHealth{State: "stopped", Restarts: restarts, Reason: "the desktop session ended", Since: since})
				return 0
			case asleep, ok := <-s.sleep:
				if !ok {
					s.sleep = nil
					continue
				}
				if asleep {
					suspendedAt = time.Now()
					s.logger.log(actEvent{Event: "suspend", Message: "the computer is going to sleep"})
				} else {
					suspendedAt = time.Time{}
					resumedAt = time.Now()
					misses = 0
					s.logger.log(actEvent{Event: "resume", Message: "the computer woke up; checking the server"})
				}
			case <-ticker.C:
				if !suspendedAt.IsZero() && time.Since(suspendedAt) < 2*time.Minute {
					continue
				}
				if s.health() {
					if !healthyOnce || !resumedAt.IsZero() {
						s.setHealth(svcHealth{State: "running", ChildPID: c.Process.Pid, Restarts: restarts, Since: since})
						if !healthyOnce {
							s.logger.log(actEvent{Event: "ready", Message: s.title + " is answering", Duration: float64(time.Since(started).Milliseconds())})
						} else {
							s.logger.log(actEvent{Event: "ready", Message: "the server answers again after sleep"})
						}
					}
					healthyOnce = true
					misses = 0
					resumedAt = time.Time{}
					continue
				}
				if !healthyOnce && time.Since(started) < s.startGrace {
					continue
				}
				if !resumedAt.IsZero() && time.Since(resumedAt) < s.resumeGrace {
					continue
				}
				misses++
				if misses >= s.healthFails {
					hang = true
					ticker.Stop()
					exitErr = s.stopChild(c, done)
					break watch
				}
			case exitErr = <-done:
				ticker.Stop()
				break watch
			}
		}
		{
			now := time.Now()
			fails = append(fails, now)
			var recent []time.Time
			for _, t := range fails {
				if now.Sub(t) < s.window {
					recent = append(recent, t)
				}
			}
			fails = recent
			x := classifyExit(s.title, exitErr, tap, c.Process.Pid, hang)
			ev := actEvent{Event: "crash", Level: "error", OK: boolp(false), Error: x.Reason, Duration: float64(time.Since(started).Milliseconds()), Data: map[string]any{"oom": x.OOM, "hang": x.Hang, "port": x.Port}}
			if x.Hint != "" {
				ev.Message = x.Hint
			}
			s.logger.log(ev)
			fmt.Fprintf(os.Stderr, "%s kwick-inference: %s\n", nowStamp(), x.Reason)
			h := svcHealth{Restarts: restarts, LastExit: nowStamp(), Reason: x.Reason, Hint: x.Hint, OOM: x.OOM, CrashedAt: nowStamp(), Since: since}
			if x.Port {
				h.State = "failed"
				s.setHealth(h)
				s.notify("Local model server: port in use", x.Reason)
				return 1
			}
			if len(fails) >= s.maxFails {
				h.State = "failed"
				h.Reason = fmt.Sprintf("%s crashed %d times in %s; the last time: %s", s.title, len(fails), s.window, x.Reason)
				s.setHealth(h)
				s.logger.log(actEvent{Event: "give-up", Level: "error", Error: h.Reason})
				fmt.Fprintf(os.Stderr, "%s kwick-inference: crashed %d times in %s; giving up\n", nowStamp(), len(fails), s.window)
				s.notify("Local model server stopped", h.Reason)
				return 1
			}
			key := "crash"
			if x.OOM {
				key = "oom"
			}
			if !notified[key] {
				notified[key] = true
				s.notify("Local model server restarted", x.Reason+". "+x.Hint)
			}
			h.State = "restarting"
			s.setHealth(h)
			wait := backoff(len(fails)-1, s.backoffBase, s.backoffMax)
			select {
			case <-s.sig:
				s.setHealth(svcHealth{State: "stopped", Restarts: restarts, Since: since})
				return 0
			case <-time.After(wait):
			}
			restarts++
		}
	}
}

func sleepEvents() <-chan bool {
	conn, err := dbus.ConnectSystemBus()
	if err != nil {
		return nil
	}
	if err := conn.AddMatchSignal(dbus.WithMatchInterface("org.freedesktop.login1.Manager"), dbus.WithMatchMember("PrepareForSleep")); err != nil {
		conn.Close()
		return nil
	}
	raw := make(chan *dbus.Signal, 4)
	conn.Signal(raw)
	out := make(chan bool, 4)
	go func() {
		defer close(out)
		for sg := range raw {
			if len(sg.Body) == 1 {
				if b, ok := sg.Body[0].(bool); ok {
					out <- b
				}
			}
		}
	}()
	return out
}

func sessionGone() <-chan struct{} {
	if inferSystem || os.Getenv("DBUS_SESSION_BUS_ADDRESS") == "" {
		return nil
	}
	conn, err := dbus.ConnectSessionBus()
	if err != nil {
		return nil
	}
	raw := make(chan *dbus.Signal, 1)
	conn.Signal(raw)
	out := make(chan struct{})
	go func() {
		for range raw {
		}
		close(out)
	}()
	return out
}

func inferUsageSince(t time.Time) map[string]float64 {
	out := map[string]float64{}
	for _, ev := range readEvents(logFilter{Agent: "inference", Since: t}, true) {
		if ev.Event != "request" || ev.Data == nil {
			continue
		}
		out["requests"]++
		if v, ok := ev.Data["prompt_tokens"].(float64); ok {
			out["prompt_tokens"] += v
		}
		if v, ok := ev.Data["gen_tokens"].(float64); ok {
			out["completion_tokens"] += v
		}
	}
	if out["requests"] == 0 {
		return map[string]float64{}
	}
	return out
}
