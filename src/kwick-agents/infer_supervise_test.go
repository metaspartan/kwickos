package main

import (
	"io"
	"os"
	"os/exec"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"testing"
	"time"
)

func TestEngineTapParsesEngines(t *testing.T) {
	testEnv(t)
	l := newEngineLogger("llama.cpp")
	tap := newEngineTap(io.Discard, l)
	io.WriteString(tap, "prompt eval time =      35.71 ms /    13 tokens (    2.75 ms per token,   364.06 tokens per second)\n")
	io.WriteString(tap, "       eval time =     627.18 ms /    50 tokens (   12.54 ms per token,    79.72 tokens per second)\n      total time =     662.89 ms /    63 tokens\n")
	io.WriteString(tap, "INFO 12-01 10:00:00 metrics.py:345] Avg prompt throughput: 120.5 tokens/s, Avg generation throughput: 45.2 tokens/s, Running: 2 reqs, Swapped: 0 reqs, Pending: 3 reqs, GPU KV cache usage: 12.5%, CPU KV cache usage: 0.0%.\n")
	io.WriteString(tap, "[2026-12-01 10:00:00] Decode batch. #running-req: 1, #token: 1234, token usage: 0.02, gen throughput (token/s): 56.78, #queue-req: 4\n")
	io.WriteString(tap, "ggml_backend_cuda_buffer_type_alloc_buffer: allocating 9000 MiB on device 0: cudaMalloc failed: out of memory\n")
	io.WriteString(tap, "partial line without newline")
	evs := readEvents(logFilter{Agent: "inference"}, true)
	kinds := map[string]actEvent{}
	for _, e := range evs {
		kinds[e.Event] = e
	}
	r := kinds["request"]
	if r.Data["prompt_tokens"] != 13.0 || r.Data["gen_tokens"] != 50.0 || r.Data["gen_tps"] != 79.72 || r.Data["engine"] != "llama.cpp" {
		t.Fatalf("request %+v", r)
	}
	var vllm, sgl *actEvent
	for i := range evs {
		if evs[i].Event == "throughput" {
			if _, ok := evs[i].Data["kv_cache_pct"]; ok {
				vllm = &evs[i]
			} else {
				sgl = &evs[i]
			}
		}
	}
	if vllm == nil || vllm.Data["queued"] != 3.0 || vllm.Data["running"] != 2.0 || vllm.Data["prompt_tps"] != 120.5 {
		t.Fatalf("vllm %+v", vllm)
	}
	if sgl == nil || sgl.Data["queued"] != 4.0 || sgl.Data["gen_tps"] != 56.78 {
		t.Fatalf("sglang %+v", sgl)
	}
	if kinds["oom"].Level != "error" || tap.oom == "" {
		t.Fatalf("oom %+v", kinds["oom"])
	}
	u := inferUsageSince(time.Now().Add(-time.Minute))
	if u["requests"] != 1 || u["prompt_tokens"] != 13 || u["completion_tokens"] != 50 {
		t.Fatalf("%v", u)
	}
}

func TestClassifyExit(t *testing.T) {
	testEnv(t)
	oomKilled = func(int) bool { return false }
	defer func() { oomKilled = kernelOOMKilled }()
	run := func(script string) error { return exec.Command("sh", "-c", script).Run() }
	tap := newEngineTap(nil, newEngineLogger("x"))
	if x := classifyExit("E", run("kill -9 $$"), tap, 1, false); !strings.Contains(x.Reason, "signal 9") || x.Hint == "" {
		t.Fatalf("%+v", x)
	}
	if x := classifyExit("E", run("kill -11 $$"), tap, 1, false); !strings.Contains(x.Reason, "crashed") {
		t.Fatalf("%+v", x)
	}
	io.WriteString(tap, "torch.OutOfMemoryError: CUDA out of memory. Tried to allocate 2 GiB\n")
	if x := classifyExit("E", run("exit 1"), tap, 1, false); !x.OOM {
		t.Fatalf("%+v", x)
	}
	tap.reset()
	io.WriteString(tap, "error: couldn't bind HTTP server socket, hostname: 127.0.0.1, port: 11435\n")
	if x := classifyExit("E", run("exit 1"), tap, 1, false); !x.Port {
		t.Fatalf("%+v", x)
	}
	tap.reset()
	if x := classifyExit("E", nil, tap, 1, true); !x.Hang {
		t.Fatalf("%+v", x)
	}
	oomKilled = func(int) bool { return true }
	if x := classifyExit("E", run("kill -9 $$"), tap, 1, false); !x.OOM || !strings.Contains(x.Reason, "kernel") {
		t.Fatalf("%+v", x)
	}
}

type notes struct {
	mu   sync.Mutex
	list []string
}

func (n *notes) add(t, b string) { n.mu.Lock(); n.list = append(n.list, t+": "+b); n.mu.Unlock() }
func (n *notes) all() string     { n.mu.Lock(); defer n.mu.Unlock(); return strings.Join(n.list, "\n") }

func testSupervisor(start func(tap *engineTap) (*exec.Cmd, error), health func() bool) (*supervisor, chan os.Signal, chan bool, *notes) {
	sig := make(chan os.Signal, 2)
	sl := make(chan bool, 2)
	n := &notes{}
	return &supervisor{
		title: "Fake engine", engine: "fake", start: start, health: health, logger: newEngineLogger("fake"),
		sig: sig, sleep: sl, notify: n.add, maxFails: 3, window: time.Minute, backoffBase: time.Millisecond, backoffMax: 5 * time.Millisecond,
		healthEvery: 20 * time.Millisecond, healthFails: 2, startGrace: 50 * time.Millisecond, stopWait: time.Second, resumeGrace: 300 * time.Millisecond,
	}, sig, sl, n
}

func shellStart(script string, count *atomic.Int32) func(tap *engineTap) (*exec.Cmd, error) {
	return func(tap *engineTap) (*exec.Cmd, error) {
		count.Add(1)
		c := exec.Command("sh", "-c", script)
		c.Stdout, c.Stderr = tap, tap
		return c, c.Start()
	}
}

func TestSupervisorGivesUpOnCrashLoop(t *testing.T) {
	testEnv(t)
	oomKilled = func(int) bool { return false }
	defer func() { oomKilled = kernelOOMKilled }()
	var starts atomic.Int32
	sv, _, _, n := testSupervisor(shellStart("echo 'CUDA error: out of memory'; exit 1", &starts), func() bool { return false })
	if code := sv.run(); code != 1 {
		t.Fatalf("code %d", code)
	}
	if starts.Load() != 3 {
		t.Fatalf("starts %d", starts.Load())
	}
	h := readHealth()
	if h == nil || h.State != "failed" || !h.OOM || !strings.Contains(h.Reason, "3 times") || h.Hint == "" {
		t.Fatalf("%+v", h)
	}
	if s := n.all(); strings.Count(s, "restarted") != 1 || !strings.Contains(s, "stopped") {
		t.Fatalf("notifications:\n%s", s)
	}
	crashes := 0
	for _, e := range readEvents(logFilter{Agent: "inference"}, true) {
		if e.Event == "crash" {
			crashes++
		}
	}
	if crashes != 3 {
		t.Fatalf("crash events %d", crashes)
	}
}

func TestSupervisorRestartsHungEngine(t *testing.T) {
	testEnv(t)
	var starts, checks atomic.Int32
	sv, sig, _, _ := testSupervisor(shellStart("exec sleep 30", &starts), nil)
	sv.health = func() bool {
		n := checks.Add(1)
		return n <= 2 || starts.Load() >= 2
	}
	done := make(chan int)
	go func() { done <- sv.run() }()
	deadline := time.Now().Add(5 * time.Second)
	for starts.Load() < 2 && time.Now().Before(deadline) {
		time.Sleep(10 * time.Millisecond)
	}
	for time.Now().Before(deadline) {
		if h := readHealth(); h != nil && h.State == "running" && h.Restarts == 1 {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	sig <- syscall.SIGTERM
	if code := <-done; code != 0 {
		t.Fatalf("code %d", code)
	}
	if starts.Load() != 2 {
		t.Fatalf("starts %d", starts.Load())
	}
	hang := false
	for _, e := range readEvents(logFilter{Agent: "inference"}, true) {
		if e.Event == "crash" && e.Data["hang"] == true {
			hang = true
		}
	}
	if !hang {
		t.Fatal("no hang event")
	}
	if h := readHealth(); h == nil || h.State != "stopped" {
		t.Fatalf("%+v", h)
	}
}

func TestSupervisorRechecksAfterResume(t *testing.T) {
	testEnv(t)
	var starts atomic.Int32
	var up atomic.Bool
	up.Store(true)
	sv, sig, sl, _ := testSupervisor(shellStart("exec sleep 30", &starts), func() bool { return up.Load() })
	done := make(chan int)
	go func() { done <- sv.run() }()
	time.Sleep(100 * time.Millisecond)
	sl <- true
	up.Store(false)
	time.Sleep(30 * time.Millisecond)
	sl <- false
	time.Sleep(150 * time.Millisecond)
	up.Store(true)
	time.Sleep(150 * time.Millisecond)
	sig <- syscall.SIGTERM
	<-done
	if starts.Load() != 1 {
		t.Fatalf("restarted during the resume grace: %d starts", starts.Load())
	}
	var seen []string
	for _, e := range readEvents(logFilter{Agent: "inference"}, true) {
		seen = append(seen, e.Event)
	}
	s := strings.Join(seen, ",")
	if !strings.Contains(s, "suspend") || !strings.Contains(s, "resume,ready") {
		t.Fatalf("%s", s)
	}
}

func TestSupervisorResumeRestartsDeadServer(t *testing.T) {
	testEnv(t)
	var starts atomic.Int32
	sv, sig, sl, _ := testSupervisor(shellStart("exec sleep 30", &starts), nil)
	sv.resumeGrace = 50 * time.Millisecond
	var resumed atomic.Bool
	sv.health = func() bool { return !resumed.Load() || starts.Load() >= 2 }
	done := make(chan int)
	go func() { done <- sv.run() }()
	time.Sleep(80 * time.Millisecond)
	resumed.Store(true)
	sl <- false
	deadline := time.Now().Add(3 * time.Second)
	for starts.Load() < 2 && time.Now().Before(deadline) {
		time.Sleep(10 * time.Millisecond)
	}
	sig <- syscall.SIGTERM
	<-done
	if starts.Load() != 2 {
		t.Fatalf("starts %d", starts.Load())
	}
}

func TestSupervisorStopsOnPortConflictAndPreflight(t *testing.T) {
	testEnv(t)
	var starts atomic.Int32
	sv, _, _, n := testSupervisor(shellStart("echo 'error: couldn'\"'\"'t bind HTTP server socket, port: 11435' >&2; exit 1", &starts), func() bool { return false })
	if code := sv.run(); code != 1 || starts.Load() != 1 {
		t.Fatalf("code %d starts %d", code, starts.Load())
	}
	if h := readHealth(); h == nil || h.State != "failed" || !strings.Contains(h.Reason, "port") {
		t.Fatalf("%+v", h)
	}
	if !strings.Contains(n.all(), "port in use") {
		t.Fatal(n.all())
	}
	sv2, _, _, _ := testSupervisor(shellStart("exit 0", &starts), func() bool { return false })
	sv2.preflight = func() error { return errPortTaken }
	if code := sv2.run(); code != 1 {
		t.Fatal(code)
	}
	if h := readHealth(); h == nil || h.Reason != errPortTaken.Error() {
		t.Fatalf("%+v", h)
	}
}

var errPortTaken = &os.SyscallError{Syscall: "bind", Err: syscall.EADDRINUSE}

func TestSupervisorReloadOnHangup(t *testing.T) {
	testEnv(t)
	var starts, reloads atomic.Int32
	sv, sig, _, _ := testSupervisor(shellStart("exec sleep 30", &starts), func() bool { return true })
	sv.reload = func() error { reloads.Add(1); return nil }
	done := make(chan int)
	go func() { done <- sv.run() }()
	time.Sleep(60 * time.Millisecond)
	sig <- syscall.SIGHUP
	deadline := time.Now().Add(3 * time.Second)
	for starts.Load() < 2 && time.Now().Before(deadline) {
		time.Sleep(10 * time.Millisecond)
	}
	sig <- syscall.SIGTERM
	if code := <-done; code != 0 || reloads.Load() != 1 || starts.Load() != 2 {
		t.Fatalf("code %d reloads %d starts %d", code, reloads.Load(), starts.Load())
	}
}

func TestReadHealthDetectsDeadSupervisor(t *testing.T) {
	testEnv(t)
	writeHealth(svcHealth{State: "running"})
	h := readHealth()
	if h == nil || h.State != "running" {
		t.Fatalf("%+v", h)
	}
	var cur svcHealth
	readJSONFile(healthPath(), &cur)
	cur.PID = 999999
	writeJSONFile(healthPath(), cur, 0o600)
	if h := readHealth(); h == nil || h.State != "crashed" {
		t.Fatalf("%+v", h)
	}
}
