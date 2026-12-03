mod eval;
mod expr;
mod lean;
mod num;
mod parse;
mod show;
mod units;

use eval::{reparse, Ctx, Settings, Val};
use serde_json::{json, Map, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Instant;
use units::Units;

const ECB_URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";

struct Shared {
    out: Mutex<std::io::Stdout>,
    units: RwLock<Units>,
    cache: Mutex<HashMap<String, Value>>,
    latest: AtomicU64,
    cas_ok: AtomicBool,
}

impl Shared {
    fn emit(&self, v: Value) {
        let mut o = self.out.lock().unwrap();
        let _ = writeln!(o, "{}", v);
        let _ = o.flush();
    }
}

fn data_home() -> PathBuf {
    std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|_| lean::home().join(".local/share"))
}

fn notes_dir() -> PathBuf {
    std::env::var("KWICK_MATH_NOTES").map(PathBuf::from).unwrap_or_else(|_| data_home().join("kwick-math/notes"))
}

fn note_path(name: &str) -> Result<PathBuf, String> {
    let ok = !name.is_empty()
        && name.len() <= 120
        && !name.starts_with('.')
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || " ._()-".contains(c));
    if !ok {
        return Err("bad note name".into());
    }
    Ok(notes_dir().join(format!("{}.md", name)))
}

fn notes_list() -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(notes_dir()) else { return out };
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().to_string();
        if !fname.ends_with(".md") || !e.path().is_file() {
            continue;
        }
        let name = fname.trim_end_matches(".md").to_string();
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        let head: String = text.chars().take(4096).collect();
        let lines: Vec<&str> = head.lines().filter(|l| !l.trim().is_empty() && !l.starts_with("```")).collect();
        let title = lines.first().map(|l| l.trim().trim_start_matches('#').trim().chars().take(80).collect::<String>()).unwrap_or_else(|| name.clone());
        let preview: String = lines.iter().skip(1).take(3).map(|l| l.trim()).collect::<Vec<_>>().join(" ").chars().take(120).collect();
        let modified = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        out.push(json!({"name": name, "title": title, "preview": preview, "modified": modified}));
    }
    out.sort_by(|a, b| b["modified"].as_u64().cmp(&a["modified"].as_u64()));
    out
}

fn note_save(name: &str, text: &str) -> Result<(), String> {
    let p = note_path(name)?;
    std::fs::create_dir_all(notes_dir()).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("md.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

fn note_delete(name: &str) -> Result<(), String> {
    let p = note_path(name)?;
    let trash = notes_dir().join(".trash");
    std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    std::fs::rename(&p, trash.join(p.file_name().unwrap())).map_err(|e| e.to_string())
}

fn new_note_name() -> String {
    let out = Command::new("date").arg("+Note %Y-%m-%d %H.%M.%S").output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).map(|s| s.trim().to_string()).unwrap_or_else(|| "Note".into());
    let mut name = out.clone();
    let mut k = 2;
    while notes_dir().join(format!("{}.md", name)).exists() {
        name = format!("{} ({})", out, k);
        k += 1;
    }
    name
}

fn rates_path() -> PathBuf {
    lean::cache_dir().join("rates.json")
}

fn parse_ecb(xml: &str) -> Option<(String, Vec<(String, f64)>)> {
    let attr = |tag: &str, key: &str| -> Option<String> {
        let i = tag.find(&format!("{}='", key)).map(|i| (i, '\'')).or_else(|| tag.find(&format!("{}=\"", key)).map(|i| (i, '"')))?;
        let start = i.0 + key.len() + 2;
        let end = tag[start..].find(i.1)? + start;
        Some(tag[start..end].to_string())
    };
    let mut date = String::new();
    let mut rates = Vec::new();
    for part in xml.split('<').skip(1) {
        let tag = part.split('>').next().unwrap_or("");
        if !tag.starts_with("Cube") {
            continue;
        }
        if let Some(t) = attr(tag, "time") {
            date = t;
        }
        if let (Some(c), Some(r)) = (attr(tag, "currency"), attr(tag, "rate")) {
            if let Ok(v) = r.parse::<f64>() {
                rates.push((c, v));
            }
        }
    }
    if rates.is_empty() {
        None
    } else {
        Some((date, rates))
    }
}

fn load_rates(units: &mut Units) {
    let Ok(text) = std::fs::read_to_string(rates_path()) else { return };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return };
    let date = v["date"].as_str().unwrap_or("").to_string();
    let rates: Vec<(String, f64)> = v["rates"].as_object().map(|m| m.iter().filter_map(|(k, r)| r.as_f64().map(|f| (k.clone(), f))).collect()).unwrap_or_default();
    if !rates.is_empty() {
        units.set_rates(&date, &rates);
    }
}

fn appearance() -> Value {
    let cfg = std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| lean::home().join(".config")).join("kwick");
    let rd = |n: &str, d: &str| std::fs::read_to_string(cfg.join(n)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| d.into());
    let light = rd("appearance", "dark") == "light";
    let mut accent = String::new();
    if lean::which("kwick-layout").is_some() {
        if let Ok(o) = Command::new("kwick-layout").args(["colors", "--json"]).output() {
            if let Ok(c) = serde_json::from_slice::<Value>(&o.stdout) {
                accent = c[if light { "light" } else { "dark" }]["accent"].as_str().unwrap_or("").to_string();
            }
        }
    }
    if accent.is_empty() && lean::which("kreadconfig6").is_some() {
        if let Ok(o) = Command::new("kreadconfig6").args(["--file", "kdeglobals", "--group", "General", "--key", "AccentColor"]).output() {
            let s = String::from_utf8_lossy(&o.stdout);
            let p: Vec<u8> = s.trim().split(',').filter_map(|x| x.trim().parse().ok()).collect();
            if p.len() >= 3 {
                accent = format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2]);
            }
        }
    }
    json!({"layout": rd("layout", "macos"), "appearance": if light { "light" } else { "dark" }, "accent": accent})
}

fn cas_script() -> String {
    std::env::var("KWICK_MATH_CAS").unwrap_or_else(|_| "/usr/share/kwick/math/cas.py".into())
}

fn sympy_present() -> bool {
    Command::new("python3")
        .args(["-I", "-c", "import importlib.util,sys;sys.exit(0 if importlib.util.find_spec('sympy') else 1)"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn hash(prev: &str, text: &str) -> String {
    let mut h = DefaultHasher::new();
    prev.hash(&mut h);
    0u8.hash(&mut h);
    text.hash(&mut h);
    format!("{:016x}", h.finish())
}

struct CasJob {
    doc: Vec<Value>,
    targets: Vec<(String, String)>,
    settings: Value,
}

fn needs_cas_line(uid: &Value, input: &Value) -> Value {
    json!({"uid": uid, "kind": "needs_cas", "input": input, "error": "This needs symbolic math. Install it to integrate, take limits and solve harder equations."})
}

pub fn evaluate(units: &Units, lines: &[Value], settings: &Value, cache: &Mutex<HashMap<String, Value>>, cas_ok: bool, abort: &dyn Fn() -> bool) -> Option<(Vec<Value>, Vec<(String, String)>, usize)> {
    let st = Settings::from(settings);
    let mut ctx = Ctx::new(units, st.clone());
    let mut key = st.key();
    let mut out = Vec::new();
    let mut targets = Vec::new();
    let mut last_target = 0;
    let mut ans: Option<Val> = None;
    for (i, item) in lines.iter().enumerate() {
        if abort() {
            return None;
        }
        let uid = item.get("uid").cloned().unwrap_or(json!(i));
        let text = item.get("text").and_then(|t| t.as_str()).unwrap_or("");
        key = hash(&key, text);
        if let Some(a) = &ans {
            ctx.env.insert("ans".into(), a.clone());
        }
        let t0 = Instant::now();
        let line = ctx.line(text);
        let mut m: Map<String, Value> = if line.delegate.is_some() {
            let hit = cache.lock().unwrap().get(&key).cloned();
            match hit {
                Some(Value::Object(c)) => {
                    if let Some(name) = c.get("name").and_then(|n| n.as_str()).or(line.assigns.as_deref()) {
                        let v = c.get("text").and_then(|t| t.as_str()).and_then(reparse).map(Val::E).unwrap_or(Val::Opaque);
                        ctx.env.insert(name.to_string(), v);
                    }
                    if let Some(t) = c.get("text").and_then(|t| t.as_str()).and_then(reparse) {
                        ans = Some(Val::E(t));
                    }
                    c
                }
                _ => {
                    if let Some(name) = &line.assigns {
                        ctx.env.insert(name.clone(), Val::Opaque);
                    }
                    if cas_ok {
                        targets.push((uid.to_string(), key.clone()));
                        last_target = i;
                        line.out
                    } else {
                        needs_cas_line(&uid, line.out.get("input").unwrap_or(&json!(""))).as_object().cloned().unwrap()
                    }
                }
            }
        } else {
            let kind = line.out.get("kind").and_then(|k| k.as_str()).unwrap_or("");
            if (kind == "value" || kind == "assign") && ctx.last.is_some() {
                ans = ctx.last.take();
            }
            line.out
        };
        m.insert("uid".into(), uid);
        m.entry("ms").or_insert(json!((t0.elapsed().as_secs_f64() * 10000.0).round() / 10.0));
        out.push(Value::Object(m));
    }
    Some((out, targets, last_target))
}

struct Cas {
    child: Option<(Child, ChildStdin, BufReader<ChildStdout>)>,
    seq: u64,
}

impl Cas {
    fn ensure(&mut self) -> Result<(), String> {
        if let Some((c, _, _)) = self.child.as_mut() {
            if c.try_wait().ok().flatten().is_none() {
                return Ok(());
            }
        }
        self.child = None;
        let mut child = Command::new("python3").args(["-I", &cas_script()]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut first = String::new();
        stdout.read_line(&mut first).map_err(|e| e.to_string())?;
        let ready: Value = serde_json::from_str(first.trim()).unwrap_or(json!({}));
        if ready["ready"] != true {
            let _ = child.kill();
            return Err(ready["error"].as_str().unwrap_or("symbolic math isn't available").to_string());
        }
        self.child = Some((child, stdin, stdout));
        Ok(())
    }

    fn run(&mut self, job: &CasJob) -> Result<Vec<Value>, String> {
        self.ensure()?;
        self.seq += 1;
        let (_, stdin, stdout) = self.child.as_mut().unwrap();
        let req = json!({"id": self.seq, "op": "eval", "lines": job.doc, "settings": job.settings});
        writeln!(stdin, "{}", req).map_err(|e| e.to_string())?;
        stdin.flush().map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            if stdout.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                self.child = None;
                return Err("symbolic math stopped".into());
            }
            let v: Value = match serde_json::from_str(line.trim()) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if v["id"].as_u64() == Some(self.seq) {
                return Ok(v["lines"].as_array().cloned().unwrap_or_default());
            }
        }
    }
}

fn cas_loop(rx: Receiver<CasJob>, sh: Arc<Shared>) {
    let mut cas = Cas { child: None, seq: 0 };
    while let Ok(mut job) = rx.recv() {
        while let Ok(j) = rx.try_recv() {
            job = j;
        }
        let res = cas.run(&job);
        let mut updates = Vec::new();
        match res {
            Ok(lines) => {
                let mut cache = sh.cache.lock().unwrap();
                for (uid, key) in &job.targets {
                    if let Some(l) = lines.iter().find(|l| l["uid"].to_string() == *uid) {
                        let mut c = l.clone();
                        if let Some(o) = c.as_object_mut() {
                            o.remove("uid");
                            o.insert("cas".into(), json!(true));
                        }
                        cache.insert(key.clone(), c.clone());
                        c["uid"] = l["uid"].clone();
                        updates.push(c);
                    }
                }
                if cache.len() > 4000 {
                    cache.clear();
                }
            }
            Err(e) => {
                sh.cas_ok.store(false, Ordering::SeqCst);
                sh.emit(json!({"op": "cas", "available": false, "error": e}));
                for (uid, _) in &job.targets {
                    let u: Value = serde_json::from_str(uid).unwrap_or(json!(uid));
                    updates.push(needs_cas_line(&u, &json!("")));
                }
            }
        }
        if !updates.is_empty() {
            sh.emit(json!({"op": "update", "lines": updates}));
        }
    }
}

fn eval_loop(rx: Receiver<Value>, sh: Arc<Shared>, cas_tx: std::sync::mpsc::Sender<CasJob>) {
    while let Ok(mut req) = rx.recv() {
        while let Ok(r) = rx.try_recv() {
            req = r;
        }
        let id = req["id"].as_u64().unwrap_or(0);
        let lines = req["lines"].as_array().cloned().unwrap_or_default();
        let settings = req.get("settings").cloned().unwrap_or(json!({}));
        let t0 = Instant::now();
        let units = sh.units.read().unwrap();
        let abort = || sh.latest.load(Ordering::SeqCst) > id;
        let res = evaluate(&units, &lines, &settings, &sh.cache, sh.cas_ok.load(Ordering::SeqCst), &abort);
        drop(units);
        let Some((out, targets, last)) = res else { continue };
        sh.emit(json!({"id": id, "lines": out, "ms": (t0.elapsed().as_secs_f64() * 10000.0).round() / 10.0}));
        if !targets.is_empty() {
            let doc: Vec<Value> = lines.iter().take(last + 1).cloned().collect();
            let _ = cas_tx.send(CasJob { doc, targets, settings });
        }
    }
}

fn lean_loop(rx: Receiver<Value>, sh: Arc<Shared>, installer: Arc<lean::Installer>) {
    let mut session = lean::Session::new();
    let emit: lean::Emit = {
        let sh = sh.clone();
        Arc::new(move |v| sh.emit(v))
    };
    while let Ok(mut req) = rx.recv() {
        if req["op"] == "lean_check" {
            while let Ok(next) = rx.try_recv() {
                if next["op"] == "lean_check" {
                    sh.emit(json!({"id": req["id"], "stale": true}));
                    req = next;
                } else {
                    handle_lean(&next, &sh, &installer, &mut session, &emit);
                }
            }
        }
        handle_lean(&req, &sh, &installer, &mut session, &emit);
    }
    session.stop();
}

fn handle_lean(req: &Value, sh: &Arc<Shared>, installer: &Arc<lean::Installer>, session: &mut lean::Session, emit: &lean::Emit) {
    let id = req["id"].clone();
    match req["op"].as_str().unwrap_or("") {
        "lean_status" => sh.emit(json!({"id": id, "status": lean::status(true)})),
        "lean_install" => {
            let mut r = installer.install(&id, emit);
            r["id"] = id;
            r["done"] = json!(true);
            r["status"] = lean::status(true);
            sh.emit(r);
        }
        "lean_remove" => {
            let mut r = lean::remove(session);
            r["id"] = id;
            r["status"] = lean::status(true);
            sh.emit(r);
        }
        "lean_check" => {
            let mut r = session.check(req["text"].as_str().unwrap_or(""), req["line"].as_i64().unwrap_or(0), req["col"].as_i64().unwrap_or(0));
            r["id"] = id;
            r["cell"] = req["cell"].clone();
            sh.emit(r);
        }
        "lean_stop" => {
            session.stop();
            sh.emit(json!({"id": id, "ok": true}));
        }
        _ => {}
    }
}

fn handle(req: Value, sh: &Arc<Shared>) {
    let id = req["id"].clone();
    let name = req["name"].as_str().unwrap_or("").to_string();
    match req["op"].as_str().unwrap_or("") {
        "notes" => sh.emit(json!({"id": id, "notes": notes_list(), "dir": notes_dir().to_string_lossy()})),
        "note_load" => match note_path(&name).and_then(|p| std::fs::read_to_string(p).map_err(|e| e.to_string())) {
            Ok(t) => sh.emit(json!({"id": id, "name": name, "text": t})),
            Err(e) => sh.emit(json!({"id": id, "error": e})),
        },
        "note_save" => match note_save(&name, req["text"].as_str().unwrap_or("")) {
            Ok(()) => sh.emit(json!({"id": id, "ok": true})),
            Err(e) => sh.emit(json!({"id": id, "ok": false, "error": e})),
        },
        "note_delete" => match note_delete(&name) {
            Ok(()) => sh.emit(json!({"id": id, "ok": true})),
            Err(e) => sh.emit(json!({"id": id, "ok": false, "error": e})),
        },
        "note_new" => sh.emit(json!({"id": id, "name": new_note_name()})),
        "rates_info" => {
            let u = sh.units.read().unwrap();
            sh.emit(json!({"id": id, "date": u.rates_date}));
        }
        "ping" => sh.emit(json!({"id": id, "ok": true})),
        "appearance" => {
            let sh = sh.clone();
            thread::spawn(move || {
                let mut a = appearance();
                a["id"] = id;
                sh.emit(a);
            });
        }
        "cas_status" => {
            let sh = sh.clone();
            thread::spawn(move || {
                let ok = sympy_present();
                sh.cas_ok.store(ok, Ordering::SeqCst);
                sh.emit(json!({"id": id, "op": "cas", "available": ok}));
            });
        }
        "cas_install" => {
            let ok = Command::new("kwick-store").args(["app", "apt:python3-sympy"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok();
            sh.emit(json!({"id": id, "ok": ok}));
        }
        "rates_update" => {
            let sh = sh.clone();
            thread::spawn(move || {
                let r = Command::new("curl").args(["-fsSL", "--proto", "=https", "--max-time", "20", ECB_URL]).output();
                let parsed = r.ok().filter(|o| o.status.success()).and_then(|o| parse_ecb(&String::from_utf8_lossy(&o.stdout)));
                match parsed {
                    Some((date, rates)) => {
                        let map: Map<String, Value> = rates.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
                        let _ = std::fs::create_dir_all(lean::cache_dir());
                        let _ = std::fs::write(rates_path(), json!({"date": date, "base": "EUR", "rates": map, "source": "European Central Bank"}).to_string());
                        sh.units.write().unwrap().set_rates(&date, &rates);
                        sh.cache.lock().unwrap().clear();
                        sh.emit(json!({"id": id, "ok": true, "date": date, "count": rates.len()}));
                    }
                    None => sh.emit(json!({"id": id, "ok": false, "error": "couldn't download exchange rates"})),
                }
            });
        }
        _ => sh.emit(json!({"id": id, "error": "unknown request"})),
    }
}

fn serve() {
    let mut u = Units::new();
    load_rates(&mut u);
    let sh = Arc::new(Shared { out: Mutex::new(std::io::stdout()), units: RwLock::new(u), cache: Mutex::new(HashMap::new()), latest: AtomicU64::new(0), cas_ok: AtomicBool::new(true) });
    sh.emit(json!({"ready": true, "engine": format!("kwick-math {}", env!("CARGO_PKG_VERSION"))}));
    {
        let sh = sh.clone();
        thread::spawn(move || {
            let ok = sympy_present();
            sh.cas_ok.store(ok, Ordering::SeqCst);
            sh.emit(json!({"op": "cas", "available": ok}));
        });
    }
    let (eval_tx, eval_rx) = channel::<Value>();
    let (cas_tx, cas_rx) = channel::<CasJob>();
    let (lean_tx, lean_rx) = channel::<Value>();
    let installer = Arc::new(lean::Installer::new());
    {
        let sh = sh.clone();
        thread::spawn(move || eval_loop(eval_rx, sh, cas_tx));
    }
    {
        let sh = sh.clone();
        thread::spawn(move || cas_loop(cas_rx, sh));
    }
    {
        let (sh, inst) = (sh.clone(), installer.clone());
        thread::spawn(move || lean_loop(lean_rx, sh, inst));
    }
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(req) = serde_json::from_str::<Value>(line.trim()) else { continue };
        let op = req["op"].as_str().unwrap_or("").to_string();
        if op == "eval" {
            sh.latest.store(req["id"].as_u64().unwrap_or(0), Ordering::SeqCst);
            let _ = eval_tx.send(req);
        } else if op == "lean_cancel" {
            installer.cancel();
            sh.emit(json!({"id": req["id"], "ok": true}));
        } else if op.starts_with("lean") {
            let _ = lean_tx.send(req);
        } else {
            handle(req, &sh);
        }
    }
    installer.cancel();
    std::process::exit(0);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("eval") {
        let exact = !args.iter().any(|a| a == "--decimal");
        let texts: Vec<String> = {
            let given: Vec<String> = args[2..].iter().filter(|a| !a.starts_with("--")).cloned().collect();
            if given.is_empty() {
                std::io::stdin().lock().lines().map_while(Result::ok).collect()
            } else {
                given
            }
        };
        let lines: Vec<Value> = texts.iter().enumerate().map(|(i, t)| json!({"uid": i, "text": t})).collect();
        let mut u = Units::new();
        load_rates(&mut u);
        let cache = Mutex::new(HashMap::new());
        if let Some((out, _, _)) = evaluate(&u, &lines, &json!({"exact": exact, "digits": 10}), &cache, true, &|| false) {
            for l in out {
                println!("{}", l);
            }
        }
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("--version") {
        println!("kwick-math-engine {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    serve();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecb() {
        let xml = "<gesmes:Envelope><Cube><Cube time='2026-01-02'><Cube currency='USD' rate='1.25'/><Cube currency='GBP' rate='0.8'/></Cube></Cube></gesmes:Envelope>";
        let (d, r) = parse_ecb(xml).unwrap();
        assert_eq!(d, "2026-01-02");
        assert_eq!(r, vec![("USD".into(), 1.25), ("GBP".into(), 0.8)]);
    }

    #[test]
    fn currency_and_cache() {
        let mut u = Units::new();
        u.set_rates("2026-01-02", &[("USD".into(), 1.25), ("GBP".into(), 0.8)]);
        let cache = Mutex::new(HashMap::new());
        let lines = vec![json!({"uid": "a", "text": "$100 in EUR"}), json!({"uid": "b", "text": "10 EUR in GBP"}), json!({"uid": "c", "text": "F = integrate(sin(x)^2, x)"}), json!({"uid": "d", "text": "F + 1"})];
        let (out, targets, last) = evaluate(&u, &lines, &json!({}), &cache, true, &|| false).unwrap();
        assert_eq!(out[0]["text"], "80 EUR");
        assert_eq!(out[1]["text"], "8 GBP");
        assert_eq!(out[2]["kind"], "pending");
        assert_eq!(out[3]["kind"], "pending");
        assert_eq!(targets.len(), 2);
        assert_eq!(last, 3);
        cache.lock().unwrap().insert(targets[0].1.clone(), json!({"kind": "assign", "name": "F", "text": "x/2 - sin(x)*cos(x)/2", "latex": "L"}));
        let (out, targets, _) = evaluate(&u, &lines, &json!({}), &cache, true, &|| false).unwrap();
        assert_eq!(out[2]["latex"], "L");
        assert_eq!(out[2]["uid"], "c");
        assert_eq!(out[3]["text"], "x/2 - cos(x)*sin(x)/2 + 1");
        assert!(targets.is_empty());
        let (out, _, _) = evaluate(&u, &lines[2..3].to_vec(), &json!({}), &Mutex::new(HashMap::new()), false, &|| false).unwrap();
        assert_eq!(out[0]["kind"], "needs_cas");
    }

    #[test]
    fn notes_roundtrip() {
        let dir = std::env::temp_dir().join(format!("kwick-math-notes-{}", std::process::id()));
        std::env::set_var("KWICK_MATH_NOTES", &dir);
        note_save("Physics", "# Kinematics\nv = 3 m/s\n").unwrap();
        let l = notes_list();
        assert_eq!(l[0]["name"], "Physics");
        assert_eq!(l[0]["title"], "Kinematics");
        note_delete("Physics").unwrap();
        assert!(notes_list().is_empty());
        assert!(dir.join(".trash/Physics.md").exists());
        assert!(note_path("../x").is_err());
        assert!(note_path(".hidden").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
