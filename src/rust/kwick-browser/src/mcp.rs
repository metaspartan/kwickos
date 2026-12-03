use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const INSTRUCTIONS: &str = "K Browser is the KwickOS web browser. Start with browser_snapshot: it lists the page's headings, links, buttons and fields with refs such as e12; then use browser_click / browser_type with ref. browser_text returns the readable text and browser_screenshot an image of the visible page. The user sees a banner while you control the browser and can stop you at any time; the first call asks the user for permission. If a call says denied or stopped, do not retry: tell the user. browser_eval runs JavaScript only after the user allows scripts for this session.";

fn loc_props(p: &mut Map<String, Value>) {
    p.insert("ref".into(), json!({"type": "string", "description": "Element ref from browser_snapshot, such as e12 (preferred)"}));
    p.insert("selector".into(), json!({"type": "string", "description": "CSS selector"}));
}

fn tab_prop(p: &mut Map<String, Value>) {
    p.insert("tab".into(), json!({"type": "integer", "description": "Tab id from browser_tabs; default is the active tab"}));
}

fn schema(p: Map<String, Value>, required: &[&str]) -> Value {
    let mut s = json!({"type": "object", "properties": Value::Object(p), "additionalProperties": false});
    if !required.is_empty() {
        s["required"] = json!(required);
    }
    s
}

struct ToolDef {
    name: &'static str,
    title: &'static str,
    desc: &'static str,
    method: &'static str,
    read_only: bool,
}

const TOOLS: &[ToolDef] = &[
    ToolDef { name: "browser_tabs", title: "List tabs", desc: "Open tabs with id, title, URL, which one is active and whether it is loading.", method: "tabs.list", read_only: true },
    ToolDef { name: "browser_open", title: "Open a tab", desc: "Open a new tab, optionally at a URL (http, https or about:blank). Returns the tab id.", method: "tabs.open", read_only: false },
    ToolDef { name: "browser_navigate", title: "Go to a URL", desc: "Load an http or https URL in a tab and wait until it has loaded.", method: "page.navigate", read_only: false },
    ToolDef { name: "browser_back", title: "Back", desc: "Go back in the tab's history.", method: "page.back", read_only: false },
    ToolDef { name: "browser_forward", title: "Forward", desc: "Go forward in the tab's history.", method: "page.forward", read_only: false },
    ToolDef { name: "browser_reload", title: "Reload", desc: "Reload the page.", method: "page.reload", read_only: false },
    ToolDef { name: "browser_close_tab", title: "Close a tab", desc: "Close a tab by id.", method: "tabs.close", read_only: false },
    ToolDef { name: "browser_switch_tab", title: "Switch tab", desc: "Make a tab the active one.", method: "tabs.activate", read_only: false },
    ToolDef { name: "browser_snapshot", title: "Page structure", desc: "The page as an accessibility outline: headings, landmarks, links, buttons and form fields with refs for browser_click and browser_type.", method: "page.accessibility", read_only: true },
    ToolDef { name: "browser_text", title: "Page text", desc: "Title, URL and the visible text of the page.", method: "page.text", read_only: true },
    ToolDef { name: "browser_screenshot", title: "Screenshot", desc: "PNG of the visible part of the page (or the full page).", method: "page.screenshot", read_only: true },
    ToolDef { name: "browser_click", title: "Click", desc: "Click an element by ref (from browser_snapshot), CSS selector, visible text, or at x,y in screenshot pixels.", method: "page.click", read_only: false },
    ToolDef { name: "browser_type", title: "Type", desc: "Type text into a field (by ref or selector, or the focused one). clear replaces the current value (default true); submit presses Enter afterwards.", method: "page.type", read_only: false },
    ToolDef { name: "browser_press", title: "Press a key", desc: "Press a key such as Enter, Tab, Escape, ArrowDown or PageDown in the focused element.", method: "page.press", read_only: false },
    ToolDef { name: "browser_scroll", title: "Scroll", desc: "Scroll by dy/dx pixels, to top or bottom, or until an element (ref or selector) is visible.", method: "page.scroll", read_only: false },
    ToolDef { name: "browser_wait", title: "Wait", desc: "Wait until a CSS selector or text appears on the page, or the page finished loading.", method: "page.wait", read_only: true },
    ToolDef { name: "browser_eval", title: "Run JavaScript", desc: "Run a JavaScript function body in the page and return its JSON result (use return). Needs the user's extra permission for scripts.", method: "page.eval", read_only: false },
    ToolDef { name: "browser_downloads", title: "Downloads", desc: "Downloads of this session with state, progress and file path.", method: "downloads.list", read_only: true },
    ToolDef { name: "browser_download", title: "Download a file", desc: "Download an http or https URL into the Downloads folder.", method: "downloads.start", read_only: false },
];

fn props_for(name: &str) -> (Map<String, Value>, Vec<&'static str>) {
    let mut p = Map::new();
    let mut req = Vec::new();
    match name {
        "browser_tabs" | "browser_downloads" => {}
        "browser_open" => {
            p.insert("url".into(), json!({"type": "string", "description": "http or https URL; empty opens the new tab page"}));
            p.insert("background".into(), json!({"type": "boolean", "description": "Open without switching to it"}));
        }
        "browser_navigate" => {
            p.insert("url".into(), json!({"type": "string", "description": "http or https URL"}));
            tab_prop(&mut p);
            req.push("url");
        }
        "browser_back" | "browser_forward" | "browser_reload" | "browser_text" => {
            tab_prop(&mut p);
            if name == "browser_text" {
                p.insert("max_chars".into(), json!({"type": "integer", "minimum": 200, "maximum": 400000}));
            }
        }
        "browser_close_tab" | "browser_switch_tab" => {
            tab_prop(&mut p);
            req.push("tab");
        }
        "browser_snapshot" => {
            tab_prop(&mut p);
            p.insert("max_nodes".into(), json!({"type": "integer", "minimum": 20, "maximum": 20000}));
        }
        "browser_screenshot" => {
            tab_prop(&mut p);
            p.insert("full_page".into(), json!({"type": "boolean"}));
            p.insert("max_width".into(), json!({"type": "integer", "minimum": 200, "maximum": 4096, "description": "Scale down to this width (default 1280)"}));
        }
        "browser_click" => {
            tab_prop(&mut p);
            loc_props(&mut p);
            p.insert("text".into(), json!({"type": "string", "description": "Visible text of a link or button"}));
            p.insert("x".into(), json!({"type": "number"}));
            p.insert("y".into(), json!({"type": "number"}));
        }
        "browser_type" => {
            tab_prop(&mut p);
            loc_props(&mut p);
            p.insert("text".into(), json!({"type": "string"}));
            p.insert("submit".into(), json!({"type": "boolean"}));
            p.insert("clear".into(), json!({"type": "boolean"}));
            req.push("text");
        }
        "browser_press" => {
            tab_prop(&mut p);
            p.insert("key".into(), json!({"type": "string"}));
            req.push("key");
        }
        "browser_scroll" => {
            tab_prop(&mut p);
            loc_props(&mut p);
            p.insert("dy".into(), json!({"type": "number", "description": "Pixels down (negative scrolls up); default 600"}));
            p.insert("dx".into(), json!({"type": "number"}));
            p.insert("to".into(), json!({"type": "string", "enum": ["top", "bottom"]}));
        }
        "browser_wait" => {
            tab_prop(&mut p);
            p.insert("selector".into(), json!({"type": "string"}));
            p.insert("text".into(), json!({"type": "string"}));
            p.insert("timeout_ms".into(), json!({"type": "integer", "minimum": 100, "maximum": 120000}));
        }
        "browser_eval" => {
            tab_prop(&mut p);
            p.insert("script".into(), json!({"type": "string", "description": "Function body; may use await; return a JSON-serializable value"}));
            req.push("script");
        }
        "browser_download" => {
            p.insert("url".into(), json!({"type": "string"}));
            req.push("url");
        }
        _ => {}
    }
    (p, req)
}

pub fn tools() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|t| {
            let (p, req) = props_for(t.name);
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.desc,
                "inputSchema": schema(p, &req),
                "annotations": {"title": t.title, "readOnlyHint": t.read_only, "destructiveHint": false, "openWorldHint": true}
            })
        })
        .collect()
}

pub fn to_rpc(name: &str, args: &Value) -> Result<(&'static str, Value), String> {
    let t = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| format!("unknown tool {name}"))?;
    let args = if args.is_null() { json!({}) } else { args.clone() };
    if !args.is_object() {
        return Err("arguments must be an object".into());
    }
    crate::protocol::parse_cmd(t.method, &args).map_err(|e| e.message)?;
    Ok((t.method, args))
}

pub fn to_content(method: &str, result: &Value) -> Value {
    if method == "page.screenshot" {
        if let Some(data) = result.get("png").and_then(|d| d.as_str()) {
            let w = result.get("width").cloned().unwrap_or(Value::Null);
            let h = result.get("height").cloned().unwrap_or(Value::Null);
            return json!({"content": [
                {"type": "image", "data": data, "mimeType": "image/png"},
                {"type": "text", "text": format!("Screenshot {}x{} of {}", w, h, result.get("url").and_then(|u| u.as_str()).unwrap_or(""))}
            ], "isError": false});
        }
    }
    if method == "page.accessibility" {
        if let Some(t) = result.get("outline").and_then(|t| t.as_str()) {
            let head = format!("{}\n{}\n\n", result.get("title").and_then(|t| t.as_str()).unwrap_or(""), result.get("url").and_then(|t| t.as_str()).unwrap_or(""));
            return json!({"content": [{"type": "text", "text": head + t}], "isError": false});
        }
    }
    if method == "page.text" {
        if let Some(t) = result.get("text").and_then(|t| t.as_str()) {
            let head = format!("{}\n{}\n\n", result.get("title").and_then(|t| t.as_str()).unwrap_or(""), result.get("url").and_then(|t| t.as_str()).unwrap_or(""));
            return json!({"content": [{"type": "text", "text": head + t}], "isError": false});
        }
    }
    let text = serde_json::to_string_pretty(result).unwrap_or_default();
    let mut out = json!({"content": [{"type": "text", "text": text}], "isError": false});
    if result.is_object() {
        out["structuredContent"] = result.clone();
    }
    out
}

fn tool_error(msg: &str) -> Value {
    json!({"content": [{"type": "text", "text": msg}], "isError": true})
}

pub struct Client {
    stream: Option<BufReader<UnixStream>>,
    next: u64,
    agent: String,
    hello: Option<bool>,
}

impl Client {
    pub fn new(agent: String) -> Client {
        Client { stream: None, next: 1, agent, hello: None }
    }

    fn connect(&mut self) -> Result<(), String> {
        if self.stream.is_some() {
            return Ok(());
        }
        let path = crate::paths::socket_path();
        let s = match UnixStream::connect(&path) {
            Ok(s) => s,
            Err(_) => {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                std::process::Command::new(exe)
                    .arg("--agent-start")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .map_err(|e| format!("could not start K Browser: {e}"))?;
                let start = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(150));
                    if let Ok(s) = UnixStream::connect(&path) {
                        break s;
                    }
                    if start.elapsed() > Duration::from_secs(25) {
                        return Err("K Browser did not start; is a graphical session running?".into());
                    }
                }
            }
        };
        s.set_read_timeout(Some(Duration::from_secs(300))).ok();
        self.stream = Some(BufReader::new(s));
        self.hello = None;
        Ok(())
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, (i64, String)> {
        self.connect().map_err(|e| (-1, e))?;
        let id = self.next;
        self.next += 1;
        let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string() + "\n";
        let r = self.stream.as_mut().unwrap();
        if r.get_mut().write_all(line.as_bytes()).is_err() {
            self.stream = None;
            return Err((-1, "the connection to K Browser was lost; it may have been closed".into()));
        }
        let mut buf = String::new();
        match r.read_line(&mut buf) {
            Ok(n) if n > 0 => {}
            _ => {
                self.stream = None;
                return Err((-1, "the connection to K Browser was lost; it may have been closed".into()));
            }
        }
        let v: Value = serde_json::from_str(&buf).map_err(|e| (-1, e.to_string()))?;
        if let Some(e) = v.get("error") {
            return Err((e.get("code").and_then(|c| c.as_i64()).unwrap_or(-1), e.get("message").and_then(|m| m.as_str()).unwrap_or("error").to_string()));
        }
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    }

    fn ensure_hello(&mut self, scripts: bool) -> Result<(), String> {
        self.connect()?;
        if let Some(have) = self.hello {
            if have || !scripts {
                return Ok(());
            }
        }
        let r = self.call("session.hello", json!({"agent": self.agent, "scripts": scripts})).map_err(|e| e.1)?;
        let granted = r.get("scripts").and_then(|s| s.as_bool()).unwrap_or(false);
        self.hello = Some(granted);
        Ok(())
    }

    pub fn tool(&mut self, name: &str, args: &Value) -> Value {
        let (method, params) = match to_rpc(name, args) {
            Ok(x) => x,
            Err(e) => return tool_error(&e),
        };
        if let Err(e) = self.ensure_hello(method == "page.eval") {
            return tool_error(&e);
        }
        match self.call(method, params) {
            Ok(r) => to_content(method, &r),
            Err((_, m)) => tool_error(&m),
        }
    }
}

fn agent_name(client: &str) -> String {
    let env = std::env::var("KWICK_AGENT").unwrap_or_default();
    let n = if !env.trim().is_empty() { env } else { client.to_string() };
    let n: String = n.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ')).take(48).collect();
    if n.trim().is_empty() {
        "agent".into()
    } else {
        n.trim().to_string()
    }
}

pub fn handle(client: &mut Option<Client>, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let reply = |r: Value| id.clone().map(|id| json!({"jsonrpc": "2.0", "id": id, "result": r}));
    let fail = |code: i64, m: &str| id.clone().map(|id| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}));
    match method {
        "initialize" => {
            let name = msg.pointer("/params/clientInfo/name").and_then(|n| n.as_str()).unwrap_or("");
            *client = Some(Client::new(agent_name(name)));
            let requested = msg.pointer("/params/protocolVersion").and_then(|v| v.as_str()).unwrap_or("2025-06-18");
            let known = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
            let ver = if known.contains(&requested) { requested } else { "2025-06-18" };
            reply(json!({
                "protocolVersion": ver,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "kwick-browser", "title": "K Browser", "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS
            }))
        }
        "ping" => reply(json!({})),
        "tools/list" => reply(json!({"tools": tools()})),
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(|n| n.as_str()).unwrap_or("");
            let args = msg.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            if !TOOLS.iter().any(|t| t.name == name) {
                return fail(-32602, &format!("unknown tool: {name}"));
            }
            let c = client.get_or_insert_with(|| Client::new(agent_name("")));
            reply(c.tool(name, &args))
        }
        "resources/list" => reply(json!({"resources": []})),
        "prompts/list" => reply(json!({"prompts": []})),
        "" => None,
        m if m.starts_with("notifications/") => None,
        m => fail(-32601, &format!("method not found: {m}")),
    }
}

pub fn run() -> i32 {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    let mut client: Option<Client> = None;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                let _ = writeln!(out, "{}", json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}}));
                let _ = out.flush();
                continue;
            }
        };
        let replies: Vec<Value> = match &v {
            Value::Array(batch) => batch.iter().filter_map(|m| handle(&mut client, m)).collect(),
            m => handle(&mut client, m).into_iter().collect(),
        };
        for r in replies {
            let _ = writeln!(out, "{r}");
        }
        let _ = out.flush();
    }
    if let Some(c) = client.as_mut() {
        if c.stream.is_some() {
            let _ = c.call("session.bye", json!({}));
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_tools_with_schemas() {
        let t = tools();
        assert_eq!(t.len(), TOOLS.len());
        let nav = t.iter().find(|t| t["name"] == "browser_navigate").unwrap();
        assert_eq!(nav["inputSchema"]["required"], json!(["url"]));
        assert_eq!(nav["inputSchema"]["additionalProperties"], json!(false));
        let snap = t.iter().find(|t| t["name"] == "browser_snapshot").unwrap();
        assert_eq!(snap["annotations"]["readOnlyHint"], json!(true));
        for tool in &t {
            assert!(tool["description"].as_str().unwrap().len() > 10);
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
    }

    #[test]
    fn maps_tools_to_methods() {
        assert_eq!(to_rpc("browser_click", &json!({"ref": "e3"})).unwrap().0, "page.click");
        assert_eq!(to_rpc("browser_tabs", &Value::Null).unwrap(), ("tabs.list", json!({})));
        assert!(to_rpc("browser_click", &json!({})).unwrap_err().contains("ref"));
        assert!(to_rpc("browser_navigate", &json!({})).is_err());
        assert!(to_rpc("browser_fly", &json!({})).is_err());
        assert!(to_rpc("browser_tabs", &json!([1])).is_err());
    }

    #[test]
    fn converts_results() {
        let c = to_content("page.screenshot", &json!({"png": "AAAA", "width": 10, "height": 5, "url": "https://x"}));
        assert_eq!(c["content"][0]["type"], "image");
        assert_eq!(c["content"][0]["mimeType"], "image/png");
        let c = to_content("page.accessibility", &json!({"outline": "- link \"A\" [ref=e1]", "title": "T", "url": "U"}));
        assert_eq!(c["content"][0]["text"], "T\nU\n\n- link \"A\" [ref=e1]");
        let c = to_content("tabs.list", &json!({"tabs": [{"id": 1}]}));
        assert_eq!(c["structuredContent"]["tabs"][0]["id"], 1);
    }

    #[test]
    fn speaks_mcp() {
        let mut c = None;
        let init = handle(&mut c, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26", "clientInfo": {"name": "Test Agent!"}}})).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "kwick-browser");
        assert!(c.is_some());
        assert!(handle(&mut c, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        let l = handle(&mut c, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        assert!(l["result"]["tools"].as_array().unwrap().len() >= 19);
        let e = handle(&mut c, &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "nope"}})).unwrap();
        assert_eq!(e["error"]["code"], -32602);
        let e = handle(&mut c, &json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "browser_navigate", "arguments": {}}})).unwrap();
        assert_eq!(e["result"]["isError"], true);
        let e = handle(&mut c, &json!({"jsonrpc": "2.0", "id": 5, "method": "bogus"})).unwrap();
        assert_eq!(e["error"]["code"], -32601);
    }
}
