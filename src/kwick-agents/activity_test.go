package main

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"testing"
	"time"
)

func TestSessionLifecycleAndSummary(t *testing.T) {
	testEnv(t)
	s := startSession("codex", "run", map[string]any{"command": "codex", "sandbox": true, "project": "/tmp/p", "model": "gpt", "endpoint": "https://u:secretpw@api.example.com/v1"})
	if !sessionIDRe.MatchString(s.ID) {
		t.Fatalf("bad id %q", s.ID)
	}
	if !strings.HasPrefix(sessionPath(s.ID), filepath.Join(os.Getenv("XDG_STATE_HOME"), "kwick", "agents", "logs", "sessions")) {
		t.Fatalf("path %s", sessionPath(s.ID))
	}
	s.log(actEvent{Event: "tool", Tool: "read_file", Args: summarizeArgs(map[string]any{"path": "/tmp/p/a.go", "token": "abc"}, 200), OK: boolp(true), Files: []string{"/tmp/p/a.go"}})
	s.log(actEvent{Event: "tool", Tool: "run_command", Args: "cmd=\"curl -H 'Authorization: Bearer sk-ant-abcdefghijklmnop'\"", OK: boolp(false), Error: "denied"})
	s.addUsage("prompt_tokens", 12)
	s.end(0, "exited normally", map[string]any{"files_changed": []string{"b.go"}})
	s.end(3, "again", nil)
	raw, _ := os.ReadFile(sessionPath(s.ID))
	if bytes.Contains(raw, []byte("secretpw")) || bytes.Contains(raw, []byte("sk-ant-abcdefghijklmnop")) || bytes.Contains(raw, []byte("token=abc")) {
		t.Fatalf("secret written to the log:\n%s", raw)
	}
	if n := bytes.Count(raw, []byte("\n")); n != 4 {
		t.Fatalf("want 4 lines, got %d:\n%s", n, raw)
	}
	sum, ok := summarizeSession(sessionPath(s.ID))
	if !ok || sum.Agent != "codex" || sum.Kind != "run" || sum.State != "ok" || sum.ToolCalls != 2 || sum.Errors != 1 || sum.Files != 2 || sum.Model != "gpt" || sum.Sandbox == nil || !*sum.Sandbox {
		t.Fatalf("%+v", sum)
	}
	if sum.Usage["prompt_tokens"] != 12.0 {
		t.Fatalf("usage %v", sum.Usage)
	}
	if sum.ExitCode == nil || *sum.ExitCode != 0 {
		t.Fatal("exit code")
	}
}

func TestSessionInterruptedWhenPidGone(t *testing.T) {
	testEnv(t)
	id := "20261201T100000Z-goose-abcdef"
	os.MkdirAll(sessionsDir(), 0o700)
	line, _ := json.Marshal(actEvent{Time: "2026-12-01T10:00:00Z", Session: id, Agent: "goose", Kind: "run", Event: "start", Data: map[string]any{"pid": 999999}})
	os.WriteFile(sessionPath(id), append(line, '\n'), 0o600)
	sum, ok := summarizeSession(sessionPath(id))
	if !ok || sum.State != "interrupted" || sum.LastError == "" {
		t.Fatalf("%+v", sum)
	}
	live := startSession("aider", "run", nil)
	if s2, _ := summarizeSession(sessionPath(live.ID)); s2.State != "running" {
		t.Fatalf("own session should be running: %+v", s2)
	}
}

func TestListSessionsAndReadEventsFilters(t *testing.T) {
	testEnv(t)
	base := time.Now().Add(-5 * time.Hour).UTC()
	actNow = func() time.Time { return base }
	defer func() { actNow = time.Now }()
	a := startSession("codex", "run", nil)
	a.log(actEvent{Event: "tool", Tool: "write_file", Args: "path=/x/needle.txt", OK: boolp(true)})
	a.end(0, "", nil)
	actNow = func() time.Time { return base.Add(2 * time.Hour) }
	b := startSession("goose", "run", nil)
	b.errorf("model unreachable")
	b.end(2, "exited with status 2", nil)
	ss := listSessions(logFilter{})
	if len(ss) != 2 || ss[0].Agent != "goose" || ss[0].State != "failed" || ss[1].Agent != "codex" {
		t.Fatalf("%+v", ss)
	}
	if got := listSessions(logFilter{Agent: "codex"}); len(got) != 1 {
		t.Fatalf("%+v", got)
	}
	if got := listSessions(logFilter{Search: "needle"}); len(got) != 1 || got[0].Agent != "codex" {
		t.Fatalf("%+v", got)
	}
	evs := readEvents(logFilter{Since: base.Add(time.Hour)}, false)
	for _, e := range evs {
		if e.Agent != "goose" {
			t.Fatalf("since filter let through %+v", e)
		}
	}
	if len(evs) != 3 {
		t.Fatalf("want 3 goose events, got %d", len(evs))
	}
	errs := readEvents(logFilter{Errors: true}, false)
	if len(errs) != 2 {
		t.Fatalf("errors: %+v", errs)
	}
	if got := readEvents(logFilter{Limit: 2}, false); len(got) != 2 || got[1].Event != "stop" {
		t.Fatalf("limit: %+v", got)
	}
	if got := readEvents(logFilter{Session: a.ID}, false); len(got) != 3 {
		t.Fatalf("session: %+v", got)
	}
}

func TestCorruptLinesAreSkipped(t *testing.T) {
	testEnv(t)
	s := startSession("aider", "run", nil)
	f, _ := os.OpenFile(sessionPath(s.ID), os.O_APPEND|os.O_WRONLY, 0o600)
	f.WriteString("{\"time\":\"2026-12-01T00:00:00Z\",\"ev\n\x00\x00garbage\n")
	f.Close()
	s.end(0, "", nil)
	sum, ok := summarizeSession(sessionPath(s.ID))
	if !ok || sum.State != "ok" {
		t.Fatalf("%+v", sum)
	}
	bad, _ := scanEvents(sessionPath(s.ID), func(actEvent, []byte) bool { return true })
	if bad != 2 {
		t.Fatalf("bad lines %d", bad)
	}
}

type failWriter struct{ err error }

func (f failWriter) Write([]byte) (int, error) { return 0, f.err }
func (f failWriter) Close() error              { return nil }

func TestActivityLogDiskFullDisablesQuietly(t *testing.T) {
	testEnv(t)
	calls := 0
	actOpen = func(p string) (io.WriteCloser, error) {
		calls++
		return failWriter{&os.PathError{Op: "write", Path: p, Err: syscall.ENOSPC}}, nil
	}
	defer func() {
		actOpen = func(p string) (io.WriteCloser, error) {
			return os.OpenFile(p, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
		}
	}()
	s := startSession("codex", "run", nil)
	s.log(actEvent{Event: "tool", Tool: "x"})
	s.end(0, "", nil)
	if calls != 1 {
		t.Fatalf("writer should stop after ENOSPC, %d attempts", calls)
	}
	if err := s.w.write(actEvent{Event: "x"}); err == nil || !strings.Contains(err.Error(), "disk is full") {
		t.Fatalf("%v", err)
	}
}

func TestPruneLogsRetentionAndCap(t *testing.T) {
	testEnv(t)
	os.MkdirAll(sessionsDir(), 0o700)
	old := filepath.Join(sessionsDir(), "20200101T000000Z-codex-aaaaaa.jsonl")
	os.WriteFile(old, []byte(`{"event":"start","data":{"pid":999999}}`+"\n"), 0o600)
	past := time.Now().Add(-40 * 24 * time.Hour)
	os.Chtimes(old, past, past)
	keep := startSession("codex", "run", nil)
	keep.end(0, "", nil)
	os.MkdirAll(engineLogsDir(), 0o700)
	eng := filepath.Join(engineLogsDir(), "llama.cpp.jsonl.3")
	os.WriteFile(eng, []byte("{}\n"), 0o600)
	os.Chtimes(eng, past, past)
	r := pruneLogs()
	if exists(old) || exists(eng) || !exists(sessionPath(keep.ID)) || r.Removed < 1 {
		t.Fatalf("%+v old=%v eng=%v", r, exists(old), exists(eng))
	}
}

func TestEngineLogRotation(t *testing.T) {
	testEnv(t)
	os.MkdirAll(engineLogsDir(), 0o700)
	p := filepath.Join(engineLogsDir(), "vllm.jsonl")
	os.WriteFile(p, bytes.Repeat([]byte("x"), engineLogMax+1), 0o600)
	l := newEngineLogger("vllm")
	l.log(actEvent{Event: "start"})
	if st, _ := os.Stat(p + ".1"); st == nil || st.Size() != engineLogMax+1 {
		t.Fatal("not rotated")
	}
	b, _ := os.ReadFile(p)
	var ev actEvent
	if json.Unmarshal(bytes.TrimSpace(b), &ev) != nil || ev.Agent != "inference" || ev.Data["engine"] != "vllm" {
		t.Fatalf("%s", b)
	}
}

func TestFilesChangedSince(t *testing.T) {
	h := testEnv(t)
	proj := filepath.Join(h, "proj")
	os.MkdirAll(filepath.Join(proj, "src"), 0o755)
	os.MkdirAll(filepath.Join(proj, "node_modules", "x"), 0o755)
	old := filepath.Join(proj, "old.txt")
	os.WriteFile(old, []byte("x"), 0o644)
	past := time.Now().Add(-time.Hour)
	os.Chtimes(old, past, past)
	since := time.Now().Add(-time.Minute)
	os.WriteFile(filepath.Join(proj, "src", "new.go"), []byte("x"), 0o644)
	os.WriteFile(filepath.Join(proj, "node_modules", "x", "skip.js"), []byte("x"), 0o644)
	got := filesChangedSince(proj, since, 10, time.Second)
	if len(got) != 1 || got[0] != filepath.Join("src", "new.go") {
		t.Fatalf("%v", got)
	}
	if filesChangedSince(h, since, 10, time.Second) != nil {
		t.Fatal("the home folder itself is not a project")
	}
}

func TestToolFiles(t *testing.T) {
	got := toolFiles(map[string]any{"path": "/a", "paths": []any{"/b", "rel"}, "content": "/not"})
	if strings.Join(got, ",") != "/a,/b" {
		t.Fatalf("%v", got)
	}
}

func TestParseSince(t *testing.T) {
	now := time.Date(2026, 12, 2, 15, 30, 0, 0, time.UTC)
	for in, want := range map[string]time.Time{
		"30m":        now.Add(-30 * time.Minute),
		"2h":         now.Add(-2 * time.Hour),
		"7d":         now.Add(-7 * 24 * time.Hour),
		"today":      time.Date(2026, 12, 2, 0, 0, 0, 0, time.UTC),
		"2026-12-01": time.Date(2026, 12, 1, 0, 0, 0, 0, time.UTC),
		"":           {},
	} {
		got, err := parseSince(in, now)
		if err != nil || !got.Equal(want) {
			t.Errorf("%q: %v %v", in, got, err)
		}
	}
	if _, err := parseSince("soon", now); err == nil {
		t.Fatal("want error")
	}
}

func TestExportRedactsAgain(t *testing.T) {
	h := testEnv(t)
	s := startSession("codex", "run", nil)
	s.end(0, "", nil)
	f, _ := os.OpenFile(sessionPath(s.ID), os.O_APPEND|os.O_WRONLY, 0o600)
	line, _ := json.Marshal(actEvent{Time: time.Now().UTC().Format(time.RFC3339Nano), Session: s.ID, Agent: "codex", Event: "error", Error: "Authorization: Bearer abcdefghijklmnopqrstuvwxyz", Data: map[string]any{"api_key": "plain"}})
	f.Write(append(line, '\n'))
	f.Close()
	dest := filepath.Join(h, "export.jsonl")
	n, err := exportLogs(logFilter{}, true, dest)
	if err != nil || n != 3 {
		t.Fatalf("%d %v", n, err)
	}
	b, _ := os.ReadFile(dest)
	if bytes.Contains(b, []byte("abcdefghijklmnopqrstuvwxyz")) || bytes.Contains(b, []byte("plain")) {
		t.Fatalf("%s", b)
	}
	if st, _ := os.Stat(dest); st.Mode().Perm() != 0o600 {
		t.Fatalf("mode %v", st.Mode())
	}
}

func TestFollowLogsPrintsNewEvents(t *testing.T) {
	testEnv(t)
	first := startSession("codex", "run", nil)
	var out bytes.Buffer
	stop := make(chan struct{})
	done := make(chan struct{})
	go func() {
		followLogs(logFilter{Agent: "goose"}, false, &out, false, stop, 20*time.Millisecond)
		close(done)
	}()
	time.Sleep(80 * time.Millisecond)
	first.log(actEvent{Event: "tool", Tool: "ignored"})
	g := startSession("goose", "run", nil)
	g.log(actEvent{Event: "tool", Tool: "list_dir"})
	time.Sleep(150 * time.Millisecond)
	close(stop)
	<-done
	s := out.String()
	if !strings.Contains(s, "list_dir") || strings.Contains(s, "ignored") || !strings.Contains(s, "start") {
		t.Fatalf("%q", s)
	}
}

func TestIsNoSpace(t *testing.T) {
	if !isNoSpace(&os.PathError{Err: syscall.ENOSPC}) || isNoSpace(errors.New("x")) {
		t.Fatal()
	}
}
