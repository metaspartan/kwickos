package main

import (
	"bufio"
	"encoding/base64"
	"encoding/json"
	"net"
	"path/filepath"
	"strings"
	"sync"
	"testing"
)

type fakeBrowser struct {
	mu    sync.Mutex
	calls []map[string]any
}

func (f *fakeBrowser) serve(t *testing.T, ln net.Listener) {
	for {
		c, err := ln.Accept()
		if err != nil {
			return
		}
		go func(c net.Conn) {
			defer c.Close()
			r := bufio.NewReader(c)
			for {
				line, err := r.ReadBytes('\n')
				if err != nil {
					return
				}
				var req map[string]any
				json.Unmarshal(line, &req)
				f.mu.Lock()
				f.calls = append(f.calls, req)
				f.mu.Unlock()
				var resp map[string]any
				p, _ := req["params"].(map[string]any)
				switch req["method"] {
				case "session.hello":
					resp = map[string]any{"result": map[string]any{"agent": p["agent"], "granted": true, "scripts": p["scripts"]}}
				case "page.screenshot":
					resp = map[string]any{"result": map[string]any{"png": base64.StdEncoding.EncodeToString([]byte("\x89PNG fake")), "width": 800, "height": 600, "url": "https://example.org/"}}
				case "page.accessibility":
					resp = map[string]any{"result": map[string]any{"outline": "- link \"More\" [ref=e1]", "title": "Example", "url": "https://example.org/"}}
				case "page.navigate":
					if strings.HasPrefix(p["url"].(string), "file:") {
						resp = map[string]any{"error": map[string]any{"code": -32007, "message": "agents may open http, https, about:blank and kwick:newtab addresses only"}}
					} else {
						resp = map[string]any{"result": map[string]any{"tab": 3, "url": p["url"], "title": "Example"}}
					}
				default:
					resp = map[string]any{"result": map[string]any{"ok": true}}
				}
				resp["jsonrpc"] = "2.0"
				resp["id"] = req["id"]
				b, _ := json.Marshal(resp)
				c.Write(append(b, '\n'))
			}
		}(c)
	}
}

func (f *fakeBrowser) methods() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	var out []string
	for _, c := range f.calls {
		out = append(out, c["method"].(string))
	}
	return out
}

func TestBrowserToolsDeclared(t *testing.T) {
	c, ok := capByName(browserCap)
	if !ok || c.Default != "allow" || c.Privileged {
		t.Fatalf("browser capability %+v", c)
	}
	n := 0
	for _, tl := range toolTable() {
		if !strings.HasPrefix(tl.Name, "browser_") {
			continue
		}
		n++
		if tl.Cap != browserCap {
			t.Fatalf("%s uses %s", tl.Name, tl.Cap)
		}
		if _, err := json.Marshal(tl.describe()); err != nil {
			t.Fatal(err)
		}
	}
	if n != len(browserToolDefs()) || n < 19 {
		t.Fatalf("%d browser tools", n)
	}
	if !strings.Contains(mcpInstructions, "browser_snapshot") {
		t.Fatal("instructions do not mention the browser tools")
	}
}

func TestBrowserToolsTalkToTheSocket(t *testing.T) {
	testEnv(t)
	sock := filepath.Join(t.TempDir(), "automation.sock")
	t.Setenv("KWICK_BROWSER_SOCKET", sock)
	ln, err := net.Listen("unix", sock)
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	fb := &fakeBrowser{}
	go fb.serve(t, ln)
	s := newServer("claude", nil, false)
	defer s.hangUp()

	r, err := toolByName("browser_navigate").fn(s, map[string]any{"url": "https://example.org/"})
	if err != nil {
		t.Fatal(err)
	}
	if r.Data.(map[string]any)["title"] != "Example" {
		t.Fatalf("%+v", r)
	}
	r, err = toolByName("browser_snapshot").fn(s, map[string]any{})
	if err != nil || !strings.Contains(r.Text, "[ref=e1]") || !strings.HasPrefix(r.Text, "Example\nhttps://example.org/") {
		t.Fatalf("%+v %v", r, err)
	}
	r, err = toolByName("browser_screenshot").fn(s, map[string]any{"max_width": 800})
	if err != nil || r.Mime != "image/png" || string(r.Image) != "\x89PNG fake" {
		t.Fatalf("%+v %v", r, err)
	}
	if _, err := toolByName("browser_navigate").fn(s, map[string]any{"url": "file:///etc/passwd"}); err == nil || !strings.Contains(err.Error(), "http, https") {
		t.Fatalf("file URL: %v", err)
	}
	if _, err := toolByName("browser_eval").fn(s, map[string]any{"script": "return 1"}); err != nil {
		t.Fatal(err)
	}
	got := strings.Join(fb.methods(), ",")
	want := "session.hello,page.navigate,page.accessibility,page.screenshot,page.navigate,session.hello,page.eval"
	if got != want {
		t.Fatalf("calls %s\nwant  %s", got, want)
	}
	fb.mu.Lock()
	hello := fb.calls[0]["params"].(map[string]any)
	again := fb.calls[5]["params"].(map[string]any)
	fb.mu.Unlock()
	if hello["agent"] != "claude" || hello["scripts"] != false || again["scripts"] != true {
		t.Fatalf("hello %v / %v", hello, again)
	}
}

func TestBrowserMissing(t *testing.T) {
	testEnv(t)
	t.Setenv("KWICK_BROWSER_SOCKET", filepath.Join(t.TempDir(), "none.sock"))
	t.Setenv("KWICK_BROWSER_BIN", filepath.Join(t.TempDir(), "no-browser"))
	s := newServer("codex", nil, false)
	defer s.hangUp()
	_, err := toolByName("browser_tabs").fn(s, nil)
	if err == nil || !strings.Contains(err.Error(), "not installed") {
		t.Fatalf("%v", err)
	}
}

func TestBrowserDetail(t *testing.T) {
	d := toolByName("browser_navigate").detail(nil, map[string]any{"url": "https://kde.org"})
	if d != "Go to a URL: https://kde.org" {
		t.Fatal(d)
	}
	if d := toolByName("browser_type").detail(nil, map[string]any{"text": "héllo"}); d != "Type 5 characters in K Browser" {
		t.Fatal(d)
	}
}
