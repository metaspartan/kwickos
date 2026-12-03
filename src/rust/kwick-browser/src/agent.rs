use adw::prelude::*;
use gtk::glib;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::rc::Rc;
use std::time::Duration;
use webkit::prelude::*;

use crate::app::shared;
use crate::protocol::{self, Cmd, Grant, Locator, RpcError};
use crate::tab::Tab;

pub const AGENT_JS: &str = include_str!("../data/agent.js");
pub const WORLD: &str = "kwick-agent";

pub struct Conn {
    pub session: protocol::Session,
    pub peer: String,
    pub tab: Option<u64>,
    pub shot_scale: f64,
}

type Waiters = Vec<async_channel::Sender<(bool, bool)>>;

#[derive(Default)]
pub struct Agents {
    pub conns: RefCell<HashMap<u64, Rc<RefCell<Conn>>>>,
    pub prompting: RefCell<HashMap<String, Waiters>>,
    pub stopped: RefCell<std::collections::HashSet<String>>,
}

enum Msg {
    Open { conn: u64, peer: String },
    Req { conn: u64, req: protocol::Request, reply: async_channel::Sender<String> },
    Closed { conn: u64 },
}

fn peer_info(s: &UnixStream) -> Option<(u32, i32)> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let r = unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cred as *mut _ as *mut libc::c_void, &mut len) };
    if r != 0 {
        return None;
    }
    Some((cred.uid, cred.pid))
}

fn proc_name(pid: i32) -> String {
    let comm = |p: i32| std::fs::read_to_string(format!("/proc/{p}/comm")).unwrap_or_default().trim().to_string();
    let parent = |p: i32| -> Option<i32> {
        let stat = std::fs::read_to_string(format!("/proc/{p}/stat")).ok()?;
        let j = stat.rfind(')')?;
        stat[j + 1..].split_whitespace().nth(1)?.parse().ok()
    };
    const PLUMBING: &[&str] = &["kwick-browser", "sh", "bash", "dash", "zsh", "fish", "env", "timeout", "nice", "setsid", "kwick-mcp", "kwick-agents", "bwrap"];
    let first = comm(pid);
    let mut p = pid;
    for _ in 0..8 {
        let c = comm(p);
        if !c.is_empty() && !PLUMBING.contains(&c.as_str()) {
            return if p == pid { c } else { format!("{c} (through {first})") };
        }
        match parent(p) {
            Some(pp) if pp > 1 => p = pp,
            _ => break,
        }
    }
    first
}
pub fn start_server() {
    let path = crate::paths::socket_path();
    if let Ok(s) = UnixStream::connect(&path) {
        drop(s);
        eprintln!("kwick-browser: another instance owns {}", path.display());
        return;
    }
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("kwick-browser: automation socket {}: {e}", path.display());
            return;
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    let (tx, rx) = async_channel::unbounded::<Msg>();
    let me = crate::paths::uid();
    std::thread::spawn(move || {
        let mut next: u64 = 1;
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            let Some((uid, pid)) = peer_info(&stream) else { continue };
            if uid != me {
                continue;
            }
            let conn = next;
            next += 1;
            let tx = tx.clone();
            std::thread::spawn(move || serve_conn(conn, pid, stream, tx));
        }
    });
    glib::spawn_future_local(async move {
        while let Ok(m) = rx.recv().await {
            match m {
                Msg::Open { conn, peer } => {
                    shared().agents.conns.borrow_mut().insert(conn, Rc::new(RefCell::new(Conn { session: protocol::Session::new(), peer, tab: None, shot_scale: 1.0 })));
                }
                Msg::Req { conn, req, reply } => {
                    glib::spawn_future_local(async move {
                        let line = handle(conn, req).await;
                        let _ = reply.send(line).await;
                    });
                }
                Msg::Closed { conn } => {
                    let c = shared().agents.conns.borrow_mut().remove(&conn);
                    if let Some(c) = c {
                        release_tabs(&c.borrow());
                    }
                    refresh_banners();
                }
            }
        }
    });
}

pub fn stop_server() {
    let path = crate::paths::socket_path();
    let _ = std::fs::remove_file(path);
}

fn serve_conn(conn: u64, pid: i32, stream: UnixStream, tx: async_channel::Sender<Msg>) {
    let _ = tx.send_blocking(Msg::Open { conn, peer: proc_name(pid) });
    let Ok(mut w) = stream.try_clone() else { return };
    let r = BufReader::new(stream);
    for line in r.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if line.len() > 4 * 1024 * 1024 {
            let _ = writeln!(w, "{}", protocol::err(&Value::Null, &RpcError::new(protocol::INVALID_REQUEST, "request too large")));
            break;
        }
        let out = match protocol::parse_line(&line) {
            Ok(req) => {
                let (rtx, rrx) = async_channel::bounded(1);
                if tx.send_blocking(Msg::Req { conn, req, reply: rtx }).is_err() {
                    break;
                }
                match rrx.recv_blocking() {
                    Ok(s) => s,
                    Err(_) => break,
                }
            }
            Err((id, e)) => protocol::err(&id, &e),
        };
        if writeln!(w, "{out}").is_err() {
            break;
        }
        let _ = w.flush();
    }
    let _ = tx.send_blocking(Msg::Closed { conn });
}

fn release_tabs(c: &Conn) {
    let name = c.session.agent.clone();
    if name.is_empty() {
        return;
    }
    let still = shared().agents.conns.borrow().values().any(|o| o.borrow().session.agent == name && o.borrow().session.grant == Grant::Allowed);
    if still {
        return;
    }
    for t in shared().tabs.borrow().values().filter_map(|w| w.upgrade()) {
        if t.agent.borrow().as_deref() == Some(name.as_str()) {
            t.agent.replace(None);
            t.update_indicator();
        }
    }
}

pub fn refresh_banners() {
    let sh = shared();
    let mut names: Vec<String> = sh.agents.conns.borrow().values().filter(|c| c.borrow().session.grant == Grant::Allowed).map(|c| c.borrow().session.agent.clone()).collect();
    names.sort();
    names.dedup();
    let text = match names.len() {
        0 => None,
        1 => Some(format!("{} is controlling K Browser. It can open pages, read them, click and type.", names[0])),
        _ => Some(format!("{} are controlling K Browser.", names.join(", "))),
    };
    for w in sh.windows.borrow().iter() {
        w.set_banner(text.as_deref());
    }
}

pub fn stop_all() {
    let sh = shared();
    let conns: Vec<Rc<RefCell<Conn>>> = sh.agents.conns.borrow().values().cloned().collect();
    for c in conns {
        let mut c = c.borrow_mut();
        if c.session.grant == Grant::Allowed {
            c.session.grant = Grant::Stopped;
            sh.agents.stopped.borrow_mut().insert(c.session.agent.clone());
        }
    }
    for t in sh.tabs.borrow().values().filter_map(|w| w.upgrade()) {
        if t.agent.borrow().is_some() {
            t.agent.replace(None);
            t.update_indicator();
        }
    }
    refresh_banners();
}

async fn prompt(agent: &str, peer: &str, scripts: bool) -> (bool, bool, bool) {
    let sh = shared();
    let win = match sh.current_window(false) {
        Some(w) => w,
        None => {
            crate::app::open_urls(Vec::new(), false, true);
            match sh.current_window(false) {
                Some(w) => w,
                None => return (false, false, false),
            }
        }
    };
    win.window.present();
    let body = format!(
        "It will be able to open pages, read them and click and type in this browser, including on sites where you are signed in. A banner with a Stop button stays visible while it works.\n\nRequested by: {}",
        if peer.is_empty() { "unknown program" } else { peer }
    );
    let dialog = adw::AlertDialog::new(Some(&format!("Allow \u{201c}{agent}\u{201d} to control K Browser?")), Some(&body));
    let scripts_check = gtk::CheckButton::with_label("Also let it run its own scripts in pages");
    if scripts {
        dialog.set_extra_child(Some(&scripts_check));
    }
    dialog.add_responses(&[("deny", "_Don\u{2019}t Allow"), ("once", "Allow _Once"), ("always", "_Always Allow")]);
    dialog.set_response_appearance("once", adw::ResponseAppearance::Suggested);
    dialog.set_response_appearance("deny", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("once"));
    dialog.set_close_response("deny");
    let r = dialog.choose_future(Some(&win.window)).await;
    let js = scripts && scripts_check.is_active();
    match r.as_str() {
        "always" => (true, js, true),
        "once" => (true, js, false),
        _ => (false, false, false),
    }
}

async fn hello(conn: &Rc<RefCell<Conn>>, agent: String, scripts: bool) -> Result<Value, RpcError> {
    let sh = shared();
    if !sh.prefs.borrow().agent_access {
        conn.borrow_mut().session.grant = Grant::Denied;
        return Err(RpcError::new(protocol::DENIED, "agent access is turned off in K Browser settings; tell the user"));
    }
    {
        let c = conn.borrow();
        if c.session.grant == Grant::Stopped {
            return Err(RpcError::new(protocol::STOPPED, "the user stopped agent control of K Browser; do not retry, tell the user"));
        }
        if c.session.grant == Grant::Allowed && c.session.agent == agent && (!scripts || c.session.scripts) {
            return Ok(json!({"agent": agent, "granted": true, "scripts": c.session.scripts}));
        }
    }
    let stopped = sh.agents.stopped.borrow().contains(&agent);
    let stored = if stopped { None } else { sh.store.borrow().agent(&agent) };
    let (ok, js) = match stored {
        Some((d, js)) if d == "allow" && (!scripts || js) => (true, js),
        Some((d, _)) if d == "deny" => (false, false),
        _ => {
            let waiting = sh.agents.prompting.borrow().contains_key(&agent);
            if waiting {
                let (tx, rx) = async_channel::bounded(1);
                if let Some(v) = sh.agents.prompting.borrow_mut().get_mut(&agent) {
                    v.push(tx);
                }
                rx.recv().await.unwrap_or((false, false))
            } else {
                sh.agents.prompting.borrow_mut().insert(agent.clone(), Vec::new());
                let peer = conn.borrow().peer.clone();
                let (ok, js, always) = prompt(&agent, &peer, scripts).await;
                if ok {
                    sh.agents.stopped.borrow_mut().remove(&agent);
                }
                if always {
                    sh.store.borrow().set_agent(&agent, Some("allow"), js);
                }
                let waiters = sh.agents.prompting.borrow_mut().remove(&agent).unwrap_or_default();
                for w in waiters {
                    let _ = w.try_send((ok, js));
                }
                (ok, js)
            }
        }
    };
    {
        let mut c = conn.borrow_mut();
        c.session.agent = agent.clone();
        c.session.grant = if ok { Grant::Allowed } else { Grant::Denied };
        c.session.scripts = ok && js;
    }
    refresh_banners();
    if !ok {
        return Err(RpcError::new(protocol::DENIED, "the user did not allow this agent to control K Browser; do not retry, tell the user"));
    }
    Ok(json!({"agent": agent, "granted": true, "scripts": js, "methods": protocol::method_list()}))
}

fn tab_json(t: &Rc<Tab>, active: bool) -> Value {
    let loading = t.view.borrow().as_ref().map(|v| v.is_loading()).unwrap_or(false);
    json!({
        "id": t.id,
        "title": t.display_title(),
        "url": t.url.borrow().clone(),
        "active": active,
        "loading": loading,
        "suspended": t.view.borrow().is_none(),
    })
}

fn agent_tabs() -> Vec<(Rc<Tab>, bool)> {
    let mut out = Vec::new();
    for w in shared().normal_windows() {
        let cur = w.current_tab();
        for t in w.ordered_tabs() {
            let active = cur.as_ref().map(|c| Rc::ptr_eq(c, &t)).unwrap_or(false);
            out.push((t, active));
        }
    }
    out
}

fn resolve_tab(conn: &Rc<RefCell<Conn>>, tab: Option<u64>) -> Result<Rc<Tab>, RpcError> {
    let sh = shared();
    let id = tab.or(conn.borrow().tab);
    let t = match id.and_then(|i| sh.tab(i)) {
        Some(t) if !t.private => Some(t),
        Some(_) => return Err(RpcError::new(protocol::NO_TAB, "that tab is in a private window, which agents cannot use")),
        None if tab.is_some() => return Err(RpcError::new(protocol::NO_TAB, format!("no tab {}; call tabs.list", tab.unwrap_or(0)))),
        None => None,
    };
    let t = match t {
        Some(t) => t,
        None => match sh.current_window(false).and_then(|w| w.current_tab()) {
            Some(t) => t,
            None => {
                crate::app::open_urls(Vec::new(), false, true);
                sh.current_window(false).and_then(|w| w.current_tab()).ok_or_else(|| RpcError::new(protocol::NO_TAB, "no browser window"))?
            }
        },
    };
    claim(conn, &t);
    Ok(t)
}

fn claim(conn: &Rc<RefCell<Conn>>, t: &Rc<Tab>) {
    let name = conn.borrow().session.agent.clone();
    conn.borrow_mut().tab = Some(t.id);
    if t.agent.borrow().as_deref() != Some(name.as_str()) {
        t.agent.replace(Some(name));
        t.update_indicator();
    }
    t.wake();
    if let (Some(w), Some(p)) = (t.win(), t.page.borrow().clone()) {
        if !p.is_selected() {
            w.tab_view.set_selected_page(&p);
        }
    }
}

async fn wait_loaded(t: &Rc<Tab>, timeout: Duration) -> Result<(), RpcError> {
    let rx = t.wait_load();
    match glib::future_with_timeout(timeout, rx.recv()).await {
        Ok(Ok(Ok(()))) => Ok(()),
        Ok(Ok(Err(e))) => Err(RpcError::new(protocol::PAGE_ERROR, e)),
        Ok(Err(_)) => Ok(()),
        Err(_) => Err(RpcError::new(protocol::TIMEOUT, "the page is still loading; call page.wait or browser_snapshot to continue")),
    }
}

async fn settle(t: &Rc<Tab>, seq: u64, patience_ms: u64) -> bool {
    for _ in 0..(patience_ms / 100).max(1) {
        if t.nav_seq.get() != seq || t.busy() {
            let _ = wait_loaded(t, Duration::from_secs(20)).await;
            return true;
        }
        glib::timeout_future(Duration::from_millis(100)).await;
    }
    false
}

async fn js(t: &Rc<Tab>, expr: &str) -> Result<Value, RpcError> {
    let v = t.ensure_view();
    let body = format!("{AGENT_JS}\nreturn {expr};");
    let r = v.call_async_javascript_function_future(&body, None, Some(WORLD), None).await;
    match r {
        Ok(val) => Ok(val.to_json(0).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null)),
        Err(e) => Err(RpcError::new(protocol::PAGE_ERROR, e.message().trim_start_matches("Error: ").to_string())),
    }
}

fn locator_json(l: &Locator) -> Value {
    match l {
        Locator::Ref(r) => json!({"ref": r}),
        Locator::Selector(s) => json!({"selector": s}),
        Locator::Text(t) => json!({"text": t}),
        Locator::Point(x, y) => json!({"x": x, "y": y}),
    }
}

fn scale_point(conn: &Rc<RefCell<Conn>>, l: &Locator) -> Locator {
    match l {
        Locator::Point(x, y) => {
            let s = conn.borrow().shot_scale;
            let s = if s > 0.0 { s } else { 1.0 };
            Locator::Point(x / s, y / s)
        }
        o => o.clone(),
    }
}

async fn screenshot(conn: &Rc<RefCell<Conn>>, t: &Rc<Tab>, full: bool, max_width: u32) -> Result<Value, RpcError> {
    let v = t.ensure_view();
    let vp = js(t, "__kb.viewport()").await.unwrap_or(Value::Null);
    let css_w = vp.get("width").and_then(|w| w.as_f64()).unwrap_or(0.0);
    let region = if full { webkit::SnapshotRegion::FullDocument } else { webkit::SnapshotRegion::Visible };
    let tex = v.snapshot_future(region, webkit::SnapshotOptions::NONE).await.map_err(|e| RpcError::new(protocol::PAGE_ERROR, format!("snapshot failed: {}", e.message())))?;
    let bytes = tex.save_to_png_bytes();
    let (mut w, mut h) = (tex.width(), tex.height());
    let mut png = bytes.to_vec();
    if w as u32 > max_width {
        let stream = gtk::gio::MemoryInputStream::from_bytes(&bytes);
        let pb = gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, gtk::gio::Cancellable::NONE).map_err(|e| RpcError::new(protocol::PAGE_ERROR, e.to_string()))?;
        let nw = max_width as i32;
        let nh = ((h as f64) * (nw as f64) / (w as f64)).round().max(1.0) as i32;
        if let Some(scaled) = pb.scale_simple(nw, nh, gtk::gdk_pixbuf::InterpType::Bilinear) {
            if let Ok(b) = scaled.save_to_bufferv("png", &[]) {
                png = b;
                w = nw;
                h = nh;
            }
        }
    }
    conn.borrow_mut().shot_scale = if css_w > 0.0 { w as f64 / css_w } else { 1.0 };
    Ok(json!({
        "png": glib::base64_encode(&png).to_string(),
        "width": w,
        "height": h,
        "url": t.url.borrow().clone(),
        "scale": conn.borrow().shot_scale,
    }))
}

async fn run(conn: &Rc<RefCell<Conn>>, cmd: Cmd) -> Result<Value, RpcError> {
    let sh = shared();
    match cmd {
        Cmd::Hello { agent, scripts } => hello(conn, agent, scripts).await,
        Cmd::Bye => {
            let c = conn.borrow();
            release_tabs(&c);
            drop(c);
            conn.borrow_mut().session.grant = Grant::Pending;
            refresh_banners();
            Ok(json!({"bye": true}))
        }
        Cmd::Status => Ok(json!({
            "browser": "K Browser",
            "version": env!("CARGO_PKG_VERSION"),
            "webkit": format!("{}.{}.{}", webkit::functions::major_version(), webkit::functions::minor_version(), webkit::functions::micro_version()),
            "windows": sh.normal_windows().len(),
            "tabs": agent_tabs().len(),
            "agent": conn.borrow().session.agent.clone(),
            "scripts": conn.borrow().session.scripts,
        })),
        Cmd::TabsList => Ok(json!({"tabs": agent_tabs().iter().map(|(t, a)| tab_json(t, *a)).collect::<Vec<_>>()})),
        Cmd::TabOpen { url, background } => {
            let target = match &url {
                Some(u) => Some(protocol::url_allowed(u)?),
                None => None,
            };
            let w = match sh.current_window(false) {
                Some(w) => w,
                None => {
                    crate::app::open_urls(Vec::new(), false, true);
                    sh.current_window(false).ok_or_else(|| RpcError::new(protocol::NO_TAB, "no browser window"))?
                }
            };
            let t = w.add_tab(target.as_deref(), !background, false);
            let name = conn.borrow().session.agent.clone();
            t.agent.replace(Some(name));
            t.update_indicator();
            if !background {
                conn.borrow_mut().tab = Some(t.id);
            }
            if target.is_some() {
                let _ = wait_loaded(&t, Duration::from_secs(30)).await;
            }
            Ok(tab_json(&t, !background))
        }
        Cmd::TabClose { tab } => {
            let t = sh.tab(tab).filter(|t| !t.private).ok_or_else(|| RpcError::new(protocol::NO_TAB, format!("no tab {tab}")))?;
            if let Some(w) = t.win() {
                w.close_tab(&t);
            }
            if conn.borrow().tab == Some(tab) {
                conn.borrow_mut().tab = None;
            }
            Ok(json!({"closed": tab}))
        }
        Cmd::TabActivate { tab } => {
            let t = resolve_tab(conn, Some(tab))?;
            if let Some(w) = t.win() {
                w.window.present();
            }
            Ok(tab_json(&t, true))
        }
        Cmd::Navigate { tab, url, wait } => {
            let u = protocol::url_allowed(&url)?;
            let t = resolve_tab(conn, tab)?;
            t.load(&u);
            if wait {
                wait_loaded(&t, Duration::from_secs(30)).await?;
            }
            Ok(json!({"tab": t.id, "url": t.url.borrow().clone(), "title": t.display_title()}))
        }
        Cmd::Back { tab } => nav(conn, tab, 0).await,
        Cmd::Forward { tab } => nav(conn, tab, 1).await,
        Cmd::Reload { tab } => nav(conn, tab, 2).await,
        Cmd::Click { tab, at } => {
            let t = resolve_tab(conn, tab)?;
            let at = scale_point(conn, &at);
            let seq = t.nav_seq.get();
            let r = js(&t, &format!("__kb.click({})", locator_json(&at))).await?;
            let expect = r.get("expect_navigation").and_then(|v| v.as_bool()).unwrap_or(false);
            let navigated = settle(&t, seq, if expect { 6000 } else { 1000 }).await;
            let after = t.url.borrow().clone();
            Ok(json!({"result": r, "navigated": navigated, "url": after, "title": t.display_title()}))
        }
        Cmd::Type { tab, at, text, submit, clear } => {
            let t = resolve_tab(conn, tab)?;
            let mut a = at.map(|l| locator_json(&scale_point(conn, &l))).unwrap_or(json!({}));
            a["text"] = json!(text);
            a["submit"] = json!(submit);
            a["clear"] = json!(clear);
            let seq = t.nav_seq.get();
            let r = js(&t, &format!("__kb.type({a})")).await?;
            let navigated = submit && settle(&t, seq, 6000).await;
            Ok(json!({"result": r, "navigated": navigated, "url": t.url.borrow().clone()}))
        }
        Cmd::Press { tab, key } => {
            let t = resolve_tab(conn, tab)?;
            let seq = t.nav_seq.get();
            let r = js(&t, &format!("__kb.press({})", json!({"key": key}))).await?;
            let navigated = settle(&t, seq, if key == "Enter" { 3000 } else { 600 }).await;
            Ok(json!({"result": r, "navigated": navigated, "url": t.url.borrow().clone()}))
        }
        Cmd::Scroll { tab, dx, dy, to, at } => {
            let t = resolve_tab(conn, tab)?;
            let mut a = at.map(|l| locator_json(&l)).unwrap_or(json!({}));
            a["dx"] = json!(dx);
            a["dy"] = json!(dy);
            if let Some(to) = to {
                a["to"] = json!(to);
            }
            js(&t, &format!("__kb.scroll({a})")).await
        }
        Cmd::Screenshot { tab, full, max_width } => {
            let t = resolve_tab(conn, tab)?;
            screenshot(conn, &t, full, max_width).await
        }
        Cmd::Text { tab, max_chars } => {
            let t = resolve_tab(conn, tab)?;
            js(&t, &format!("__kb.text({max_chars})")).await
        }
        Cmd::Accessibility { tab, max_nodes } => {
            let t = resolve_tab(conn, tab)?;
            let mut r = js(&t, &format!("__kb.outline({max_nodes})")).await?;
            r["title"] = json!(t.display_title());
            r["url"] = json!(t.url.borrow().clone());
            Ok(r)
        }
        Cmd::Eval { tab, script } => {
            let t = resolve_tab(conn, tab)?;
            let v = t.ensure_view();
            match v.call_async_javascript_function_future(&script, None, None, None).await {
                Ok(val) => Ok(json!({"value": val.to_json(0).and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null)})),
                Err(e) => Err(RpcError::new(protocol::PAGE_ERROR, e.message().to_string())),
            }
        }
        Cmd::Wait { tab, selector, text, timeout_ms } => {
            let t = resolve_tab(conn, tab)?;
            let a = json!({"selector": selector, "text": text});
            let start = std::time::Instant::now();
            loop {
                if !t.busy() || selector.is_some() || text.is_some() {
                    if let Ok(Value::Bool(true)) = js(&t, &format!("__kb.present({a})")).await {
                        return Ok(json!({"found": true, "ms": start.elapsed().as_millis() as u64, "url": t.url.borrow().clone()}));
                    }
                }
                if start.elapsed() > Duration::from_millis(timeout_ms) {
                    return Err(RpcError::new(protocol::TIMEOUT, "timed out waiting"));
                }
                glib::timeout_future(Duration::from_millis(250)).await;
            }
        }
        Cmd::Downloads => Ok(json!({"downloads": sh.downloads.borrow().iter().filter(|d| d.download.web_view().map(|v| v.network_session().map(|s| !s.is_ephemeral()).unwrap_or(true)).unwrap_or(true)).map(|d| json!({
            "id": d.id, "url": d.url, "file": d.path.borrow().clone(), "name": d.name.borrow().clone(), "state": d.state.get().label(), "progress": d.progress.get()
        })).collect::<Vec<_>>()})),
        Cmd::Download { url } => {
            let u = protocol::url_allowed(&url)?;
            if !u.starts_with("http") {
                return Err(RpcError::new(protocol::BLOCKED_URL, "downloads need an http or https URL"));
            }
            sh.normal.session.download_uri(&u).ok_or_else(|| RpcError::new(protocol::PAGE_ERROR, "the download could not start"))?;
            glib::timeout_future(Duration::from_millis(100)).await;
            let last = sh.downloads.borrow().last().map(|d| json!({"id": d.id, "file": d.path.borrow().clone(), "state": d.state.get().label()}));
            Ok(last.unwrap_or(json!({"started": true})))
        }
    }
}


async fn handle(conn_id: u64, req: protocol::Request) -> String {
    let conn = shared().agents.conns.borrow().get(&conn_id).cloned();
    let Some(conn) = conn else { return protocol::err(&req.id, &RpcError::new(protocol::INVALID_REQUEST, "connection closed")) };
    if let Err(e) = conn.borrow().session.check(&req.cmd) {
        return protocol::err(&req.id, &e);
    }
    let r = run(&conn, req.cmd.clone()).await;
    if conn.borrow().session.grant == Grant::Stopped && !matches!(req.cmd, Cmd::Hello { .. }) {
        return protocol::err(&req.id, &RpcError::new(protocol::STOPPED, "the user stopped agent control of K Browser; do not retry, tell the user"));
    }
    match r {
        Ok(v) => protocol::ok(&req.id, v),
        Err(e) => protocol::err(&req.id, &e),
    }
}

async fn nav(conn: &Rc<RefCell<Conn>>, tab: Option<u64>, what: u8) -> Result<Value, RpcError> {
    let t = resolve_tab(conn, tab)?;
    let v = t.ensure_view();
    let seq = t.nav_seq.get();
    match what {
        0 => {
            if !v.can_go_back() {
                return Err(RpcError::new(protocol::PAGE_ERROR, "there is no page to go back to"));
            }
            v.go_back();
        }
        1 => {
            if !v.can_go_forward() {
                return Err(RpcError::new(protocol::PAGE_ERROR, "there is no page to go forward to"));
            }
            v.go_forward();
        }
        _ => v.reload(),
    }
    settle(&t, seq, 3000).await;
    Ok(json!({"tab": t.id, "url": t.url.borrow().clone(), "title": t.display_title()}))
}
