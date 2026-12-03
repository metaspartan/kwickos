use serde_json::{json, Value};

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const NEEDS_HELLO: i64 = -32001;
pub const DENIED: i64 = -32002;
pub const STOPPED: i64 = -32003;
pub const NO_TAB: i64 = -32004;
pub const PAGE_ERROR: i64 = -32005;
pub const SCRIPTS_OFF: i64 = -32006;
pub const BLOCKED_URL: i64 = -32007;
pub const TIMEOUT: i64 = -32008;

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> RpcError {
        RpcError { code, message: message.into() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Locator {
    Ref(String),
    Selector(String),
    Text(String),
    Point(f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Hello { agent: String, scripts: bool },
    Bye,
    Status,
    TabsList,
    TabOpen { url: Option<String>, background: bool },
    TabClose { tab: u64 },
    TabActivate { tab: u64 },
    Navigate { tab: Option<u64>, url: String, wait: bool },
    Back { tab: Option<u64> },
    Forward { tab: Option<u64> },
    Reload { tab: Option<u64> },
    Click { tab: Option<u64>, at: Locator },
    Type { tab: Option<u64>, at: Option<Locator>, text: String, submit: bool, clear: bool },
    Press { tab: Option<u64>, key: String },
    Scroll { tab: Option<u64>, dx: f64, dy: f64, to: Option<String>, at: Option<Locator> },
    Screenshot { tab: Option<u64>, full: bool, max_width: u32 },
    Text { tab: Option<u64>, max_chars: usize },
    Accessibility { tab: Option<u64>, max_nodes: usize },
    Eval { tab: Option<u64>, script: String },
    Wait { tab: Option<u64>, selector: Option<String>, text: Option<String>, timeout_ms: u64 },
    Downloads,
    Download { url: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: Value,
    pub cmd: Cmd,
}

fn p_str(p: &Value, k: &str) -> Option<String> {
    p.get(k).and_then(|v| v.as_str()).map(str::to_string)
}

fn p_req_str(p: &Value, k: &str) -> Result<String, RpcError> {
    match p_str(p, k) {
        Some(s) if !s.is_empty() => Ok(s),
        _ => Err(RpcError::new(INVALID_PARAMS, format!("'{k}' is required"))),
    }
}

fn p_tab(p: &Value) -> Result<Option<u64>, RpcError> {
    match p.get("tab") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or_else(|| RpcError::new(INVALID_PARAMS, "'tab' must be a tab id from tabs.list")),
    }
}

fn p_bool(p: &Value, k: &str, d: bool) -> bool {
    p.get(k).and_then(|v| v.as_bool()).unwrap_or(d)
}

fn p_num(p: &Value, k: &str) -> Option<f64> {
    p.get(k).and_then(|v| v.as_f64()).filter(|f| f.is_finite())
}

fn p_locator(p: &Value) -> Result<Option<Locator>, RpcError> {
    if let Some(r) = p_str(p, "ref").filter(|s| !s.is_empty()) {
        return Ok(Some(Locator::Ref(r)));
    }
    if let Some(s) = p_str(p, "selector").filter(|s| !s.is_empty()) {
        return Ok(Some(Locator::Selector(s)));
    }
    if let Some(t) = p_str(p, "text").filter(|s| !s.is_empty()) {
        return Ok(Some(Locator::Text(t)));
    }
    match (p_num(p, "x"), p_num(p, "y")) {
        (Some(x), Some(y)) if x >= 0.0 && y >= 0.0 => Ok(Some(Locator::Point(x, y))),
        (Some(_), Some(_)) => Err(RpcError::new(INVALID_PARAMS, "x and y must not be negative")),
        _ => Ok(None),
    }
}

pub fn parse_line(line: &str) -> Result<Request, (Value, RpcError)> {
    let v: Value = serde_json::from_str(line).map_err(|e| (Value::Null, RpcError::new(PARSE_ERROR, format!("parse error: {e}"))))?;
    let id = v.get("id").cloned().unwrap_or(Value::Null);
    if !v.is_object() || v.get("jsonrpc").and_then(|j| j.as_str()) != Some("2.0") {
        return Err((id, RpcError::new(INVALID_REQUEST, "expected a JSON-RPC 2.0 request object")));
    }
    let method = v.get("method").and_then(|m| m.as_str()).ok_or_else(|| (id.clone(), RpcError::new(INVALID_REQUEST, "missing method")))?;
    let empty = json!({});
    let p = v.get("params").unwrap_or(&empty);
    if !p.is_object() {
        return Err((id, RpcError::new(INVALID_PARAMS, "params must be an object")));
    }
    let cmd = parse_cmd(method, p).map_err(|e| (id.clone(), e))?;
    Ok(Request { id, cmd })
}

pub fn parse_cmd(method: &str, p: &Value) -> Result<Cmd, RpcError> {
    Ok(match method {
        "session.hello" => {
            let agent = p_req_str(p, "agent")?;
            let agent: String = agent.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ')).take(48).collect();
            if agent.trim().is_empty() {
                return Err(RpcError::new(INVALID_PARAMS, "'agent' must name the agent"));
            }
            Cmd::Hello { agent: agent.trim().to_string(), scripts: p_bool(p, "scripts", false) }
        }
        "session.bye" => Cmd::Bye,
        "browser.status" => Cmd::Status,
        "tabs.list" => Cmd::TabsList,
        "tabs.open" => Cmd::TabOpen { url: p_str(p, "url").filter(|s| !s.is_empty()), background: p_bool(p, "background", false) },
        "tabs.close" => Cmd::TabClose { tab: p_tab(p)?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "'tab' is required"))? },
        "tabs.activate" => Cmd::TabActivate { tab: p_tab(p)?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "'tab' is required"))? },
        "page.navigate" => Cmd::Navigate { tab: p_tab(p)?, url: p_req_str(p, "url")?, wait: p_bool(p, "wait", true) },
        "page.back" => Cmd::Back { tab: p_tab(p)? },
        "page.forward" => Cmd::Forward { tab: p_tab(p)? },
        "page.reload" => Cmd::Reload { tab: p_tab(p)? },
        "page.click" => Cmd::Click { tab: p_tab(p)?, at: p_locator(p)?.ok_or_else(|| RpcError::new(INVALID_PARAMS, "give ref, selector, text or x and y"))? },
        "page.type" => Cmd::Type {
            tab: p_tab(p)?,
            at: p_locator(p).map(|l| l.filter(|l| !matches!(l, Locator::Text(_))))?,
            text: p_str(p, "text").ok_or_else(|| RpcError::new(INVALID_PARAMS, "'text' is required"))?,
            submit: p_bool(p, "submit", false),
            clear: p_bool(p, "clear", true),
        },
        "page.press" => {
            let key = p_req_str(p, "key")?;
            if key.len() > 32 {
                return Err(RpcError::new(INVALID_PARAMS, "'key' is a key name such as Enter, Tab, Escape or ArrowDown"));
            }
            Cmd::Press { tab: p_tab(p)?, key }
        }
        "page.scroll" => {
            let to = p_str(p, "to");
            if let Some(t) = &to {
                if t != "top" && t != "bottom" {
                    return Err(RpcError::new(INVALID_PARAMS, "'to' is top or bottom"));
                }
            }
            let at = match (p_str(p, "ref"), p_str(p, "selector")) {
                (Some(r), _) if !r.is_empty() => Some(Locator::Ref(r)),
                (_, Some(s)) if !s.is_empty() => Some(Locator::Selector(s)),
                _ => None,
            };
            Cmd::Scroll { tab: p_tab(p)?, dx: p_num(p, "dx").unwrap_or(0.0), dy: p_num(p, "dy").unwrap_or(if to.is_none() && at.is_none() { 600.0 } else { 0.0 }), to, at }
        }
        "page.screenshot" => Cmd::Screenshot {
            tab: p_tab(p)?,
            full: p_bool(p, "full_page", false),
            max_width: p.get("max_width").and_then(|v| v.as_u64()).map(|w| w.clamp(200, 4096) as u32).unwrap_or(1280),
        },
        "page.text" => Cmd::Text { tab: p_tab(p)?, max_chars: p.get("max_chars").and_then(|v| v.as_u64()).map(|n| n.clamp(200, 400_000) as usize).unwrap_or(40_000) },
        "page.accessibility" => Cmd::Accessibility { tab: p_tab(p)?, max_nodes: p.get("max_nodes").and_then(|v| v.as_u64()).map(|n| n.clamp(20, 20_000) as usize).unwrap_or(1500) },
        "page.eval" => Cmd::Eval { tab: p_tab(p)?, script: p_req_str(p, "script")? },
        "page.wait" => Cmd::Wait {
            tab: p_tab(p)?,
            selector: p_str(p, "selector").filter(|s| !s.is_empty()),
            text: p_str(p, "text").filter(|s| !s.is_empty()),
            timeout_ms: p.get("timeout_ms").and_then(|v| v.as_u64()).map(|n| n.clamp(100, 120_000)).unwrap_or(15_000),
        },
        "downloads.list" => Cmd::Downloads,
        "downloads.start" => Cmd::Download { url: p_req_str(p, "url")? },
        _ => return Err(RpcError::new(METHOD_NOT_FOUND, format!("unknown method {method}"))),
    })
}

pub fn url_allowed(url: &str) -> Result<String, RpcError> {
    let t = url.trim();
    match crate::urlx::classify(t) {
        Some(crate::urlx::Target::Url(u)) => {
            let l = u.to_ascii_lowercase();
            if l.starts_with("http://") || l.starts_with("https://") || l == "about:blank" || l == "kwick:newtab" {
                Ok(u)
            } else {
                Err(RpcError::new(BLOCKED_URL, format!("agents may open http, https, about:blank and kwick:newtab addresses only, not {t}")))
            }
        }
        Some(crate::urlx::Target::Search(_)) => Err(RpcError::new(BLOCKED_URL, format!("{t} is not an address; give a full http or https URL"))),
        None => Err(RpcError::new(INVALID_PARAMS, "url is empty")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    Pending,
    Allowed,
    Denied,
    Stopped,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub agent: String,
    pub grant: Grant,
    pub scripts: bool,
}

impl Session {
    pub fn new() -> Session {
        Session { agent: String::new(), grant: Grant::Pending, scripts: false }
    }

    pub fn check(&self, cmd: &Cmd) -> Result<(), RpcError> {
        match cmd {
            Cmd::Hello { .. } | Cmd::Bye => return Ok(()),
            _ => {}
        }
        match self.grant {
            Grant::Pending => Err(RpcError::new(NEEDS_HELLO, "call session.hello with your agent name first")),
            Grant::Denied => Err(RpcError::new(DENIED, "the user did not allow this agent to control K Browser; do not retry, tell the user")),
            Grant::Stopped => Err(RpcError::new(STOPPED, "the user stopped agent control of K Browser; do not retry, tell the user")),
            Grant::Allowed => match cmd {
                Cmd::Eval { .. } if !self.scripts => Err(RpcError::new(SCRIPTS_OFF, "running scripts was not allowed for this session; call session.hello with scripts: true and ask the user")),
                _ => Ok(()),
            },
        }
    }
}

impl Default for Session {
    fn default() -> Self {
        Session::new()
    }
}

pub fn ok(id: &Value, result: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()
}

pub fn err(id: &Value, e: &RpcError) -> String {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": e.code, "message": e.message}}).to_string()
}

pub fn method_list() -> Vec<&'static str> {
    vec![
        "session.hello", "session.bye", "browser.status", "tabs.list", "tabs.open", "tabs.close", "tabs.activate", "page.navigate", "page.back", "page.forward", "page.reload", "page.click", "page.type",
        "page.press", "page.scroll", "page.screenshot", "page.text", "page.accessibility", "page.eval", "page.wait", "downloads.list", "downloads.start",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(line: &str) -> Cmd {
        parse_line(line).unwrap().cmd
    }

    fn code(line: &str) -> i64 {
        parse_line(line).unwrap_err().1.code
    }

    #[test]
    fn parses_core_methods() {
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"agent":"claude-code","scripts":true}}"#), Cmd::Hello { agent: "claude-code".into(), scripts: true });
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":2,"method":"tabs.list"}"#), Cmd::TabsList);
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":3,"method":"page.navigate","params":{"url":"kde.org","tab":4}}"#), Cmd::Navigate { tab: Some(4), url: "kde.org".into(), wait: true });
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":4,"method":"page.click","params":{"ref":"e7"}}"#), Cmd::Click { tab: None, at: Locator::Ref("e7".into()) });
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":5,"method":"page.click","params":{"x":10,"y":20.5}}"#), Cmd::Click { tab: None, at: Locator::Point(10.0, 20.5) });
        assert_eq!(
            cmd(r##"{"jsonrpc":"2.0","id":6,"method":"page.type","params":{"selector":"#q","text":"hi","submit":true}}"##),
            Cmd::Type { tab: None, at: Some(Locator::Selector("#q".into())), text: "hi".into(), submit: true, clear: true }
        );
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":7,"method":"page.scroll","params":{}}"#), Cmd::Scroll { tab: None, dx: 0.0, dy: 600.0, to: None, at: None });
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":8,"method":"page.scroll","params":{"to":"bottom"}}"#), Cmd::Scroll { tab: None, dx: 0.0, dy: 0.0, to: Some("bottom".into()), at: None });
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":9,"method":"page.screenshot","params":{"max_width":99999}}"#), Cmd::Screenshot { tab: None, full: false, max_width: 4096 });
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":"a","method":"page.wait","params":{"selector":"main","timeout_ms":1}}"#), Cmd::Wait { tab: None, selector: Some("main".into()), text: None, timeout_ms: 100 });
    }

    #[test]
    fn rejects_bad_requests() {
        assert_eq!(code("{"), PARSE_ERROR);
        assert_eq!(code(r#"{"id":1,"method":"tabs.list"}"#), INVALID_REQUEST);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1}"#), INVALID_REQUEST);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"tabs.nuke"}"#), METHOD_NOT_FOUND);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"page.navigate","params":{}}"#), INVALID_PARAMS);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"page.click","params":{}}"#), INVALID_PARAMS);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"page.click","params":{"x":-1,"y":3}}"#), INVALID_PARAMS);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"tabs.close","params":{"tab":"x"}}"#), INVALID_PARAMS);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"agent":"$$$"}}"#), INVALID_PARAMS);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"page.scroll","params":{"to":"left"}}"#), INVALID_PARAMS);
        assert_eq!(code(r#"{"jsonrpc":"2.0","id":1,"method":"tabs.list","params":[1]}"#), INVALID_PARAMS);
        let (id, _) = parse_line(r#"{"jsonrpc":"2.0","id":42,"method":"x"}"#).unwrap_err();
        assert_eq!(id, json!(42));
    }

    #[test]
    fn sanitizes_agent_names() {
        assert_eq!(cmd(r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"agent":"Claude <b>Code</b>\n"}}"#), Cmd::Hello { agent: "Claude bCodeb".into(), scripts: false });
    }

    #[test]
    fn session_gates_commands() {
        let mut s = Session::new();
        assert_eq!(s.check(&Cmd::TabsList).unwrap_err().code, NEEDS_HELLO);
        assert!(s.check(&Cmd::Hello { agent: "a".into(), scripts: false }).is_ok());
        s.grant = Grant::Allowed;
        assert!(s.check(&Cmd::TabsList).is_ok());
        assert_eq!(s.check(&Cmd::Eval { tab: None, script: "1".into() }).unwrap_err().code, SCRIPTS_OFF);
        s.scripts = true;
        assert!(s.check(&Cmd::Eval { tab: None, script: "1".into() }).is_ok());
        s.grant = Grant::Stopped;
        assert_eq!(s.check(&Cmd::TabsList).unwrap_err().code, STOPPED);
        s.grant = Grant::Denied;
        assert_eq!(s.check(&Cmd::Status).unwrap_err().code, DENIED);
    }

    #[test]
    fn limits_agent_urls() {
        assert_eq!(url_allowed("kde.org").unwrap(), "https://kde.org");
        assert_eq!(url_allowed("http://localhost:3000/x").unwrap(), "http://localhost:3000/x");
        assert!(url_allowed("about:blank").is_ok());
        assert_eq!(url_allowed("file:///etc/shadow").unwrap_err().code, BLOCKED_URL);
        assert_eq!(url_allowed("javascript:alert(1)").unwrap_err().code, BLOCKED_URL);
        assert_eq!(url_allowed("kwick:settings").unwrap_err().code, BLOCKED_URL);
        assert_eq!(url_allowed("data:text/html,hi").unwrap_err().code, BLOCKED_URL);
        assert_eq!(url_allowed("how do I").unwrap_err().code, BLOCKED_URL);
    }

    #[test]
    fn encodes_responses() {
        let v: Value = serde_json::from_str(&ok(&json!(1), json!({"tabs": []}))).unwrap();
        assert_eq!(v["result"]["tabs"], json!([]));
        let v: Value = serde_json::from_str(&err(&json!("x"), &RpcError::new(NO_TAB, "no tab 9"))).unwrap();
        assert_eq!(v["error"]["code"], json!(NO_TAB));
        assert_eq!(v["id"], json!("x"));
        assert_eq!(method_list().len(), 22);
    }
}
