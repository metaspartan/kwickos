package main

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestMCPToolCallsLandInTheSession(t *testing.T) {
	h := testEnv(t)
	proj := filepath.Join(h, "proj")
	os.MkdirAll(proj, 0o755)
	if err := setGrant("codex", "files.write", "allow"); err != nil {
		t.Fatal(err)
	}
	if err := setGrant("codex", "packages.manage", "deny"); err != nil {
		t.Fatal(err)
	}
	s := newServer("codex", []string{proj}, false)
	s.sess = startSession("codex", "run", map[string]any{"project": proj})
	target := filepath.Join(proj, "notes.txt")
	res, _ := s.callTool("files_write", map[string]any{"path": target, "content": "token=supersecretvalue", "mode": "create"})
	if res["isError"] != false {
		t.Fatalf("%v", res)
	}
	s.callTool("packages_install", map[string]any{"packages": []any{"curl"}})
	s.sess.end(0, "", nil)
	raw, _ := os.ReadFile(sessionPath(s.sess.ID))
	if bytes.Contains(raw, []byte("supersecretvalue")) {
		t.Fatalf("secret in log:\n%s", raw)
	}
	evs := readEvents(logFilter{Session: s.sess.ID}, false)
	var tools []actEvent
	for _, e := range evs {
		if e.Event == "tool" {
			tools = append(tools, e)
		}
	}
	if len(tools) != 2 {
		t.Fatalf("%+v", evs)
	}
	w := tools[0]
	if w.Tool != "files_write" || w.OK == nil || !*w.OK || w.Decision != "allow" || len(w.Files) != 1 || w.Files[0] != target || !strings.Contains(w.Args, "path=") {
		t.Fatalf("%+v", w)
	}
	d := tools[1]
	if d.Tool != "packages_install" || d.OK == nil || *d.OK || d.Decision != "deny" || d.Level != "error" || !strings.Contains(d.Error, "Denied") {
		t.Fatalf("%+v", d)
	}
	sum, _ := summarizeSession(sessionPath(s.sess.ID))
	if sum.ToolCalls != 2 || sum.Errors != 1 || sum.Files != 1 {
		t.Fatalf("%+v", sum)
	}
}

func TestAttachSessionValidatesID(t *testing.T) {
	testEnv(t)
	if attachSession("../../etc/passwd", "x") != nil || attachSession("20261201T000000Z-codex-abcdef", "codex") != nil {
		t.Fatal("attached to a missing or invalid session")
	}
	s := startSession("codex", "run", nil)
	a := attachSession(s.ID, "codex")
	if a == nil {
		t.Fatal("no attach")
	}
	a.log(actEvent{Event: "mcp", Message: "from kwick-mcp"})
	a.end(1, "must not end the parent session", nil)
	if sum, _ := summarizeSession(sessionPath(s.ID)); sum.State != "running" {
		t.Fatalf("%+v", sum)
	}
}

func TestEndpointFromEnvRedacts(t *testing.T) {
	m, e := endpointFromEnv([]string{"PATH=/bin", "OPENAI_BASE_URL=https://user:pw123456@host/v1", "ANTHROPIC_MODEL=local"})
	if m != "local" || strings.Contains(e, "pw123456") || !strings.Contains(e, "host/v1") {
		t.Fatalf("%q %q", m, e)
	}
}
