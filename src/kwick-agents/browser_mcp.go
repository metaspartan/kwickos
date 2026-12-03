package main

import (
	"bufio"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"sync"
	"syscall"
	"time"
)

const browserCap = "browser.control"

var browserBin = "/usr/bin/kwick-browser"

func init() {
	capabilities = append(capabilities, capInfo{browserCap, "allow", "Drive K Browser: open pages, read them, click and type. K Browser also asks you the first time for each agent and shows a Stop button while one is in control", false})
}

func browserSocket() string {
	if s := os.Getenv("KWICK_BROWSER_SOCKET"); s != "" {
		return s
	}
	if d := os.Getenv("XDG_RUNTIME_DIR"); d != "" {
		return filepath.Join(d, "kwick-browser", "automation.sock")
	}
	return fmt.Sprintf("/tmp/kwick-browser-%d/automation.sock", os.Getuid())
}

type browserConn struct {
	mu      sync.Mutex
	conn    net.Conn
	r       *bufio.Reader
	next    int
	hello   bool
	scripts bool
}

var browserConns sync.Map

func browserFor(s *Server) *browserConn {
	if v, ok := browserConns.Load(s); ok {
		return v.(*browserConn)
	}
	b := &browserConn{}
	v, loaded := browserConns.LoadOrStore(s, b)
	if !loaded {
		go func() {
			<-s.gone
			if c, ok := browserConns.LoadAndDelete(s); ok {
				c.(*browserConn).close()
			}
		}()
	}
	return v.(*browserConn)
}

func (b *browserConn) close() {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.conn != nil {
		b.conn.Close()
		b.conn = nil
	}
	b.hello = false
}

func (b *browserConn) dial() error {
	if b.conn != nil {
		return nil
	}
	sock := browserSocket()
	c, err := net.DialTimeout("unix", sock, 2*time.Second)
	if err != nil {
		bin := browserBin
		if p := os.Getenv("KWICK_BROWSER_BIN"); p != "" {
			bin = p
		}
		if !exists(bin) {
			return fmt.Errorf("K Browser is not installed (%s is missing)", bin)
		}
		cmd := exec.Command(bin, "--agent-start")
		cmd.Env = os.Environ()
		cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
		if err := cmd.Start(); err != nil {
			return fmt.Errorf("could not start K Browser: %v", err)
		}
		cmd.Process.Release()
		deadline := time.Now().Add(25 * time.Second)
		for {
			time.Sleep(200 * time.Millisecond)
			if c, err = net.DialTimeout("unix", sock, 2*time.Second); err == nil {
				break
			}
			if time.Now().After(deadline) {
				return fmt.Errorf("K Browser did not start; is a graphical session running?")
			}
		}
	}
	b.conn = c
	b.r = bufio.NewReaderSize(c, 1<<20)
	b.hello = false
	return nil
}

func (b *browserConn) rpc(method string, params map[string]any) (map[string]any, error) {
	if err := b.dial(); err != nil {
		return nil, err
	}
	b.next++
	if params == nil {
		params = map[string]any{}
	}
	line, _ := json.Marshal(map[string]any{"jsonrpc": "2.0", "id": b.next, "method": method, "params": params})
	b.conn.SetDeadline(time.Now().Add(5 * time.Minute))
	if _, err := b.conn.Write(append(line, '\n')); err != nil {
		b.conn.Close()
		b.conn = nil
		return nil, fmt.Errorf("the connection to K Browser was lost; it may have been closed")
	}
	resp, err := b.r.ReadBytes('\n')
	if err != nil {
		b.conn.Close()
		b.conn = nil
		return nil, fmt.Errorf("the connection to K Browser was lost; it may have been closed")
	}
	var m struct {
		Result json.RawMessage `json:"result"`
		Error  *struct {
			Code    int    `json:"code"`
			Message string `json:"message"`
		} `json:"error"`
	}
	if err := json.Unmarshal(resp, &m); err != nil {
		return nil, fmt.Errorf("K Browser sent an unreadable reply: %v", err)
	}
	if m.Error != nil {
		return nil, fmt.Errorf("%s", m.Error.Message)
	}
	out := map[string]any{}
	if len(m.Result) > 0 && string(m.Result) != "null" {
		var v any
		json.Unmarshal(m.Result, &v)
		if mm, ok := v.(map[string]any); ok {
			out = mm
		} else {
			out["result"] = v
		}
	}
	return out, nil
}

func (b *browserConn) call(agent, method string, params map[string]any) (map[string]any, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	needScripts := method == "page.eval"
	if err := b.dial(); err != nil {
		return nil, err
	}
	if !b.hello || (needScripts && !b.scripts) {
		r, err := b.rpc("session.hello", map[string]any{"agent": agent, "scripts": needScripts})
		if err != nil {
			return nil, err
		}
		b.hello = true
		b.scripts, _ = r["scripts"].(bool)
	}
	return b.rpc(method, params)
}

type browserTool struct {
	name, title, method, desc string
	ro                        bool
	props                     map[string]any
	required                  []string
}

func tabProp() map[string]any {
	return map[string]any{"type": "integer", "description": "Tab id from browser_tabs; default is the tab the agent used last or the active one"}
}

func browserToolDefs() []browserTool {
	loc := func(p map[string]any) map[string]any {
		p["ref"] = str("Element ref from browser_snapshot, such as e12 (preferred)")
		p["selector"] = str("CSS selector")
		p["tab"] = tabProp()
		return p
	}
	return []browserTool{
		{"browser_tabs", "K Browser tabs", "tabs.list", "Open K Browser tabs with id, title, URL and which one is active (private windows are never listed).", true, map[string]any{}, nil},
		{"browser_open", "Open a browser tab", "tabs.open", "Open a new K Browser tab, optionally at an http or https URL, and wait for it to load.", false, map[string]any{"url": str("http or https URL"), "background": map[string]any{"type": "boolean"}}, nil},
		{"browser_navigate", "Go to a URL", "page.navigate", "Load an http or https URL in the tab and wait until it has loaded.", false, map[string]any{"url": str("http or https URL"), "tab": tabProp()}, []string{"url"}},
		{"browser_back", "Back", "page.back", "Go back in the tab's history.", false, map[string]any{"tab": tabProp()}, nil},
		{"browser_forward", "Forward", "page.forward", "Go forward in the tab's history.", false, map[string]any{"tab": tabProp()}, nil},
		{"browser_reload", "Reload", "page.reload", "Reload the page.", false, map[string]any{"tab": tabProp()}, nil},
		{"browser_snapshot", "Page structure", "page.accessibility", "The page as an accessibility outline: headings, landmarks, links, buttons and fields with refs (e12) for browser_click and browser_type. Start here.", true, map[string]any{"tab": tabProp(), "max_nodes": map[string]any{"type": "integer", "minimum": 20, "maximum": 20000}}, nil},
		{"browser_text", "Page text", "page.text", "Title, URL and the visible text of the page.", true, map[string]any{"tab": tabProp(), "max_chars": map[string]any{"type": "integer", "minimum": 200, "maximum": 400000}}, nil},
		{"browser_screenshot", "Page screenshot", "page.screenshot", "PNG of the visible part of the page (or the whole page); x,y in this image work with browser_click.", true, map[string]any{"tab": tabProp(), "full_page": map[string]any{"type": "boolean"}, "max_width": map[string]any{"type": "integer", "minimum": 200, "maximum": 4096}}, nil},
		{"browser_click", "Click in a page", "page.click", "Click an element by ref, CSS selector, visible text, or at x,y in screenshot pixels.", false, loc(map[string]any{"text": str("Visible text of a link or button"), "x": map[string]any{"type": "number"}, "y": map[string]any{"type": "number"}}), nil},
		{"browser_type", "Type in a page", "page.type", "Type text into a field (by ref or selector, or the focused one). clear replaces the value (default true); submit presses Enter.", false, loc(map[string]any{"text": str("Text to type"), "submit": map[string]any{"type": "boolean"}, "clear": map[string]any{"type": "boolean"}}), []string{"text"}},
		{"browser_press", "Press a key in a page", "page.press", "Press Enter, Tab, Escape, ArrowDown, PageDown and similar keys in the focused element.", false, map[string]any{"key": str("Key name"), "tab": tabProp()}, []string{"key"}},
		{"browser_scroll", "Scroll a page", "page.scroll", "Scroll by dy/dx pixels, to top or bottom, or until an element is visible.", false, loc(map[string]any{"dy": map[string]any{"type": "number"}, "dx": map[string]any{"type": "number"}, "to": str("top or bottom", "top", "bottom")}), nil},
		{"browser_wait", "Wait for a page", "page.wait", "Wait until a CSS selector or text appears, or the page finished loading.", true, map[string]any{"tab": tabProp(), "selector": str("CSS selector"), "text": str("Text"), "timeout_ms": map[string]any{"type": "integer", "minimum": 100, "maximum": 120000}}, nil},
		{"browser_eval", "Run JavaScript in a page", "page.eval", "Run a JavaScript function body in the page and return its JSON result (use return). K Browser asks the user before allowing scripts.", false, map[string]any{"script": str("Function body; may use await"), "tab": tabProp()}, []string{"script"}},
		{"browser_close_tab", "Close a tab", "tabs.close", "Close a K Browser tab by id.", false, map[string]any{"tab": tabProp()}, []string{"tab"}},
		{"browser_switch_tab", "Switch tab", "tabs.activate", "Make a tab the active one.", false, map[string]any{"tab": tabProp()}, []string{"tab"}},
		{"browser_downloads", "Browser downloads", "downloads.list", "Downloads of this browser session with state and file path.", true, map[string]any{}, nil},
		{"browser_download", "Download a file", "downloads.start", "Download an http or https URL into the Downloads folder.", false, map[string]any{"url": str("http or https URL")}, []string{"url"}},
	}
}

func browserTools() []tool {
	var out []tool
	for _, d := range browserToolDefs() {
		d := d
		out = append(out, tool{
			Name: d.name, Title: d.title, Cap: browserCap, ReadOnly: d.ro, Description: d.desc,
			Schema: obj(d.props, d.required...),
			fn:     func(s *Server, a map[string]any) (toolResult, error) { return browserRun(s, d.method, a) },
			detail: func(s *Server, a map[string]any) string { return browserDetail(d, a) },
		})
	}
	return out
}

func browserDetail(d browserTool, a map[string]any) string {
	switch d.method {
	case "page.navigate", "tabs.open", "downloads.start":
		if u := argStr(a, "url"); u != "" {
			return d.title + ": " + u
		}
	case "page.type":
		return fmt.Sprintf("Type %d characters in K Browser", len([]rune(argStr(a, "text"))))
	case "page.eval":
		return "Run JavaScript in a K Browser page"
	}
	return d.title + " in K Browser"
}

func browserAgentName(s *Server) string {
	n := s.agent
	if n == "" || n == "external" {
		if s.client != "" {
			n = s.client
		} else {
			n = "agent"
		}
	}
	return n
}

func browserRun(s *Server, method string, a map[string]any) (toolResult, error) {
	r, err := browserFor(s).call(browserAgentName(s), method, a)
	if err != nil {
		return toolResult{}, err
	}
	switch method {
	case "page.screenshot":
		data, _ := r["png"].(string)
		img, err := base64.StdEncoding.DecodeString(data)
		if err != nil || len(img) == 0 {
			return toolResult{}, fmt.Errorf("K Browser returned no image")
		}
		return toolResult{Image: img, Mime: "image/png", Text: fmt.Sprintf("Screenshot %vx%v of %v", r["width"], r["height"], r["url"])}, nil
	case "page.accessibility":
		return toolResult{Text: fmt.Sprintf("%v\n%v\n\n%v", r["title"], r["url"], r["outline"])}, nil
	case "page.text":
		return toolResult{Text: fmt.Sprintf("%v\n%v\n\n%v", r["title"], r["url"], r["text"])}, nil
	}
	return toolResult{Data: r}, nil
}
