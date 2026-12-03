use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const ELAN_URL: &str = "https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh";
pub const TOOLCHAIN: &str = "leanprover/lean4:stable";
pub const DOWNLOAD_MB: u64 = 230;
pub const DISK_MB: u64 = 1500;

pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()))
}

pub fn elan_home() -> PathBuf {
    std::env::var("ELAN_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".elan"))
}

pub fn cache_dir() -> PathBuf {
    std::env::var("KWICK_MATH_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::var("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|_| home().join(".cache")).join("kwick-math"))
}

pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':').map(|d| Path::new(d).join(name)).find(|p| p.is_file())
}

pub fn lean_bin(elan: &Path) -> Option<PathBuf> {
    let p = elan.join("bin").join("lean");
    if p.is_file() {
        Some(p)
    } else {
        which("lean")
    }
}

pub fn dir_size(p: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                if let Ok(ft) = e.file_type() {
                    if ft.is_symlink() {
                        continue;
                    }
                    if ft.is_dir() {
                        stack.push(e.path());
                    } else if let Ok(m) = e.metadata() {
                        total += m.len();
                    }
                }
            }
        }
    }
    total
}

pub fn install_command(script: &Path) -> Vec<String> {
    vec!["sh".into(), script.to_string_lossy().into(), "-y".into(), "--default-toolchain".into(), TOOLCHAIN.into(), "--no-modify-path".into()]
}

pub fn download_command(dest: &Path) -> Vec<String> {
    vec!["curl".into(), "-fsSL".into(), "--proto".into(), "=https".into(), "--tlsv1.2".into(), "-o".into(), dest.to_string_lossy().into(), ELAN_URL.into()]
}

pub fn parse_progress(line: &str) -> Option<(Option<String>, Option<f64>, Option<String>)> {
    let s = line.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(close) = s.find("%)") {
        let open = s[..close].rfind('(')?;
        let v: f64 = s[open + 1..close].trim().parse().ok()?;
        return Some((None, Some((v / 100.0).min(1.0)), None));
    }
    let low = s.to_lowercase();
    if low.starts_with("error") {
        return Some((None, None, Some(s.to_string())));
    }
    let stage = if low.contains("syncing channel") || low.contains("checking for") {
        "Checking for the latest Lean"
    } else if low.contains("downloading installer") || low.contains("downloading elan") {
        "Downloading the installer"
    } else if low.contains("downloading component") || (low.contains("downloading") && low.contains("lean")) {
        return Some((Some("Downloading Lean".into()), Some(0.0), None));
    } else if low.contains("installing") {
        "Installing Lean"
    } else if low.contains("default toolchain set") || low.contains("installed") {
        "Finishing"
    } else {
        return None;
    };
    Some((Some(stage.into()), None, None))
}

pub fn safe_to_remove(path: &Path, home: &Path) -> bool {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let h = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let name = real.file_name().and_then(|n| n.to_str()).unwrap_or("");
    real != h && real.starts_with(&h) && (name == ".elan" || name == "elan")
}

fn version(lean: &Path) -> String {
    Command::new(lean)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.lines().next().unwrap_or("").trim().to_string())
        .unwrap_or_default()
}

pub fn status(sized: bool) -> Value {
    let elan = elan_home();
    let lean = lean_bin(&elan);
    let managed = elan.is_dir();
    let mut st = json!({
        "installed": lean.is_some(),
        "managed": managed,
        "lean": lean.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        "elanHome": elan.to_string_lossy(),
        "downloadMB": DOWNLOAD_MB,
        "diskMB": DISK_MB,
    });
    if let Some(l) = &lean {
        st["version"] = json!(version(l));
    }
    if managed && sized {
        st["size"] = json!(dir_size(&elan));
    }
    st
}

pub struct Installer {
    pub child: Arc<Mutex<Option<Child>>>,
    pub cancelled: Arc<AtomicBool>,
}

impl Installer {
    pub fn new() -> Installer {
        Installer { child: Arc::new(Mutex::new(None)), cancelled: Arc::new(AtomicBool::new(false)) }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }

    pub fn install(&self, id: &Value, emit: &Emit) -> Value {
        self.cancelled.store(false, Ordering::SeqCst);
        let work = cache_dir();
        let _ = std::fs::create_dir_all(&work);
        let script = work.join("elan-init.sh");
        emit(json!({"id": id, "stage": "Downloading the installer", "progress": 0.0}));
        let dl = download_command(&script);
        let ok = Command::new(&dl[0]).args(&dl[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).output();
        match ok {
            Ok(o) if o.status.success() => {}
            Ok(o) => return json!({"ok": false, "error": format!("couldn't download the Lean installer: {}", String::from_utf8_lossy(&o.stderr).trim())}),
            Err(e) => return json!({"ok": false, "error": format!("couldn't run curl: {}", e)}),
        }
        let head = std::fs::read(&script).unwrap_or_default();
        if !head.starts_with(b"#!") || !head.windows(4).any(|w| w == b"elan") {
            return json!({"ok": false, "error": "the Lean installer didn't look right"});
        }
        if self.cancelled.load(Ordering::SeqCst) {
            return json!({"ok": false, "error": "cancelled"});
        }
        let cmd = install_command(&script);
        let child = Command::new(&cmd[0])
            .args(&cmd[1..])
            .env("ELAN_HOME", elan_home())
            .env("TERM", "dumb")
            .current_dir(&work)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => return json!({"ok": false, "error": e.to_string()}),
        };
        let (tx, rx) = channel::<String>();
        for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>)].into_iter().flatten() {
            let tx = tx.clone();
            thread::spawn(move || {
                let mut r = stream;
                let mut buf = [0u8; 4096];
                let mut acc = Vec::new();
                while let Ok(k) = r.read(&mut buf) {
                    if k == 0 {
                        break;
                    }
                    for &b in &buf[..k] {
                        if b == b'\r' || b == b'\n' {
                            let _ = tx.send(String::from_utf8_lossy(&acc).to_string());
                            acc.clear();
                        } else {
                            acc.push(b);
                        }
                    }
                }
                if !acc.is_empty() {
                    let _ = tx.send(String::from_utf8_lossy(&acc).to_string());
                }
            });
        }
        drop(tx);
        *self.child.lock().unwrap() = Some(child);
        let done = Arc::new(AtomicBool::new(false));
        let seen_pct = Arc::new(AtomicBool::new(false));
        let stage = Arc::new(Mutex::new("Downloading Lean".to_string()));
        let frac = Arc::new(Mutex::new(0.0f64));
        {
            let (done, seen_pct, stage, frac, emit, id) = (done.clone(), seen_pct.clone(), stage.clone(), frac.clone(), emit.clone(), id.clone());
            thread::spawn(move || {
                let expected = (DISK_MB * 1024 * 1024) as f64;
                while !done.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(700));
                    if seen_pct.load(Ordering::SeqCst) || done.load(Ordering::SeqCst) {
                        continue;
                    }
                    let size = dir_size(&elan_home());
                    let f = (size as f64 / expected).min(0.95);
                    let mut cur = frac.lock().unwrap();
                    if f > *cur {
                        *cur = f;
                        emit(json!({"id": id, "stage": stage.lock().unwrap().clone(), "progress": (f * 1000.0).round() / 1000.0, "bytes": size}));
                    }
                }
            });
        }
        let mut last = String::new();
        for line in rx {
            if !line.trim().is_empty() {
                last = line.trim().to_string();
            }
            if let Some((st, f, _)) = parse_progress(&line) {
                if let Some(s) = st {
                    *stage.lock().unwrap() = s;
                }
                if let Some(f) = f {
                    if line.contains("%)") {
                        seen_pct.store(true, Ordering::SeqCst);
                    }
                    *frac.lock().unwrap() = f;
                }
                emit(json!({"id": id, "stage": stage.lock().unwrap().clone(), "progress": *frac.lock().unwrap()}));
            }
        }
        let code = self.child.lock().unwrap().take().and_then(|mut c| c.wait().ok()).map(|s| s.code().unwrap_or(-1)).unwrap_or(-1);
        done.store(true, Ordering::SeqCst);
        if self.cancelled.load(Ordering::SeqCst) {
            return json!({"ok": false, "error": "cancelled"});
        }
        if code != 0 {
            return json!({"ok": false, "error": if last.is_empty() { format!("the installer failed ({})", code) } else { last }});
        }
        emit(json!({"id": id, "stage": "Starting Lean", "progress": 1.0}));
        json!({"ok": true})
    }
}

pub fn remove(session: &mut Session) -> Value {
    session.stop();
    let elan = elan_home();
    if elan.is_dir() {
        if !safe_to_remove(&elan, &home()) {
            return json!({"ok": false, "error": format!("won't remove {}", elan.display())});
        }
        let _ = std::fs::remove_dir_all(&elan);
    }
    let _ = std::fs::remove_dir_all(cache_dir().join("lean"));
    json!({"ok": !elan.is_dir()})
}

struct Lsp {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Value>,
    seq: i64,
    queue: VecDeque<Value>,
}

impl Lsp {
    fn start(lean: &Path, cwd: &Path) -> std::io::Result<Lsp> {
        let mut child = Command::new(lean).arg("--server").current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            loop {
                let mut len = None;
                loop {
                    let mut line = String::new();
                    match r.read_line(&mut line) {
                        Ok(0) | Err(_) => {
                            let _ = tx.send(json!({"method": "$/exit"}));
                            return;
                        }
                        _ => {}
                    }
                    let l = line.trim();
                    if l.is_empty() {
                        break;
                    }
                    if let Some(v) = l.to_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse::<usize>().ok();
                    }
                }
                let Some(n) = len else { continue };
                let mut body = vec![0u8; n];
                if r.read_exact(&mut body).is_err() {
                    let _ = tx.send(json!({"method": "$/exit"}));
                    return;
                }
                if let Ok(v) = serde_json::from_slice::<Value>(&body) {
                    if tx.send(v).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Lsp { child, stdin, rx, seq: 0, queue: VecDeque::new() })
    }

    fn write(&mut self, v: &Value) -> std::io::Result<()> {
        let body = serde_json::to_vec(v)?;
        write!(self.stdin, "Content-Length: {}\r\n\r\n", body.len())?;
        self.stdin.write_all(&body)?;
        self.stdin.flush()
    }

    fn notify(&mut self, method: &str, params: Value) -> std::io::Result<()> {
        self.write(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        self.seq += 1;
        let id = self.seq;
        self.write(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).map_err(|e| e.to_string())?;
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(m) => {
                    if m.get("id").and_then(|x| x.as_i64()) == Some(id) && m.get("method").is_none() {
                        if let Some(e) = m.get("error") {
                            return Err(e.get("message").and_then(|x| x.as_str()).unwrap_or("error").to_string());
                        }
                        return Ok(m.get("result").cloned().unwrap_or(Value::Null));
                    }
                    self.handle(m);
                }
                Err(_) => return Err(format!("{} timed out", method)),
            }
        }
    }

    fn handle(&mut self, m: Value) {
        if m.get("method").is_some() && m.get("id").is_some() {
            let id = m["id"].clone();
            let _ = self.write(&json!({"jsonrpc": "2.0", "id": id, "result": null}));
            return;
        }
        self.queue.push_back(m);
    }

    fn next(&mut self, timeout: Duration) -> Option<Value> {
        if let Some(m) = self.queue.pop_front() {
            return Some(m);
        }
        match self.rx.recv_timeout(timeout) {
            Ok(m) => {
                if m.get("method").is_some() && m.get("id").is_some() {
                    self.handle(m);
                    return self.queue.pop_front().or(Some(json!({})));
                }
                Some(m)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(json!({"method": "$/exit"})),
        }
    }
}

pub fn lsp_messages(diags: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = diags
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .map(|d| {
            let r = d.get("range").or_else(|| d.get("fullRange")).cloned().unwrap_or(json!({}));
            let sl = r["start"]["line"].as_i64().unwrap_or(0);
            let sev = match d.get("severity").and_then(|x| x.as_i64()).unwrap_or(1) {
                1 => "error",
                2 => "warning",
                _ => "info",
            };
            json!({"line": sl, "col": r["start"]["character"].as_i64().unwrap_or(0), "endLine": r["end"]["line"].as_i64().unwrap_or(sl),
                   "endCol": r["end"]["character"].as_i64().unwrap_or(0), "severity": sev, "text": d.get("message").and_then(|x| x.as_str()).unwrap_or("")})
        })
        .collect();
    out.sort_by_key(|m| (m["line"].as_i64().unwrap_or(0), m["col"].as_i64().unwrap_or(0)));
    out
}

pub fn json_messages(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .map(|m| {
            let pos = m.get("pos").cloned().unwrap_or(json!({}));
            let end = m.get("endPos").cloned().unwrap_or(pos.clone());
            json!({"line": (pos["line"].as_i64().unwrap_or(1) - 1).max(0), "col": pos["column"].as_i64().unwrap_or(0),
                   "endLine": (end["line"].as_i64().unwrap_or(1) - 1).max(0), "endCol": end["column"].as_i64().unwrap_or(0),
                   "severity": m.get("severity").and_then(|x| x.as_str()).unwrap_or("error"), "text": m.get("data").and_then(|x| x.as_str()).unwrap_or("")})
        })
        .collect()
}

pub struct Session {
    lsp: Option<Lsp>,
    version: i64,
    dir: PathBuf,
}

impl Session {
    pub fn new() -> Session {
        Session { lsp: None, version: 0, dir: cache_dir().join("lean") }
    }

    fn uri(&self) -> String {
        format!("file://{}", self.dir.join("Scratch.lean").display())
    }

    pub fn stop(&mut self) {
        if let Some(mut l) = self.lsp.take() {
            let _ = l.child.kill();
            let _ = l.child.wait();
        }
        self.version = 0;
    }

    fn ensure(&mut self) -> Result<(), String> {
        if let Some(l) = self.lsp.as_mut() {
            if l.child.try_wait().ok().flatten().is_none() {
                return Ok(());
            }
        }
        self.stop();
        let lean = lean_bin(&elan_home()).ok_or("Lean isn't installed")?;
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let mut l = Lsp::start(&lean, &self.dir).map_err(|e| e.to_string())?;
        l.request("initialize", json!({"processId": std::process::id(), "rootUri": format!("file://{}", self.dir.display()), "capabilities": {}}), Duration::from_secs(60))?;
        l.notify("initialized", json!({})).map_err(|e| e.to_string())?;
        self.lsp = Some(l);
        self.version = 0;
        Ok(())
    }

    pub fn check(&mut self, text: &str, line: i64, col: i64) -> Value {
        let t0 = Instant::now();
        let _ = std::fs::create_dir_all(&self.dir);
        let path = self.dir.join("Scratch.lean");
        let _ = std::fs::write(&path, text);
        if self.ensure().is_err() {
            self.stop();
            return self.check_cli(&path, t0);
        }
        let uri = self.uri();
        self.version += 1;
        let v = self.version;
        let l = self.lsp.as_mut().unwrap();
        while l.rx.try_recv().is_ok() {}
        l.queue.clear();
        let sent = if v == 1 {
            l.notify("textDocument/didOpen", json!({"textDocument": {"uri": uri, "languageId": "lean4", "version": v, "text": text}}))
        } else {
            l.notify("textDocument/didChange", json!({"textDocument": {"uri": uri, "version": v}, "contentChanges": [{"text": text}]}))
        };
        if sent.is_err() {
            self.stop();
            return json!({"ok": false, "messages": [{"line": 0, "col": 0, "endLine": 0, "endCol": 0, "severity": "error", "text": "Lean stopped unexpectedly"}], "goals": []});
        }
        let mut diags = json!([]);
        let mut done = false;
        let end = Instant::now() + Duration::from_secs(120);
        while Instant::now() < end {
            let Some(m) = l.next(end.saturating_duration_since(Instant::now())) else { break };
            let method = m.get("method").and_then(|x| x.as_str()).unwrap_or("");
            let p = m.get("params").cloned().unwrap_or(json!({}));
            if method == "$/exit" {
                self.stop();
                return json!({"ok": false, "messages": [{"line": 0, "col": 0, "endLine": 0, "endCol": 0, "severity": "error", "text": "Lean stopped unexpectedly"}], "goals": []});
            }
            if method == "textDocument/publishDiagnostics" && p["uri"] == uri.as_str() && (p.get("version").map(|x| x.as_i64() == Some(v)).unwrap_or(true)) {
                diags = p["diagnostics"].clone();
            } else if method == "$/lean/fileProgress" && p["textDocument"]["uri"] == uri.as_str() && p["textDocument"]["version"].as_i64().unwrap_or(v) == v && p["processing"].as_array().map(|a| a.is_empty()).unwrap_or(false) {
                done = true;
                break;
            }
        }
        let settle = Instant::now() + Duration::from_millis(150);
        while Instant::now() < settle {
            if let Some(m) = l.next(Duration::from_millis(50)) {
                let p = m.get("params").cloned().unwrap_or(json!({}));
                if m.get("method").and_then(|x| x.as_str()) == Some("textDocument/publishDiagnostics") && p["uri"] == uri.as_str() {
                    diags = p["diagnostics"].clone();
                }
            }
        }
        let pos = json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": col}});
        let mut goals = json!([]);
        let mut term = String::new();
        if let Ok(g) = l.request("$/lean/plainGoal", pos.clone(), Duration::from_secs(15)) {
            if let Some(gs) = g.get("goals") {
                goals = gs.clone();
            }
        }
        if goals.as_array().map(|a| a.is_empty()).unwrap_or(true) {
            if let Ok(tg) = l.request("$/lean/plainTermGoal", pos, Duration::from_secs(15)) {
                term = tg.get("goal").and_then(|x| x.as_str()).unwrap_or("").to_string();
            }
        }
        let msgs = lsp_messages(&diags);
        let errors = msgs.iter().any(|m| m["severity"] == "error");
        json!({"ok": done && !errors, "done": done, "messages": msgs, "goals": goals, "term": term, "ms": t0.elapsed().as_millis() as u64})
    }

    fn check_cli(&self, path: &Path, t0: Instant) -> Value {
        let Some(lean) = lean_bin(&elan_home()) else { return json!({"ok": false, "messages": [], "goals": [], "missing": true}) };
        match Command::new(lean).arg("--json").arg(path).current_dir(&self.dir).output() {
            Ok(o) => {
                let msgs = json_messages(&String::from_utf8_lossy(&o.stdout));
                let errors = msgs.iter().any(|m| m["severity"] == "error");
                json!({"ok": o.status.success() && !errors, "done": true, "messages": msgs, "goals": [], "term": "", "ms": t0.elapsed().as_millis() as u64})
            }
            Err(e) => json!({"ok": false, "messages": [{"line": 0, "col": 0, "endLine": 0, "endCol": 0, "severity": "error", "text": e.to_string()}], "goals": []}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let c = install_command(Path::new("/tmp/elan-init.sh"));
        assert_eq!(c, vec!["sh", "/tmp/elan-init.sh", "-y", "--default-toolchain", "leanprover/lean4:stable", "--no-modify-path"]);
        let d = download_command(Path::new("/tmp/x.sh"));
        assert_eq!(d[0], "curl");
        assert!(d.contains(&"=https".to_string()));
        assert_eq!(d.last().unwrap(), ELAN_URL);
    }

    #[test]
    fn progress() {
        assert_eq!(parse_progress("  36.2 MiB / 198.4 MiB ( 18 %)  12.5 MiB/s"), Some((None, Some(0.18), None)));
        assert_eq!(parse_progress("info: downloading component 'lean'").unwrap().0.unwrap(), "Downloading Lean");
        assert_eq!(parse_progress("info: installing component 'lean'").unwrap().0.unwrap(), "Installing Lean");
        assert_eq!(parse_progress("info: syncing channel updates for 'stable'").unwrap().0.unwrap(), "Checking for the latest Lean");
        assert!(parse_progress("error: could not download").unwrap().2.is_some());
        assert!(parse_progress("").is_none());
    }

    #[test]
    fn removal_is_guarded() {
        let base = std::env::temp_dir().join(format!("kwick-math-test-{}", std::process::id()));
        let elan = base.join(".elan");
        std::fs::create_dir_all(&elan).unwrap();
        assert!(safe_to_remove(&elan, &base));
        assert!(!safe_to_remove(&base, &base));
        assert!(!safe_to_remove(Path::new("/usr"), &base));
        std::fs::create_dir_all(base.join("Documents")).unwrap();
        assert!(!safe_to_remove(&base.join("Documents"), &base));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn messages() {
        let d = json!([{"range": {"start": {"line": 2, "character": 4}, "end": {"line": 2, "character": 9}}, "severity": 1, "message": "unsolved goals"},
                       {"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 5}}, "severity": 3, "message": "4"}]);
        let m = lsp_messages(&d);
        assert_eq!(m[0]["severity"], "info");
        assert_eq!(m[1], json!({"line": 2, "col": 4, "endLine": 2, "endCol": 9, "severity": "error", "text": "unsolved goals"}));
        let c = json_messages("{\"severity\":\"error\",\"pos\":{\"line\":3,\"column\":2},\"endPos\":{\"line\":3,\"column\":6},\"data\":\"type mismatch\"}\nnoise\n");
        assert_eq!(c, vec![json!({"line": 2, "col": 2, "endLine": 2, "endCol": 6, "severity": "error", "text": "type mismatch"})]);
    }
}
