package main

import (
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"syscall"
	"time"
)

type serviceStatus struct {
	Enabled      bool       `json:"enabled"`
	Running      bool       `json:"running"`
	Healthy      bool       `json:"healthy"`
	PID          int        `json:"pid"`
	URL          string     `json:"url"`
	AnthropicURL string     `json:"anthropic_url"`
	Host         string     `json:"host"`
	LAN          bool       `json:"lan"`
	LANURL       string     `json:"lan_url,omitempty"`
	Port         int        `json:"port"`
	Alias        string     `json:"alias"`
	KeyEnv       string     `json:"key_env"`
	KeySet       bool       `json:"key_set"`
	IdleSeconds  int        `json:"idle_seconds"`
	HeadroomMB   int64      `json:"vram_headroom_mb"`
	Sandbox      bool       `json:"sandbox"`
	Supervisor   string     `json:"supervisor"`
	Loaded       []string   `json:"loaded"`
	Log          string     `json:"log"`
	EventLog     string     `json:"event_log"`
	Health       *svcHealth `json:"health,omitempty"`
}

func pidFile() string { return filepath.Join(inferRunDir(), "pid") }

func readPid() int {
	n, _ := strconv.Atoi(readTrim(pidFile()))
	if n <= 1 {
		return 0
	}
	cl, err := os.ReadFile(fmt.Sprintf("/proc/%d/cmdline", n))
	if err != nil || !strings.Contains(string(cl), "inference\x00service\x00run") {
		return 0
	}
	return n
}

func serviceRunning() bool { return readPid() > 0 }

func autostartPath() string {
	return filepath.Join(xdg("XDG_CONFIG_HOME", ".config"), "autostart", "kwick-inference.desktop")
}

func serviceEnabled(cfg *inferConfig) bool {
	if inferSystem {
		out, err := exec.Command("systemctl", "is-enabled", "kwick-inference.service").Output()
		return err == nil && strings.TrimSpace(string(out)) == "enabled"
	}
	return exists(autostartPath())
}

func maxHeadroom(hw Hardware) int64 {
	var h int64 = 512
	for _, d := range hw.Devices {
		if d.Vendor == hw.Accelerator && displayHeadroomMB(d) > h {
			h = displayHeadroomMB(d)
		}
	}
	return h
}

func getServiceStatus(cfg *inferConfig) serviceStatus {
	s := serviceStatus{URL: cfg.baseURL() + "/v1", AnthropicURL: cfg.baseURL(), Host: cfg.host(), LAN: cfg.LAN, Port: cfg.port(), Alias: inferAlias,
		KeyEnv: inferKeyEnv, KeySet: keyStored(), IdleSeconds: cfg.idle(), Sandbox: cfg.sandbox(), Loaded: []string{}, Log: inferLogPath()}
	s.Enabled = serviceEnabled(cfg)
	if cfg.LAN {
		if a := lanAddress(); a != "" {
			s.LANURL = fmt.Sprintf("http://%s:%d/v1", a, cfg.port())
		}
	}
	s.Supervisor = "kwick-agents"
	if inferSystem {
		s.Supervisor = "kinit"
	}
	s.HeadroomMB = maxHeadroom(detectHardware())
	s.PID = readPid()
	s.Running = s.PID > 0
	s.Health = readHealth()
	s.EventLog = filepath.Join(engineLogsDir(), activeEngine(cfg).ID+".jsonl")
	if s.Running || inferSystem {
		key, _ := inferKey(false)
		if healthy(cfg, key) {
			s.Healthy = true
			s.Running = true
			if activeEngine(cfg).Router {
				s.Loaded = loadedModels(cfg, key)
			} else if cfg.Model != "" {
				s.Loaded = []string{inferAlias}
			}
		}
	}
	return s
}

func apiGet(cfg *inferConfig, key, p string, timeout time.Duration) ([]byte, int, error) {
	req, err := http.NewRequest("GET", cfg.baseURL()+p, nil)
	if err != nil {
		return nil, 0, err
	}
	if key != "" {
		req.Header.Set("Authorization", "Bearer "+key)
	}
	c := &http.Client{Timeout: timeout}
	resp, err := c.Do(req)
	if err != nil {
		return nil, 0, err
	}
	defer resp.Body.Close()
	b, err := io.ReadAll(io.LimitReader(resp.Body, 4<<20))
	return b, resp.StatusCode, err
}

func healthy(cfg *inferConfig, key string) bool {
	_, code, err := apiGet(cfg, key, "/health", 3*time.Second)
	return err == nil && code == 200
}

func loadedModels(cfg *inferConfig, key string) []string {
	b, code, err := apiGet(cfg, key, "/models", 5*time.Second)
	out := []string{}
	if err != nil || code != 200 {
		return out
	}
	var r struct {
		Data []struct {
			ID     string `json:"id"`
			Status struct {
				Value string `json:"value"`
			} `json:"status"`
		} `json:"data"`
	}
	if json.Unmarshal(b, &r) == nil {
		for _, d := range r.Data {
			if d.Status.Value == "loaded" || d.Status.Value == "loading" {
				out = append(out, d.ID)
			}
		}
	}
	return out
}

func portBusy(port int) bool {
	c, err := net.DialTimeout("tcp", fmt.Sprintf("127.0.0.1:%d", port), 500*time.Millisecond)
	if err != nil {
		return false
	}
	c.Close()
	return true
}

func iniQuote(s string) string {
	if strings.ContainsAny(s, ";#\n\r=") {
		return strconv.Quote(s)
	}
	return s
}

func presetText(cfg *inferConfig, mc *ModelCatalog, hw Hardware, root string) (string, error) {
	var b strings.Builder
	b.WriteString("version = 1\n\n[*]\n")
	fmt.Fprintf(&b, "c = %d\n", cfg.ctx())
	b.WriteString("jinja = true\n")
	b.WriteString("fit = on\n")
	fmt.Fprintf(&b, "fit-target = %d\n", maxHeadroom(hw))
	fmt.Fprintf(&b, "fit-ctx = %d\n", 4096)
	b.WriteString("load-on-startup = false\n")
	if p := runtime.GOMAXPROCS(0); p < runtime.NumCPU() {
		fmt.Fprintf(&b, "threads = %d\n", p)
	}
	section := func(name string, m *ModelEntry) {
		fmt.Fprintf(&b, "\n[%s]\n", name)
		fmt.Fprintf(&b, "model = %s\n", iniQuote(filepath.Join(root, m.ID, filepath.FromSlash(m.Files[0].Name))))
		if sh, err := modelShape(m); err == nil && sh.ContextMax > 0 && int64(cfg.ctx()) > sh.ContextMax {
			fmt.Fprintf(&b, "c = %d\n", sh.ContextMax)
		}
	}
	var ids []string
	byID := map[string]*ModelEntry{}
	unverified := false
	for _, m := range mc.Models {
		if m.format() != "gguf" {
			if m.ID == cfg.Model {
				return "", fmt.Errorf("the selected model %s is a %s model; llama.cpp serves GGUF only (kwick-agents inference engine use vllm, sglang or rad)", m.ID, m.format())
			}
			continue
		}
		inst, ver := installedModel(m)
		if inst && ver {
			ids = append(ids, m.ID)
			byID[m.ID] = m
		} else if inst && m.ID == cfg.Model {
			unverified = true
		}
	}
	sort.Strings(ids)
	if cur, ok := byID[cfg.Model]; ok {
		section(inferAlias, cur)
	} else if unverified {
		return "", fmt.Errorf("the selected model %s did not pass its sha256 check (kwick-agents inference model pull %s)", cfg.Model, cfg.Model)
	} else if cfg.Model != "" {
		return "", fmt.Errorf("the selected model %s is not downloaded (kwick-agents inference model pull %s)", cfg.Model, cfg.Model)
	}
	for _, id := range ids {
		section(id, byID[id])
	}
	return b.String(), nil
}

func writePreset(cfg *inferConfig) error {
	mc, err := loadModelCatalog()
	if err != nil {
		return err
	}
	txt, err := presetText(cfg, mc, detectHardware(), inferModelsDir())
	if err != nil {
		return err
	}
	if err := os.MkdirAll(inferRunDir(), 0o700); err != nil {
		return err
	}
	return writeFileAtomic(filepath.Join(inferRunDir(), "models.ini"), []byte(txt), 0o600)
}

func serverArgs(cfg *inferConfig, engine, run string, hw Hardware) []string {
	a := []string{filepath.Join(engine, "llama-server"),
		"--host", cfg.host(), "--port", strconv.Itoa(cfg.port()),
		"--api-key-file", filepath.Join(run, "api-key"),
		"--cors-origins", "localhost",
		"--models-preset", filepath.Join(run, "models.ini"),
		"--models-max", "1",
		"--models-memory-margin", strconv.FormatInt(maxHeadroom(hw), 10),
	}
	if cfg.idle() > 0 {
		a = append(a, "--sleep-idle-seconds", strconv.Itoa(cfg.idle()))
	}
	return append(a, "--no-webui")
}

func sandboxEnv() []string {
	return []string{"PATH=/usr/bin:/bin", "HOME=/tmp", "LANG=C.UTF-8", "TMPDIR=/tmp", "LLAMA_CACHE=/tmp/llama-cache", "LLAMA_LOG_COLORS=off"}
}

func serverEnv(run string) []string {
	return append(sandboxEnv(), "LLAMA_ARG_API_KEY_FILE="+filepath.Join(run, "api-key"), "LLAMA_ARG_CORS_ORIGINS=localhost")
}

func sandboxCmd(cfg *inferConfig, engine, models, backend string, argv []string) *exec.Cmd {
	return sandboxCmdExtra(cfg, engine, models, backend, argv, nil)
}

func sandboxCmdExtra(cfg *inferConfig, engine, models, backend string, argv, extra []string) *exec.Cmd {
	bw := lookPath("bwrap")
	if !cfg.sandbox() || bw == "" {
		c := exec.Command(argv[0], argv[1:]...)
		c.Env = sandboxEnv()
		c.Dir = "/"
		return c
	}
	c := exec.Command(bw, append(inferBwrapArgs(engine, models, inferRunDir(), backend, extra...), argv...)...)
	c.Env = sandboxEnv()
	return c
}

func inferBwrapArgs(engine, models, run, backend string, extra ...string) []string {
	a := []string{"--die-with-parent", "--unshare-all", "--share-net", "--unshare-user", "--disable-userns", "--cap-drop", "ALL", "--new-session", "--ro-bind", "/usr", "/usr"}
	for _, d := range []string{"/bin", "/sbin", "/lib", "/lib64", "/lib32", "/libx32"} {
		fi, err := os.Lstat(d)
		if err != nil {
			continue
		}
		if fi.Mode()&os.ModeSymlink != 0 {
			t, _ := os.Readlink(d)
			a = append(a, "--symlink", t, d)
		} else if fi.IsDir() {
			a = append(a, "--ro-bind", d, d)
		}
	}
	a = append(a, "--ro-bind", "/etc", "/etc", "--ro-bind-try", "/sys", "/sys", "--proc", "/proc", "--dev", "/dev",
		"--tmpfs", "/tmp", "--tmpfs", "/home", "--tmpfs", "/run", "--dir", "/var", "--tmpfs", "/var/tmp", "--tmpfs", "/root")
	for _, d := range gpuDeviceNodes(backend) {
		a = append(a, "--dev-bind", d, d)
	}
	a = append(a, "--ro-bind", engine, engine)
	if models != "" {
		a = append(a, "--ro-bind", models, models)
	}
	if run != "" && exists(run) {
		a = append(a, "--ro-bind", run, run)
	}
	a = append(a, extra...)
	return append(a, "--chdir", "/tmp", "--")
}

func rotateLog(p string) {
	if st, err := os.Stat(p); err == nil && st.Size() > 5<<20 {
		os.Rename(p, p+".1")
	}
}

func cmdInferService(o iopts, pos []string) int {
	sub := "status"
	if len(pos) > 0 {
		sub = pos[0]
	}
	var err error
	cfg := loadInferConfig()
	switch sub {
	case "run":
		return serviceRun(cfg)
	case "start":
		err = startService(cfg, o)
	case "stop":
		err = stopService()
	case "restart":
		err = restartService()
	case "enable":
		err = enableService(cfg, o, true)
	case "disable":
		err = enableService(cfg, o, false)
	case "status":
		s := getServiceStatus(cfg)
		if o.json {
			emitJSON(map[string]any{"schema": 1, "service": s})
		} else {
			st := "stopped"
			if s.Running {
				st = fmt.Sprintf("running (pid %d)", s.PID)
				if s.Healthy {
					st += ", healthy"
				}
			}
			fmt.Printf("%s on %s; enabled: %v; loaded: %s\n", st, s.URL, s.Enabled, strings.Join(s.Loaded, ", "))
		}
	case "logs", "log":
		if inferSystem {
			args := []string{"-u", "kwick-inference", "-n", strconv.Itoa(o.n)}
			if o.follow {
				args = append(args, "-f")
			}
			c := exec.Command("journalctl", args...)
			c.Stdout, c.Stderr = os.Stdout, os.Stderr
			err = c.Run()
			break
		}
		if !exists(inferLogPath()) {
			fmt.Println("-- no log yet --")
			return 0
		}
		args := []string{"-n", strconv.Itoa(o.n), inferLogPath()}
		if o.follow {
			args = append([]string{"-f"}, args...)
		}
		c := exec.Command("tail", args...)
		c.Stdout, c.Stderr = os.Stdout, os.Stderr
		err = c.Run()
	default:
		warnf("usage: kwick-agents inference service enable|disable|start|stop|restart|status|logs [-n N] [-f]")
		return 2
	}
	if err != nil {
		warnf("%v", err)
		return 1
	}
	return 0
}

func prepareRun(cfg *inferConfig) (*inferState, error) {
	d := activeEngine(cfg)
	st, ok := loadEngineState(d)
	if !ok {
		if d.Entry != inferEntryName {
			return nil, fmt.Errorf("%s is not installed (kwick-agents inference engine install %s)", d.Title, d.ID)
		}
		return nil, fmt.Errorf("the engine is not installed (kwick-agents inference install)")
	}
	if cfg.Model == "" {
		return nil, fmt.Errorf("no model selected (kwick-agents inference use best, or use ID)")
	}
	if err := os.MkdirAll(inferRunDir(), 0o700); err != nil {
		return nil, err
	}
	os.Chmod(inferRunDir(), 0o700)
	key, err := inferKey(true)
	if err != nil {
		return nil, err
	}
	if err := writeFileAtomic(filepath.Join(inferRunDir(), "api-key"), []byte(key+"\n"), 0o600); err != nil {
		return nil, err
	}
	if d.Router {
		if err := writePreset(cfg); err != nil {
			return nil, err
		}
	} else if _, err := servedModel(cfg, d); err != nil {
		return nil, err
	}
	os.MkdirAll(inferModelsDir(), 0o755)
	if err := writeEndpoint(cfg); err != nil {
		warnf("cannot write %s: %v", endpointPath(), err)
	}
	return st, nil
}

func serviceRun(cfg *inferConfig) int {
	if p := readPid(); p > 0 && p != os.Getpid() {
		warnf("the inference service already runs (pid %d)", p)
		return 1
	}
	os.MkdirAll(inferRunDir(), 0o700)
	lf, err := os.OpenFile(filepath.Join(inferRunDir(), "service.lock"), os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		warnf("%v", friendlyWriteErr(inferRunDir(), err))
		return 1
	}
	defer lf.Close()
	if err := syscall.Flock(int(lf.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		warnf("the inference service is already starting in another process")
		return 1
	}
	st, err := prepareRun(cfg)
	if err != nil {
		warnf("%v", err)
		return 1
	}
	if err := writeFileAtomic(pidFile(), []byte(strconv.Itoa(os.Getpid())+"\n"), 0o600); err != nil {
		warnf("%v", err)
		return 1
	}
	defer os.Remove(pidFile())
	d := activeEngine(cfg)
	if !cfg.sandbox() {
		warnf("%s runs WITHOUT the bubblewrap sandbox", d.Title)
	} else if lookPath("bwrap") == "" {
		warnf("bubblewrap is not installed; %s runs without a sandbox", d.Title)
	}
	sig := make(chan os.Signal, 2)
	signal.Notify(sig, syscall.SIGTERM, syscall.SIGINT, syscall.SIGHUP)
	hw := detectHardware()
	sv := &supervisor{
		title:       d.Title,
		engine:      d.ID,
		logger:      newEngineLogger(d.ID),
		out:         os.Stdout,
		sig:         sig,
		sleep:       sleepEvents(),
		gone:        sessionGone(),
		notify:      func(t, b string) { notifyUser(t, b, "normal") },
		maxFails:    5,
		window:      2 * time.Minute,
		backoffBase: 2 * time.Second,
		backoffMax:  30 * time.Second,
		healthEvery: 5 * time.Second,
		healthFails: 4,
		startGrace:  d.StartWait + 30*time.Second,
		stopWait:    10 * time.Second,
		resumeGrace: 20 * time.Second,
	}
	if sv.startGrace < 90*time.Second {
		sv.startGrace = 90 * time.Second
	}
	sv.preflight = func() error { return portConflict(cfg.port()) }
	sv.health = func() bool {
		key, _ := inferKey(false)
		return healthy(cfg, key)
	}
	sv.reload = func() error {
		cfg = loadInferConfig()
		st2, err := prepareRun(cfg)
		if err != nil {
			return err
		}
		st = st2
		return nil
	}
	sv.start = func(tap *engineTap) (*exec.Cmd, error) {
		d = activeEngine(cfg)
		sv.title, sv.engine = d.Title, d.ID
		if sv.logger.engine != d.ID {
			sv.logger = newEngineLogger(d.ID)
			tap.log = sv.logger
		}
		var m *ModelEntry
		if !d.Router {
			var err error
			if m, err = servedModel(cfg, d); err != nil {
				return nil, err
			}
		}
		key, _ := inferKey(false)
		argv, env, extra := engineServe(d, st, cfg, hw, m, key)
		c := sandboxCmdExtra(cfg, st.Dir, inferModelsDir(), st.Backend, argv, extra)
		c.Env = env
		c.Stdout, c.Stderr = tap, tap
		fmt.Fprintf(os.Stderr, "%s kwick-inference: starting %s %s (%s) on %s:%d, model %s as %q\n", nowStamp(), d.Title, st.Build, st.Backend, cfg.host(), cfg.port(), cfg.Model, inferAlias)
		sv.logger.log(actEvent{Event: "config", Data: map[string]any{"build": st.Build, "backend": st.Backend, "model": cfg.Model, "port": cfg.port(), "sandbox": cfg.sandbox(), "ctx": cfg.ctx()}})
		if err := c.Start(); err != nil {
			return nil, err
		}
		return c, nil
	}
	return sv.run()
}

func selfExe() string {
	if p, err := os.Executable(); err == nil {
		return p
	}
	return selfPath
}

func startService(cfg *inferConfig, o iopts) error {
	if inferSystem {
		return runSystemctl("start")
	}
	if p := readPid(); p > 0 {
		say("the inference service already runs (pid %d) on %s/v1", p, cfg.baseURL())
		return nil
	}
	if err := portConflict(cfg.port()); err != nil {
		return err
	}
	if free, err := diskFree(filepath.Dir(inferLogPath())); err == nil && free < 16<<20 {
		return fmt.Errorf("the disk is full (%s free in %s); the server needs room for its logs and cache", humanBytes(free), shortPath(filepath.Dir(inferLogPath())))
	}
	if o.noSandbox {
		f := false
		cfg.Sandbox = &f
		saveInferConfig(cfg)
	}
	if _, err := prepareRun(cfg); err != nil {
		return err
	}
	os.MkdirAll(filepath.Dir(inferLogPath()), 0o755)
	rotateLog(inferLogPath())
	lf, err := os.OpenFile(inferLogPath(), os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o600)
	if err != nil {
		return err
	}
	defer lf.Close()
	os.Remove(healthPath())
	devnull, _ := os.Open(os.DevNull)
	c := exec.Command(selfExe(), "inference", "service", "run")
	c.Stdin, c.Stdout, c.Stderr = devnull, lf, lf
	c.Env = os.Environ()
	c.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	if err := c.Start(); err != nil {
		return err
	}
	c.Process.Release()
	key, _ := inferKey(false)
	wait := activeEngine(cfg).StartWait
	if wait < 60*time.Second {
		wait = 60 * time.Second
	}
	deadline := time.Now().Add(wait)
	for time.Now().Before(deadline) {
		if healthy(cfg, key) {
			say("Local endpoint running: %s/v1 (Anthropic: %s/v1/messages), model %q = %s", cfg.baseURL(), cfg.baseURL(), inferAlias, cfg.Model)
			say("The key is in $%s for agents started by kwick-agents; %s describes the endpoint", inferKeyEnv, shortPath(endpointPath()))
			auditLog(auditEntry{Agent: "inference", Tool: "cli", Capability: "inference.manage", Decision: "start", OK: true, Summary: "service started with " + cfg.Model})
			return nil
		}
		if h := readHealth(); h != nil && h.State == "failed" && time.Since(deadline.Add(-wait)) > time.Second {
			return serviceFailure(h)
		}
		if readPid() == 0 && time.Since(deadline.Add(-wait)) > 3*time.Second {
			break
		}
		time.Sleep(300 * time.Millisecond)
	}
	if h := readHealth(); h != nil && h.Reason != "" {
		return serviceFailure(h)
	}
	return fmt.Errorf("the service did not come up; see: kwick-agents inference service logs")
}

func serviceFailure(h *svcHealth) error {
	msg := h.Reason
	if h.Hint != "" {
		msg += ". " + h.Hint
	}
	return fmt.Errorf("%s (details: kwick-agents logs --agent inference)", msg)
}

func stopService() error {
	if inferSystem {
		return runSystemctl("stop")
	}
	p := readPid()
	if p == 0 {
		os.Remove(healthPath())
		say("the inference service is not running")
		return nil
	}
	syscall.Kill(p, syscall.SIGTERM)
	for i := 0; i < 150; i++ {
		if readPid() == 0 {
			say("inference service stopped")
			return nil
		}
		time.Sleep(100 * time.Millisecond)
	}
	syscall.Kill(p, syscall.SIGKILL)
	os.Remove(pidFile())
	return nil
}

func restartService() error {
	if inferSystem {
		return runSystemctl("restart")
	}
	cfg := loadInferConfig()
	if p := readPid(); p > 0 {
		if _, err := prepareRun(cfg); err != nil {
			return err
		}
		syscall.Kill(p, syscall.SIGHUP)
		key, _ := inferKey(false)
		time.Sleep(500 * time.Millisecond)
		n := int(activeEngine(cfg).StartWait / (300 * time.Millisecond))
		if n < 100 {
			n = 100
		}
		for i := 0; i < n; i++ {
			if healthy(cfg, key) {
				say("inference service restarted with %s", cfg.Model)
				return nil
			}
			time.Sleep(300 * time.Millisecond)
		}
		return fmt.Errorf("the service did not come back; see: kwick-agents inference service logs")
	}
	return startService(cfg, iopts{})
}

func runSystemctl(verb string, extra ...string) error {
	if !isRoot() {
		return reexecRoot(append([]string{"inference"}, inferRawArgs...))
	}
	c := exec.Command("systemctl", append(append([]string{verb}, extra...), "kwick-inference.service")...)
	c.Stdout, c.Stderr = os.Stdout, os.Stderr
	return c.Run()
}

const autostartText = `[Desktop Entry]
Type=Application
Name=KwickOS local models
Comment=Starts the local inference endpoint (kwick-agents inference service enable)
Exec=/usr/bin/kwick-agents inference service start
NoDisplay=true
X-KDE-autostart-phase=2
X-GNOME-Autostart-enabled=true
`

func enableService(cfg *inferConfig, o iopts, on bool) error {
	if inferSystem {
		if on {
			if _, err := prepareRun(cfg); err != nil {
				return err
			}
			return runSystemctl("enable", "--now")
		}
		return runSystemctl("disable", "--now")
	}
	cfg.Enabled = on
	if err := saveInferConfig(cfg); err != nil {
		return err
	}
	if on {
		if err := writeFileAtomic(autostartPath(), []byte(autostartText), 0o644); err != nil {
			return err
		}
		say("The local endpoint now starts at login (%s)", shortPath(autostartPath()))
		return startService(cfg, o)
	}
	os.Remove(autostartPath())
	say("The local endpoint no longer starts at login")
	return stopService()
}

func servedModel(cfg *inferConfig, d *engineDef) (*ModelEntry, error) {
	mc, err := loadModelCatalog()
	if err != nil {
		return nil, err
	}
	m, err := mc.find(cfg.Model)
	if err != nil {
		return nil, err
	}
	if !d.canRun(m) {
		return nil, fmt.Errorf("%s cannot serve %s (a %s model); choose a model it runs or another engine", d.Title, m.ID, m.format())
	}
	inst, ver := installedModel(m)
	if !inst {
		return nil, fmt.Errorf("the selected model %s is not downloaded (kwick-agents inference model pull %s)", m.ID, m.ID)
	}
	if !ver {
		return nil, fmt.Errorf("the selected model %s did not pass its sha256 check (kwick-agents inference model pull %s)", m.ID, m.ID)
	}
	return m, nil
}
