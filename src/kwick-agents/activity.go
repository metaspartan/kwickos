package main

import (
	"bufio"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
	"sync"
	"syscall"
	"time"
)

const (
	logRetention    = 30 * 24 * time.Hour
	logMaxTotal     = 256 << 20
	logMaxSessions  = 1000
	logMaxSession   = 16 << 20
	engineLogMax    = 8 << 20
	engineLogKeep   = 3
	sessionEnvVar   = "KWICK_AGENT_SESSION"
	activitySchema  = 1
	actTimeFmt      = "2006-01-02T15:04:05.000000Z"
	maxFilesTouched = 200
)

var (
	sessionIDRe  = regexp.MustCompile(`^[0-9]{8}T[0-9]{6}Z-[a-z0-9][a-z0-9._-]{0,40}-[0-9a-f]{6}$`)
	idCleanRe    = regexp.MustCompile(`[^a-z0-9._-]+`)
	rotatedLogRe = regexp.MustCompile(`\.jsonl\.[0-9]$`)
)

func activityRoot() string {
	return filepath.Join(xdg("XDG_STATE_HOME", ".local/state"), "kwick", "agents", "logs")
}

func sessionsDir() string { return filepath.Join(activityRoot(), "sessions") }

func engineLogsDir() string { return filepath.Join(activityRoot(), "inference") }

type actEvent struct {
	Time     string         `json:"time"`
	Session  string         `json:"session,omitempty"`
	Agent    string         `json:"agent,omitempty"`
	Kind     string         `json:"kind,omitempty"`
	Event    string         `json:"event"`
	Level    string         `json:"level,omitempty"`
	Message  string         `json:"message,omitempty"`
	Tool     string         `json:"tool,omitempty"`
	Args     string         `json:"args,omitempty"`
	Decision string         `json:"decision,omitempty"`
	OK       *bool          `json:"ok,omitempty"`
	Error    string         `json:"error,omitempty"`
	Duration float64        `json:"duration_ms,omitempty"`
	Files    []string       `json:"files,omitempty"`
	Data     map[string]any `json:"data,omitempty"`
	Seq      int64          `json:"seq,omitempty"`
}

func boolp(b bool) *bool { return &b }

type activityWriter struct {
	mu       sync.Mutex
	path     string
	disabled string
	limit    int64
}

var (
	actOpen = func(p string) (io.WriteCloser, error) {
		return os.OpenFile(p, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
	}
	actNow      = time.Now
	actWarnOnce sync.Once
)

func (w *activityWriter) write(ev actEvent) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.disabled != "" {
		return errors.New(w.disabled)
	}
	if ev.Time == "" {
		ev.Time = actNow().UTC().Format(actTimeFmt)
	}
	ev.Message = clip(redactString(ev.Message), 2000)
	ev.Error = clip(redactString(ev.Error), 2000)
	ev.Args = clip(redactString(ev.Args), 1000)
	if ev.Data != nil {
		ev.Data, _ = redactValue(ev.Data).(map[string]any)
	}
	if len(ev.Files) > maxFilesTouched {
		ev.Files = append(ev.Files[:maxFilesTouched:maxFilesTouched], fmt.Sprintf("… %d more", len(ev.Files)-maxFilesTouched))
	}
	b, err := json.Marshal(ev)
	if err != nil {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(w.path), 0o700); err != nil {
		return w.fail(err)
	}
	if w.limit > 0 {
		if st, err := os.Stat(w.path); err == nil && st.Size() > w.limit && ev.Event != "stop" {
			return nil
		}
	}
	f, err := actOpen(w.path)
	if err != nil {
		return w.fail(err)
	}
	_, err = f.Write(append(b, '\n'))
	if cerr := f.Close(); err == nil {
		err = cerr
	}
	if err != nil {
		return w.fail(err)
	}
	return nil
}

func (w *activityWriter) fail(err error) error {
	msg := "activity log: " + err.Error()
	if isNoSpace(err) {
		msg = "activity log stopped: the disk is full (" + shortPath(filepath.Dir(w.path)) + ")"
		w.disabled = msg
	} else if errors.Is(err, fs.ErrPermission) {
		msg = "activity log stopped: cannot write " + shortPath(w.path) + " (permission denied)"
		w.disabled = msg
	}
	actWarnOnce.Do(func() { warnf("%s", msg) })
	return errors.New(msg)
}

type agentSession struct {
	ID      string
	Agent   string
	Kind    string
	Started time.Time
	w       *activityWriter
	ended   bool
	mu      sync.Mutex
	tools   int
	errs    int
	files   map[string]bool
	usage   map[string]float64
}

func newSessionID(agent string) string {
	var b [3]byte
	rand.Read(b[:])
	a := strings.ToLower(agent)
	a = idCleanRe.ReplaceAllString(a, "-")
	a = strings.Trim(a, "-.")
	if a == "" {
		a = "agent"
	}
	if len(a) > 40 {
		a = a[:40]
	}
	return actNow().UTC().Format("20060102T150405Z") + "-" + a + "-" + hex.EncodeToString(b[:])
}

func sessionPath(id string) string { return filepath.Join(sessionsDir(), id+".jsonl") }

func startSession(agent, kind string, data map[string]any) *agentSession {
	pruneLogs()
	s := &agentSession{ID: newSessionID(agent), Agent: agent, Kind: kind, Started: actNow(), files: map[string]bool{}, usage: map[string]float64{}}
	s.w = &activityWriter{path: sessionPath(s.ID), limit: logMaxSession}
	if data == nil {
		data = map[string]any{}
	}
	data["pid"] = os.Getpid()
	data["version"] = version
	s.w.write(actEvent{Session: s.ID, Agent: agent, Kind: kind, Event: "start", Data: data})
	return s
}

func attachSession(id, agent string) *agentSession {
	if !sessionIDRe.MatchString(id) || !exists(sessionPath(id)) {
		return nil
	}
	return &agentSession{ID: id, Agent: agent, Kind: "mcp", Started: actNow(), w: &activityWriter{path: sessionPath(id), limit: logMaxSession}, ended: true, files: map[string]bool{}, usage: map[string]float64{}}
}

func (s *agentSession) log(ev actEvent) {
	if s == nil {
		return
	}
	ev.Session = s.ID
	if ev.Agent == "" {
		ev.Agent = s.Agent
	}
	s.mu.Lock()
	if ev.Event == "tool" {
		s.tools++
	}
	if ev.Level == "error" || (ev.OK != nil && !*ev.OK) {
		s.errs++
	}
	for _, f := range ev.Files {
		s.files[f] = true
	}
	s.mu.Unlock()
	s.w.write(ev)
}

func (s *agentSession) addUsage(k string, v float64) {
	if s == nil {
		return
	}
	s.mu.Lock()
	s.usage[k] += v
	s.mu.Unlock()
}

func (s *agentSession) errorf(f string, a ...any) {
	s.log(actEvent{Event: "error", Level: "error", Error: fmt.Sprintf(f, a...)})
}

func (s *agentSession) end(code int, reason string, extra map[string]any) {
	if s == nil {
		return
	}
	s.mu.Lock()
	if s.ended {
		s.mu.Unlock()
		return
	}
	s.ended = true
	data := map[string]any{"exit_code": code, "tool_calls": s.tools, "errors": s.errs}
	for k, v := range extra {
		data[k] = v
	}
	if len(s.usage) > 0 {
		u := map[string]any{}
		for k, v := range s.usage {
			u[k] = v
		}
		data["usage"] = u
	}
	var files []string
	for f := range s.files {
		files = append(files, f)
	}
	s.mu.Unlock()
	sort.Strings(files)
	if changed, ok := extra["files_changed"].([]string); ok {
		delete(data, "files_changed")
		seen := map[string]bool{}
		for _, f := range files {
			seen[f] = true
		}
		for _, f := range changed {
			if !seen[f] {
				files = append(files, f)
			}
		}
	}
	ok := code == 0
	lvl := ""
	if !ok {
		lvl = "error"
	}
	s.w.write(actEvent{Session: s.ID, Agent: s.Agent, Kind: s.Kind, Event: "stop", Level: lvl, OK: boolp(ok), Message: reason,
		Duration: float64(actNow().Sub(s.Started).Milliseconds()), Files: files, Data: data})
}

func isNoSpace(err error) bool {
	return errors.Is(err, syscall.ENOSPC) || errors.Is(err, syscall.EDQUOT)
}

type sessionSummary struct {
	ID        string         `json:"id"`
	Agent     string         `json:"agent"`
	Kind      string         `json:"kind"`
	Started   string         `json:"started"`
	Ended     string         `json:"ended,omitempty"`
	State     string         `json:"state"`
	ExitCode  *int           `json:"exit_code,omitempty"`
	Duration  float64        `json:"duration_ms"`
	ToolCalls int            `json:"tool_calls"`
	Errors    int            `json:"errors"`
	Model     string         `json:"model,omitempty"`
	Endpoint  string         `json:"endpoint,omitempty"`
	Sandbox   *bool          `json:"sandbox,omitempty"`
	Project   string         `json:"project,omitempty"`
	Files     int            `json:"files"`
	Usage     map[string]any `json:"usage,omitempty"`
	LastError string         `json:"last_error,omitempty"`
	Message   string         `json:"message,omitempty"`
	Path      string         `json:"path"`
	Size      int64          `json:"size"`
}

func pidAlive(pid int) bool {
	if pid <= 1 {
		return false
	}
	err := syscall.Kill(pid, 0)
	return err == nil || errors.Is(err, syscall.EPERM)
}

func numInt(v any) int {
	switch x := v.(type) {
	case float64:
		return int(x)
	case int:
		return x
	case json.Number:
		n, _ := x.Int64()
		return int(n)
	}
	return 0
}

func scanEvents(p string, fn func(ev actEvent, raw []byte) bool) (int, error) {
	f, err := os.Open(p)
	if err != nil {
		return 0, err
	}
	defer f.Close()
	sc := bufio.NewScanner(f)
	sc.Buffer(make([]byte, 64<<10), 4<<20)
	bad := 0
	for sc.Scan() {
		line := sc.Bytes()
		if len(strings.TrimSpace(string(line))) == 0 {
			continue
		}
		var ev actEvent
		if json.Unmarshal(line, &ev) != nil || ev.Event == "" {
			bad++
			continue
		}
		if !fn(ev, line) {
			break
		}
	}
	return bad, sc.Err()
}

func summarizeSession(p string) (sessionSummary, bool) {
	id := strings.TrimSuffix(filepath.Base(p), ".jsonl")
	s := sessionSummary{ID: id, Path: p, State: "unknown"}
	if st, err := os.Stat(p); err == nil {
		s.Size = st.Size()
	}
	pid := 0
	var started time.Time
	seen := false
	scanEvents(p, func(ev actEvent, _ []byte) bool {
		seen = true
		switch ev.Event {
		case "start":
			s.Agent, s.Kind, s.Started = ev.Agent, ev.Kind, ev.Time
			started, _ = time.Parse(time.RFC3339Nano, ev.Time)
			if ev.Data != nil {
				pid = numInt(ev.Data["pid"])
				if m, ok := ev.Data["model"].(string); ok {
					s.Model = m
				}
				if m, ok := ev.Data["endpoint"].(string); ok {
					s.Endpoint = m
				}
				if b, ok := ev.Data["sandbox"].(bool); ok {
					s.Sandbox = boolp(b)
				}
				if m, ok := ev.Data["project"].(string); ok {
					s.Project = m
				}
			}
			s.State = "running"
		case "tool":
			s.ToolCalls++
			if ev.OK != nil && !*ev.OK {
				s.Errors++
				s.LastError = ev.Error
			}
		case "error":
			s.Errors++
			s.LastError = ev.Error
		case "stop":
			s.Ended = ev.Time
			s.Duration = ev.Duration
			s.Message = ev.Message
			s.Files = len(ev.Files)
			if ev.Data != nil {
				c := numInt(ev.Data["exit_code"])
				s.ExitCode = &c
				if u, ok := ev.Data["usage"].(map[string]any); ok {
					s.Usage = u
				}
				if n := numInt(ev.Data["tool_calls"]); n > s.ToolCalls {
					s.ToolCalls = n
				}
			}
			if ev.OK != nil && *ev.OK {
				s.State = "ok"
			} else {
				s.State = "failed"
				if s.LastError == "" {
					s.LastError = ev.Message
				}
			}
		}
		return true
	})
	if !seen {
		return s, false
	}
	if s.State == "running" && !pidAlive(pid) {
		s.State = "interrupted"
		if s.LastError == "" {
			s.LastError = "the session ended without a stop record (crash, power loss or kill)"
		}
	}
	if s.State == "running" && !started.IsZero() {
		s.Duration = float64(actNow().Sub(started).Milliseconds())
	}
	if s.Agent == "" && sessionIDRe.MatchString(id) {
		rest := strings.SplitN(id, "-", 2)[1]
		s.Agent = rest[:strings.LastIndex(rest, "-")]
	}
	return s, true
}

func sessionFiles() []string {
	ents, err := os.ReadDir(sessionsDir())
	if err != nil {
		return nil
	}
	var out []string
	for _, e := range ents {
		if e.Type().IsRegular() && strings.HasSuffix(e.Name(), ".jsonl") {
			out = append(out, filepath.Join(sessionsDir(), e.Name()))
		}
	}
	sort.Strings(out)
	return out
}

type logFilter struct {
	Agent   string
	Session string
	Since   time.Time
	Search  string
	Kind    string
	State   string
	Errors  bool
	Limit   int
}

func (f logFilter) matchSession(s sessionSummary) bool {
	if f.Agent != "" && s.Agent != f.Agent {
		return false
	}
	if f.Session != "" && s.ID != f.Session {
		return false
	}
	if f.Kind != "" && s.Kind != f.Kind {
		return false
	}
	if f.State != "" && s.State != f.State {
		return false
	}
	if !f.Since.IsZero() && s.Ended != "" {
		if t, err := time.Parse(time.RFC3339Nano, s.Ended); err == nil && t.Before(f.Since) {
			return false
		}
	}
	return true
}

func listSessions(f logFilter) []sessionSummary {
	out := []sessionSummary{}
	files := sessionFiles()
	stop := ""
	for i := len(files) - 1; i >= 0; i-- {
		stamp := strings.SplitN(filepath.Base(files[i]), "-", 2)[0]
		if stop != "" && stamp != stop {
			break
		}
		s, ok := summarizeSession(files[i])
		if !ok || !f.matchSession(s) {
			continue
		}
		if f.Search != "" && !fileContains(files[i], f.Search) && !strings.Contains(strings.ToLower(s.Agent), strings.ToLower(f.Search)) {
			continue
		}
		out = append(out, s)
		if f.Limit > 0 && len(out) >= f.Limit && stop == "" {
			stop = stamp
		}
	}
	sort.SliceStable(out, func(i, j int) bool {
		if out[i].Started != out[j].Started {
			return out[i].Started > out[j].Started
		}
		return out[i].ID > out[j].ID
	})
	if f.Limit > 0 && len(out) > f.Limit {
		out = out[:f.Limit]
	}
	return out
}

func fileContains(p, q string) bool {
	q = strings.ToLower(q)
	found := false
	scanEvents(p, func(_ actEvent, raw []byte) bool {
		if strings.Contains(strings.ToLower(string(raw)), q) {
			found = true
			return false
		}
		return true
	})
	return found
}

func (f logFilter) matchEvent(ev actEvent, raw []byte) bool {
	if f.Agent != "" && ev.Agent != f.Agent {
		return false
	}
	if f.Session != "" && ev.Session != f.Session {
		return false
	}
	if f.Errors && ev.Level != "error" && (ev.OK == nil || *ev.OK) {
		return false
	}
	if !f.Since.IsZero() {
		t, err := time.Parse(time.RFC3339Nano, ev.Time)
		if err != nil || !t.After(f.Since) {
			return false
		}
	}
	if f.Search != "" && !strings.Contains(strings.ToLower(string(raw)), strings.ToLower(f.Search)) {
		return false
	}
	return true
}

func readEvents(f logFilter, engines bool) []actEvent {
	var all []actEvent
	files := sessionFiles()
	if f.Session != "" {
		files = []string{sessionPath(f.Session)}
	}
	if engines && f.Session == "" {
		files = append(files, engineLogFiles()...)
	}
	for _, p := range files {
		if f.Session == "" && !f.Since.IsZero() {
			if st, err := os.Stat(p); err == nil && st.ModTime().Before(f.Since) {
				continue
			}
		}
		scanEvents(p, func(ev actEvent, raw []byte) bool {
			if f.matchEvent(ev, raw) {
				all = append(all, ev)
			}
			return true
		})
	}
	sort.SliceStable(all, func(i, j int) bool { return all[i].Time < all[j].Time })
	if f.Limit > 0 && len(all) > f.Limit {
		all = all[len(all)-f.Limit:]
	}
	if all == nil {
		all = []actEvent{}
	}
	return all
}

func engineLogFiles() []string {
	ents, err := os.ReadDir(engineLogsDir())
	if err != nil {
		return nil
	}
	var out []string
	for _, e := range ents {
		n := e.Name()
		if e.Type().IsRegular() && (strings.HasSuffix(n, ".jsonl") || rotatedLogRe.MatchString(n)) {
			out = append(out, filepath.Join(engineLogsDir(), n))
		}
	}
	sort.Slice(out, func(i, j int) bool { return out[i] > out[j] })
	return out
}

var pruneMu sync.Mutex

type pruneResult struct {
	Removed int   `json:"removed"`
	Freed   int64 `json:"freed"`
	Kept    int   `json:"kept"`
	Bytes   int64 `json:"bytes"`
}

func pruneLogs() pruneResult {
	pruneMu.Lock()
	defer pruneMu.Unlock()
	var r pruneResult
	files := sessionFiles()
	type fi struct {
		p    string
		size int64
		mod  time.Time
	}
	var list []fi
	for _, p := range files {
		st, err := os.Stat(p)
		if err != nil {
			continue
		}
		list = append(list, fi{p, st.Size(), st.ModTime()})
	}
	sort.Slice(list, func(i, j int) bool { return list[i].mod.After(list[j].mod) })
	var total int64
	now := actNow()
	for i, f := range list {
		drop := now.Sub(f.mod) > logRetention || i >= logMaxSessions || total+f.size > logMaxTotal
		if drop && sessionLive(f.p) {
			drop = false
		}
		if drop {
			if os.Remove(f.p) == nil {
				r.Removed++
				r.Freed += f.size
			}
			continue
		}
		total += f.size
		r.Kept++
	}
	r.Bytes = total
	for _, p := range engineLogFiles() {
		if st, err := os.Stat(p); err == nil && now.Sub(st.ModTime()) > logRetention {
			if os.Remove(p) == nil {
				r.Removed++
				r.Freed += st.Size()
			}
		} else if err == nil {
			r.Bytes += st.Size()
		}
	}
	return r
}

func sessionLive(p string) bool {
	live := false
	scanEvents(p, func(ev actEvent, _ []byte) bool {
		if ev.Event == "start" && ev.Data != nil {
			live = pidAlive(numInt(ev.Data["pid"]))
		}
		if ev.Event == "stop" {
			live = false
		}
		return true
	})
	return live
}

func rotateFile(p string, max int64, keep int) {
	st, err := os.Stat(p)
	if err != nil || st.Size() <= max {
		return
	}
	for i := keep - 1; i >= 1; i-- {
		os.Rename(fmt.Sprintf("%s.%d", p, i), fmt.Sprintf("%s.%d", p, i+1))
	}
	os.Rename(p, p+".1")
}

type engineLogger struct {
	w      *activityWriter
	engine string
	mu     sync.Mutex
	n      int
}

func newEngineLogger(engine string) *engineLogger {
	p := filepath.Join(engineLogsDir(), engine+".jsonl")
	rotateFile(p, engineLogMax, engineLogKeep)
	return &engineLogger{w: &activityWriter{path: p}, engine: engine}
}

func (l *engineLogger) log(ev actEvent) {
	if l == nil {
		return
	}
	l.mu.Lock()
	l.n++
	if l.n%200 == 0 {
		rotateFile(l.w.path, engineLogMax, engineLogKeep)
	}
	l.mu.Unlock()
	ev.Agent = "inference"
	ev.Kind = "inference"
	if ev.Data == nil {
		ev.Data = map[string]any{}
	}
	ev.Data["engine"] = l.engine
	l.w.write(ev)
}

func filesChangedSince(root string, since time.Time, limit int, budget time.Duration) []string {
	if root == "" || !projectOK(root) {
		return nil
	}
	deadline := time.Now().Add(budget)
	var out []string
	visited := 0
	filepath.WalkDir(root, func(p string, d fs.DirEntry, err error) error {
		if err != nil {
			return nil
		}
		visited++
		if visited%256 == 0 && time.Now().After(deadline) {
			return filepath.SkipAll
		}
		if d.IsDir() {
			switch d.Name() {
			case ".git", "node_modules", ".venv", "venv", "__pycache__", "target", ".cache", "dist", "build", ".next", ".tox":
				if p != root {
					return filepath.SkipDir
				}
			}
			return nil
		}
		if !d.Type().IsRegular() {
			return nil
		}
		info, err := d.Info()
		if err != nil || !info.ModTime().After(since) {
			return nil
		}
		rel, _ := filepath.Rel(root, p)
		out = append(out, rel)
		if len(out) >= limit {
			return filepath.SkipAll
		}
		return nil
	})
	sort.Strings(out)
	return out
}

var pathArgKeys = map[string]bool{"path": true, "file": true, "filename": true, "dest": true, "destination": true, "target": true, "src": true, "source": true, "dir": true, "directory": true, "folder": true, "paths": true, "files": true, "from": true, "to": true}

func toolFiles(args map[string]any) []string {
	var out []string
	for k, v := range args {
		if !pathArgKeys[strings.ToLower(k)] {
			continue
		}
		switch x := v.(type) {
		case string:
			if strings.HasPrefix(x, "/") || strings.HasPrefix(x, "~") {
				out = append(out, x)
			}
		case []any:
			for _, e := range x {
				if s, ok := e.(string); ok && (strings.HasPrefix(s, "/") || strings.HasPrefix(s, "~")) {
					out = append(out, s)
				}
			}
		}
	}
	sort.Strings(out)
	return out
}
