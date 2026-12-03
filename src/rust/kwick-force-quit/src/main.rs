mod apps;
mod common;
mod dbus;

use apps::*;
use common::*;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const PROG: &str = "kwick-force-quit";
const APP_ID: &str = "kwick-force-quit";
const GUI_LIBS: &[&str] = &["libwayland-client.so", "libxcb.so", "libX11.so"];
const SHELLS: &[&str] = &["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh", "nu"];
const FILES_IDS: &[&str] = &["org.kde.dolphin", "org.gnome.nautilus", "kwick-files", "thunar", "pcmanfm", "pcmanfm-qt", "nemo"];
const FILES_EXES: &[&str] = &["dolphin", "nautilus", "thunar", "pcmanfm", "pcmanfm-qt", "nemo"];
const NOT_RESPONDING: &[&str] = &["Not Responding", "Ne répond pas", "Reagiert nicht", "No responde"];

const KWIN_JS: &str = "(function () {
var out = [], act = workspace.activeWindow, ws = workspace.stackingOrder;
for (var i = 0; i < ws.length; i++) {
  var w = ws[i];
  if (w.deleted || !(w.normalWindow || w.dialog) || w.specialWindow || w.skipTaskbar) continue;
  out.push({pid: w.pid || 0, cls: String(w.resourceClass || \"\"), name: String(w.resourceName || \"\"), desktop: String(w.desktopFileName || \"\"),
    caption: String(w.caption || \"\"), unresponsive: !!w.unresponsive, active: act !== null && w === act});
}
callDBus(%s, \"/org/kwickos/ForceQuit\", \"org.kwickos.ForceQuit\", \"Result\", JSON.stringify(out));
})();
";

fn proc_root() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| env_default("KWICK_PROC", "/proc"))
}

fn wait_secs() -> f64 {
    let v = env_default("KWICK_FORCE_QUIT_WAIT", "3");
    match strip(&v).replace('_', "").parse::<f64>() {
        Ok(f) => f,
        Err(_) => die(PROG, &format!("could not convert string to float: {}", py_repr_str(&v)), 1),
    }
}

fn control_dir() -> String {
    join(&join(&runtime_dir(), "kwick-agents"), "control")
}

fn pidfile() -> String {
    join(&runtime_dir(), "kwick-force-quit.pid")
}

fn me() -> i64 {
    uid() as i64
}

#[derive(Clone, Debug)]
struct Proc {
    pid: i64,
    comm: String,
    state: String,
    ppid: i64,
    start: String,
    uid: i64,
    exe: String,
    argv: Vec<String>,
}

impl Proc {
    fn base(&self) -> &str {
        if !self.exe.is_empty() {
            basename(&self.exe)
        } else if let Some(a) = self.argv.first() {
            basename(a)
        } else {
            &self.comm
        }
    }
    fn token(&self) -> String {
        format!("{}:{}", self.pid, self.start)
    }
}

fn proc_at(root: &str, key: &str, pid: i64) -> Option<Proc> {
    let base = join(root, key);
    let stat = read_strict(&join(&base, "stat"))?;
    if stat.is_empty() || !stat.contains(')') {
        return None;
    }
    let (comm, rest) = proc_start(&stat)?;
    let state = rest.first()?.to_string();
    let ppid = rest.get(1)?.parse::<i64>().ok()?;
    let start = rest.get(19).map(|s| s.to_string()).unwrap_or_else(|| "0".into());
    let mut uid = -1;
    for line in splitlines(&read_strict(&join(&base, "status")).unwrap_or_default()) {
        if line.starts_with("Uid:") {
            uid = split_ws(line).get(1)?.parse::<i64>().ok()?;
            break;
        }
    }
    let exe = std::fs::read_link(join(&base, "exe")).map(|p| p.to_string_lossy().replace(" (deleted)", "")).unwrap_or_default();
    let argv = cmdline_argv(&read_bytes(&join(&base, "cmdline")).unwrap_or_default());
    Some(Proc { pid, comm, state, ppid, start, uid, exe, argv })
}

fn proc_(pid: i64) -> Option<Proc> {
    proc_at(proc_root(), &pid.to_string(), pid)
}

fn all_pids() -> Vec<i64> {
    let Ok(rd) = std::fs::read_dir(proc_root()) else { return Vec::new() };
    let mut v: Vec<i64> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name();
            let s = n.to_str()?;
            if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
                s.parse().ok()
            } else {
                None
            }
        })
        .collect();
    v.sort();
    v
}

fn ancestors(pid: i64) -> HashSet<i64> {
    let mut out = HashSet::new();
    let mut seen = 0;
    let mut p = proc_(pid);
    while let Some(q) = p {
        if q.pid <= 1 || seen >= 64 {
            break;
        }
        out.insert(q.pid);
        p = proc_(q.ppid);
        seen += 1;
    }
    out
}

fn protected(p: &Proc) -> bool {
    if p.pid <= 1 || p.uid != me() {
        return true;
    }
    if ancestors(pid()).contains(&p.pid) {
        return true;
    }
    session_name(&p.comm) || session_name(p.base())
}

fn is_session(p: &Proc) -> bool {
    session_component(&p.comm, p.base(), &p.argv)
}

fn detect_layout() -> String {
    let v = read_strict(&join(&join(&config_dir(), "kwick"), "layout")).unwrap_or_default();
    let v = strip(&v);
    if ["macos", "windows", "linux"].contains(&v) {
        v.to_string()
    } else {
        "macos".into()
    }
}

fn agent_sessions() -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(control_dir()) else { return Vec::new() };
    let mut v: Vec<String> = rd.flatten().map(|e| os_lossy(&e.file_name())).filter(|n| n.ends_with(".json") && !n.starts_with('.')).collect();
    v.sort();
    v
}

fn stop_agents() -> i32 {
    if which("kwick-agents").is_some() {
        run(&["kwick-agents".into(), "control".into(), "stop".into()], 5.0, false);
    }
    for n in agent_sessions() {
        let _ = std::fs::remove_file(join(&control_dir(), &n));
    }
    0
}

#[derive(Clone, Debug, Default)]
struct Win {
    pid: i64,
    keys: Vec<String>,
    #[allow(dead_code)]
    title: String,
    hung: bool,
    scan: bool,
    shell_child: bool,
}

fn not_responding_at(cap: &str) -> Option<usize> {
    let t = rstrip(cap);
    for ph in NOT_RESPONDING {
        let tail = format!("({})", ph);
        if t.ends_with(&tail) {
            let i = t.len() - tail.len();
            return Some(rstrip(&cap[..i]).len());
        }
    }
    None
}

fn strip_not_responding(cap: &str) -> String {
    match not_responding_at(cap) {
        Some(i) => cap[..i].to_string(),
        None => cap.to_string(),
    }
}

fn get_str(o: &Map<String, Value>, k: &str) -> String {
    o.get(k).map(py_str).unwrap_or_default()
}

fn get_or(o: &Map<String, Value>, k: &str) -> String {
    match o.get(k) {
        Some(v) if truthy(v) => py_str(v),
        _ => String::new(),
    }
}

fn parse_kwin(text: &str) -> Option<Vec<Win>> {
    let data = parse_json(text)?;
    let mut out = Vec::new();
    if let Value::Array(a) = data {
        for w in a {
            let Value::Object(w) = w else { continue };
            let cap = get_str(&w, "caption");
            out.push(Win {
                pid: w.get("pid").map(py_int).unwrap_or(0),
                keys: vec![get_str(&w, "desktop"), get_str(&w, "cls"), get_str(&w, "name")],
                title: strip_not_responding(&cap),
                hung: w.get("unresponsive").map_or(false, truthy) || not_responding_at(&cap).is_some(),
                ..Default::default()
            });
        }
    }
    Some(out)
}

fn kwin_windows(timeout: f64) -> Option<Vec<Win>> {
    let mut c = dbus::Conn::session("/org/kwickos/ForceQuit", "org.kwickos.ForceQuit", "Result", Duration::from_secs(2)).ok()?;
    let plugin = format!("kwick_force_quit_{}", pid());
    let (mut f, path) = mkstemp(&runtime_dir(), "kwick-force-quit-", ".js").ok()?;
    let js = KWIN_JS.replace("%s", &format!("\"{}\"", c.unique));
    let ok = f.write_all(js.as_bytes()).is_ok();
    drop(f);
    let mut got = false;
    if ok {
        let two = || Instant::now() + Duration::from_secs(2);
        let r = c.call("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "loadScript", "ss", &[dbus::Arg::Str(&path), dbus::Arg::Str(&plugin)], two());
        if let Some(sid) = r.ok().and_then(|m| m.first_i32()) {
            if sid >= 0 {
                let run = c.call("org.kde.KWin", &format!("/Scripting/Script{}", sid), "org.kde.kwin.Script", "run", "", &[], two());
                if run.is_ok() {
                    c.wait_result(Instant::now() + Duration::from_secs_f64(timeout));
                    got = true;
                }
            }
        }
        let _ = c.call("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", "s", &[dbus::Arg::Str(&plugin)], two());
    }
    let _ = std::fs::remove_file(&path);
    if !got {
        return None;
    }
    parse_kwin(c.results.first()?)
}

fn hypr_windows() -> Option<Vec<Win>> {
    let r = run(&["hyprctl".into(), "clients".into(), "-j".into()], 5.0, false);
    if r.code != 0 {
        return None;
    }
    let data = parse_json(&r.stdout)?;
    let mut out = Vec::new();
    if let Value::Array(a) = data {
        for c in a {
            let Value::Object(c) = c else { continue };
            if !c.get("mapped").map_or(true, truthy) {
                continue;
            }
            out.push(Win {
                pid: c.get("pid").map(py_int).unwrap_or(0),
                keys: vec![get_str(&c, "class"), get_str(&c, "initialClass")],
                title: get_str(&c, "title"),
                ..Default::default()
            });
        }
    }
    Some(out)
}

fn sway_walk(n: &Value, found: &mut Vec<Win>) {
    let Value::Object(n) = n else { return };
    let ty = n.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if n.get("pid").map_or(false, truthy) && (ty == "con" || ty == "floating_con") {
        let props = match n.get("window_properties") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        found.push(Win {
            pid: py_int(&n["pid"]),
            keys: vec![get_or(n, "app_id"), get_or(&props, "class"), get_or(&props, "instance")],
            title: get_or(n, "name"),
            ..Default::default()
        });
    }
    for k in ["nodes", "floating_nodes"] {
        if let Some(Value::Array(a)) = n.get(k) {
            for c in a {
                sway_walk(c, found);
            }
        }
    }
}

fn sway_windows() -> Option<Vec<Win>> {
    let r = run(&["swaymsg".into(), "-t".into(), "get_tree".into(), "-r".into()], 5.0, false);
    if r.code != 0 {
        return None;
    }
    let tree = parse_json(&r.stdout)?;
    let mut found = Vec::new();
    sway_walk(&tree, &mut found);
    Some(found)
}

fn gui_process(p: &Proc) -> bool {
    let Some(maps) = read_strict(&join(proc_root(), &format!("{}/maps", p.pid))) else { return false };
    GUI_LIBS.iter().any(|l| maps.contains(l))
}

fn scan_windows() -> Vec<Win> {
    let me = me();
    let mut procs: HashMap<i64, Proc> = HashMap::new();
    for pid in all_pids() {
        let Some(p) = proc_(pid) else { continue };
        if p.uid != me || p.state == "Z" || is_session(&p) {
            continue;
        }
        procs.insert(pid, p);
    }
    let mut gui: Vec<i64> = procs.iter().filter(|(_, p)| gui_process(p)).map(|(k, _)| *k).collect();
    gui.sort();
    let gset: HashSet<i64> = gui.iter().copied().collect();
    let mut out = Vec::new();
    for pid in gui {
        let p = &procs[&pid];
        let parent = procs.get(&p.ppid);
        if let Some(par) = parent {
            if gset.contains(&p.ppid) && par.base() == p.base() {
                continue;
            }
        }
        out.push(Win {
            pid,
            keys: vec![p.base().to_string(), p.comm.clone()],
            title: String::new(),
            hung: false,
            scan: true,
            shell_child: parent.map_or(false, |x| SHELLS.contains(&x.base())),
        });
    }
    out
}

fn windows(session: &str) -> Vec<Win> {
    let w = match session {
        "kde" => kwin_windows(3.0),
        "hyprland" => hypr_windows(),
        "sway" => sway_windows(),
        _ => None,
    };
    w.unwrap_or_else(scan_windows)
}

fn root_of(p: &Proc, cache: &mut HashMap<i64, Proc>, mine: &HashSet<i64>) -> Proc {
    let mut cur = p.clone();
    for _ in 0..32 {
        let parent = cache.get(&cur.ppid).cloned().or_else(|| proc_(cur.ppid));
        let Some(parent) = parent else { return cur };
        if parent.uid != p.uid || parent.base() != p.base() || mine.contains(&parent.pid) {
            return cur;
        }
        cache.insert(parent.pid, parent.clone());
        cur = parent;
    }
    cur
}

fn desktop_label(layout: &str) -> &'static str {
    match layout {
        "macos" => "Desktop & Dock",
        "windows" => "Desktop & Taskbar",
        _ => "Desktop & Panel",
    }
}

struct Group {
    id: String,
    name: String,
    icon: String,
    procs: Vec<String>,
    hung: bool,
    kind: &'static str,
    relaunch: bool,
}

impl Group {
    fn json(&self) -> Value {
        let pids: Vec<i64> = self.procs.iter().map(|t| t.split(':').next().unwrap_or("0").parse().unwrap_or(0)).collect();
        json!({"id": self.id, "name": self.name, "icon": self.icon, "procs": self.procs, "hung": self.hung, "kind": self.kind,
               "relaunch": self.relaunch, "pids": pids})
    }
}

fn hung_state(s: &str) -> bool {
    s == "D" || s == "T" || s == "t"
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn list_apps(session: Option<&str>, layout: Option<&str>) -> Vec<Group> {
    let session = session.map(String::from).unwrap_or_else(detect_session);
    let layout = layout.map(String::from).unwrap_or_else(detect_layout);
    let apps = Apps::load();
    let mut icons = Icons::new();
    let mut cache: HashMap<i64, Proc> = HashMap::new();
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mine = ancestors(pid());
    let me = me();
    for w in windows(&session) {
        let p = cache.get(&w.pid).cloned().or_else(|| proc_(w.pid));
        let Some(p) = p else { continue };
        if p.pid <= 1 || p.uid != me || mine.contains(&p.pid) {
            continue;
        }
        cache.insert(p.pid, p.clone());
        if is_session(&p) && p.base() != "plasmashell" {
            continue;
        }
        if p.base() == "plasmashell" {
            continue;
        }
        let rootp = root_of(&p, &mut cache, &mine);
        let mut keys: Vec<&str> = w.keys.iter().filter(|k| !k.is_empty()).map(|k| k.as_str()).collect();
        keys.push(rootp.base());
        keys.push(&rootp.comm);
        let entry = apps.find(&keys);
        if w.scan && entry.is_none() && !w.shell_child {
            continue;
        }
        if entry.map_or(false, |e| e.id == APP_ID) {
            continue;
        }
        if w.keys.iter().any(|k| k == APP_ID) {
            continue;
        }
        let k0 = w.keys.first().cloned().unwrap_or_default();
        let gid = match entry {
            Some(e) => e.id.clone(),
            None => if k0.is_empty() { rootp.base().to_string() } else { k0.clone() },
        };
        let gi = match index.get(&gid) {
            Some(i) => *i,
            None => {
                let mut name = match entry {
                    Some(e) => e.name.clone(),
                    None => if k0.is_empty() { rootp.base().to_string() } else { k0.clone() },
                };
                if entry.is_none() && !name.is_empty() && name == lower(&name) {
                    name = capitalize(&name);
                }
                let files = FILES_IDS.contains(&lower(&gid).as_str()) || FILES_EXES.contains(&rootp.base());
                let mut icon = icons.find(entry.and_then(|e| e.icon.as_deref()).unwrap_or(""));
                if icon.is_empty() {
                    icon = icons.find(&if k0.is_empty() { String::new() } else { lower(&k0) });
                }
                groups.push(Group { id: gid.clone(), name, icon, procs: Vec::new(), hung: false, kind: if files { "files" } else { "app" }, relaunch: files });
                index.insert(gid.clone(), groups.len() - 1);
                groups.len() - 1
            }
        };
        let g = &mut groups[gi];
        let tok = rootp.token();
        if !g.procs.contains(&tok) {
            g.procs.push(tok);
        }
        if w.hung || hung_state(&rootp.state) {
            g.hung = true;
        }
    }
    groups.sort_by_cached_key(|g| lower(&g.name));
    if session == "kde" {
        let shells: Vec<Proc> = all_pids().into_iter().filter_map(proc_).filter(|p| p.uid == me && p.base() == "plasmashell").collect();
        if !shells.is_empty() {
            let mut icon = icons.find("user-desktop");
            if icon.is_empty() {
                icon = icons.find("preferences-desktop");
            }
            groups.push(Group {
                id: "plasmashell".into(),
                name: desktop_label(&layout).into(),
                icon,
                procs: shells.iter().map(|p| p.token()).collect(),
                hung: shells.iter().any(|p| hung_state(&p.state)),
                kind: "desktop",
                relaunch: true,
            });
        }
    }
    groups
}

fn valid_token(t: &str) -> Option<(&str, &str)> {
    let (a, b) = t.split_once(':')?;
    let ok = |s: &str, n: usize| !s.is_empty() && s.len() <= n && s.bytes().all(|c| c.is_ascii_digit());
    if ok(a, 10) && ok(b, 20) {
        Some((a, b))
    } else {
        None
    }
}

fn resolve_tokens(tokens: &[String], allow_shell: bool) -> Vec<Proc> {
    let mut out = Vec::new();
    for t in tokens {
        let Some((a, b)) = valid_token(t) else {
            let clean: String = t.chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).take(40).collect();
            die(PROG, &format!("not a process token: {}", clean), 2)
        };
        let n: i64 = a.parse().unwrap_or(-1);
        let Some(p) = proc_at(proc_root(), &n.to_string(), n) else { continue };
        if p.start != b {
            continue;
        }
        if p.base() == "plasmashell" && allow_shell && p.uid == me() {
            out.push(p);
            continue;
        }
        if protected(&p) {
            die(PROG, &format!("refusing to quit process {} ({})", p.pid, p.comm), 3);
        }
        out.push(p);
    }
    out
}

fn alive(p: &Proc) -> bool {
    match proc_(p.pid) {
        Some(q) => q.start == p.start && q.state != "Z" && q.state != "X",
        None => false,
    }
}

fn kill(pid: i64, sig: i32) -> bool {
    unsafe { libc::kill(pid as libc::pid_t, sig) == 0 }
}

fn terminate(procs: &[Proc], wait: f64) -> (Vec<Proc>, usize) {
    for p in procs {
        kill(p.pid, libc::SIGTERM);
        kill(p.pid, libc::SIGCONT);
    }
    let deadline = Instant::now() + Duration::from_secs_f64(wait.max(0.0));
    while Instant::now() < deadline && procs.iter().any(alive) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut killed = 0;
    for p in procs {
        if alive(p) && kill(p.pid, libc::SIGKILL) {
            killed += 1;
        }
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && procs.iter().any(alive) {
        std::thread::sleep(Duration::from_millis(50));
    }
    (procs.iter().filter(|p| alive(p)).cloned().collect(), killed)
}

fn child_env(base: Vec<(OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let mut env = base;
    if env_find(&env, "KWICK_APP_ID").map_or(false, |v| v.as_encoded_bytes() == APP_ID.as_bytes()) {
        for k in ["KWICK_APP_ID", "KWICK_APP_NAME", "KWICK_APP_ICON", "KWICK_APP_QML"] {
            env_del(&mut env, k);
        }
    }
    if let Some(style) = env_find(&env, "KWICK_FORCE_QUIT_STYLE").cloned() {
        env_del(&mut env, "KWICK_FORCE_QUIT_STYLE");
        if style.is_empty() {
            env_del(&mut env, "QT_QUICK_CONTROLS_STYLE");
        } else {
            env_set(&mut env, "QT_QUICK_CONTROLS_STYLE", &style.to_string_lossy());
        }
    }
    env
}

fn spawn_detached(argv: &[String], env: &[(OsString, OsString)]) -> std::io::Result<std::process::Child> {
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..]).env_clear().envs(env.iter().map(|(a, b)| (a, b))).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c.spawn()
}

fn spawn(argv: &[String]) {
    if let Err(e) = spawn_detached(argv, &child_env(env_map())) {
        die(PROG, &py_oserror(&e, Some(&argv[0])), 1);
    }
}

fn cmd_quit(args: &[String]) -> i32 {
    if args.is_empty() {
        die(PROG, "usage: kwick-force-quit quit PID:START...", 2);
    }
    let procs = resolve_tokens(args, false);
    let (left, _) = terminate(&procs, wait_secs());
    if !left.is_empty() {
        die(PROG, &format!("process {} did not quit", left.iter().map(|p| p.pid.to_string()).collect::<Vec<_>>().join(", ")), 1);
    }
    0
}

fn cmd_relaunch(args: &[String]) -> i32 {
    if args.len() < 2 || (args[0] != "files" && args[0] != "desktop") {
        die(PROG, "usage: kwick-force-quit relaunch files|desktop PID:START...", 2);
    }
    let kind = args[0].as_str();
    let procs = resolve_tokens(&args[1..], kind == "desktop");
    if kind == "desktop" && procs.iter().any(|p| p.base() != "plasmashell") {
        die(PROG, "relaunch desktop only restarts plasmashell", 3);
    }
    if kind == "files" && procs.iter().any(|p| !FILES_EXES.contains(&p.base())) {
        die(PROG, "relaunch files only restarts the file manager", 3);
    }
    let (left, _) = terminate(&procs, wait_secs());
    if !left.is_empty() {
        die(PROG, &format!("process {} did not quit", left.iter().map(|p| p.pid.to_string()).collect::<Vec<_>>().join(", ")), 1);
    }
    if kind == "desktop" {
        if which("kstart").is_some() {
            spawn(&["kstart".into(), "plasmashell".into()]);
        } else {
            spawn(&["plasmashell".into()]);
        }
    } else {
        let exe = procs.first().map(|p| p.base().to_string()).unwrap_or_default();
        if !exe.is_empty() && which(&exe).is_some() {
            spawn(&[exe]);
        } else {
            spawn(&["kwick-app".into(), "files".into()]);
        }
    }
    0
}

fn chord_text(chord: &str, layout: &str) -> String {
    if chord.is_empty() {
        return String::new();
    }
    let mac = layout == "macos";
    let name = |p: &str| -> Option<&'static str> {
        Some(match p {
            "Meta" => if mac { "Command" } else if layout == "windows" { "Windows" } else { "Super" },
            "Alt" => if mac { "Option" } else { "Alt" },
            "Ctrl" => if mac { "Control" } else { "Ctrl" },
            "Shift" => "Shift",
            "Esc" => if mac { "Escape" } else { "Esc" },
            _ => return None,
        })
    };
    let order: [&str; 4] = if mac { ["Ctrl", "Alt", "Shift", "Meta"] } else { ["Ctrl", "Meta", "Alt", "Shift"] };
    let parts: Vec<&str> = chord.split('+').collect();
    let (last, head) = parts.split_last().unwrap();
    let mut mods: Vec<&str> = head.iter().copied().filter(|p| name(p).is_some()).collect();
    mods.sort_by_key(|m| order.iter().position(|o| o == m).unwrap_or(9));
    if mac && mods.contains(&"Meta") {
        mods = ["Meta", "Alt", "Ctrl", "Shift"].into_iter().filter(|m| mods.contains(m)).collect();
    }
    mods.push(last);
    mods.iter().map(|p| name(p).unwrap_or(p).to_string()).collect::<Vec<_>>().join(if mac { "-" } else { "+" })
}

fn chord_ok(s: &str) -> bool {
    let n = s.chars().count();
    (1..=40).contains(&n) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+/.,;'[]\\=`-".contains(c))
}

fn hotkey_chord(layout: &str) -> String {
    let data = read_strict(&join(&join(&config_dir(), "kwick"), "keys.json")).and_then(|t| serde_json::from_str::<Value>(&t).ok());
    if let Some(Value::Object(b)) = data.as_ref().and_then(|d| d.get("bindings")) {
        if let Some(v) = b.get("forcequit") {
            if let Some(Value::String(s)) = v.as_array().and_then(|a| a.first()) {
                if chord_ok(s) {
                    return s.clone();
                }
            }
            return String::new();
        }
    }
    if layout == "macos" { "Meta+Alt+Esc".into() } else { String::new() }
}

fn colors() -> Value {
    if let Some(v) = read_strict(&join(&join(&config_dir(), "kwick"), "colors.json")).and_then(|t| parse_json(&t)) {
        if v.get("dark").map_or(false, |d| d.is_object()) && v.is_object() {
            return v;
        }
    }
    let r = run(&["kwick-layout".into(), "colors".into(), "--json".into()], 3.0, false);
    if r.code == 0 {
        if let Some(v) = parse_json(&r.stdout) {
            if v.is_object() {
                return v;
            }
        }
    }
    json!({})
}

fn backend() -> String {
    let p = self_path();
    if p.is_empty() { PROG.to_string() } else { p }
}

fn window_config() -> Value {
    let session = detect_session();
    let layout = detect_layout();
    let appearance = if strip(&read_strict(&join(&join(&config_dir(), "kwick"), "appearance")).unwrap_or_default()) == "light" { "light" } else { "dark" };
    let mut font = String::new();
    let r = run(&["kwick-fonts".into(), "names".into(), layout.clone()], 3.0, false);
    if r.code == 0 && !strip(&r.stdout).is_empty() {
        font = strip(splitlines(&r.stdout).first().copied().unwrap_or("")).to_string();
    }
    json!({"layout": layout, "session": session, "appearance": appearance, "colors": colors(), "font": font,
           "hotkey": chord_text(&hotkey_chord(&layout), &layout), "backend": backend()})
}

fn running_window() -> Option<Proc> {
    let text = read_strict(&pidfile()).unwrap_or_default();
    let text = strip(&text);
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i64 = text.parse().ok()?;
    let p = proc_(n)?;
    if p.uid != me() {
        return None;
    }
    let env = read_bytes(&join(&join(proc_root(), text), "environ")).unwrap_or_default();
    let want = format!("KWICK_APP_ID={}", APP_ID);
    if env.split(|b| *b == 0).any(|e| e == want.as_bytes()) || p.argv.iter().any(|a| a.ends_with("/ForceQuit.qml")) {
        return Some(p);
    }
    None
}

fn has_display() -> bool {
    env_get("WAYLAND_DISPLAY").map_or(false, |v| !v.is_empty()) || env_get("DISPLAY").map_or(false, |v| !v.is_empty())
}

fn open_window() -> i32 {
    if let Some(old) = running_window() {
        kill(old.pid, libc::SIGTERM);
    }
    let data = env_default("KWICK_FORCE_QUIT_DATA", "/usr/share/kwick/force-quit");
    let app = env_default("KWICK_SETTINGS_APP", "/usr/lib/kwick/kwick-settings-app");
    let view = join(&data, "ForceQuit.qml");
    let qml = which("qml6").or_else(|| which("qml"));
    let app_ok = access_x(&app);
    if !std::path::Path::new(&view).exists() || !(qml.is_some() || app_ok) || !has_display() {
        let mut s = String::new();
        for a in list_apps(None, None) {
            let pids = a.procs.iter().map(|t| t.split(':').next().unwrap_or("")).collect::<Vec<_>>().join(",");
            s.push_str(&format!("{:<8} {}{}\n", pids, a.name, if a.hung { "  (Not Responding)" } else { "" }));
        }
        out(&s);
        return 0;
    }
    let mut env = env_map();
    let qstyle = env_find(&env, "QT_QUICK_CONTROLS_STYLE").cloned().unwrap_or_default();
    env_setdefault(&mut env, "KWICK_FORCE_QUIT_STYLE", qstyle);
    env_set(&mut env, "QT_QUICK_CONTROLS_STYLE", "Basic");
    let cfg = dumps(&window_config(), Style::Compact, false);
    let cmd: Vec<String> = if app_ok {
        env_set(&mut env, "KWICK_APP_ID", APP_ID);
        env_set(&mut env, "KWICK_APP_NAME", "Force Quit Applications");
        env_set(&mut env, "KWICK_APP_ICON", APP_ID);
        env_set(&mut env, "KWICK_APP_QML", &view);
        vec![app, "--".into(), cfg]
    } else {
        vec![qml.unwrap(), view, "--".into(), cfg]
    };
    let child = match spawn_detached(&cmd, &env) {
        Ok(c) => c,
        Err(e) => die(PROG, &py_oserror(&e, Some(&cmd[0])), 1),
    };
    let _ = write_atomic(&runtime_dir(), ".kwick-force-quit-", &pidfile(), format!("{}\n", child.id()).as_bytes());
    0
}

fn cmd_hotkey() -> i32 {
    if !agent_sessions().is_empty() {
        return stop_agents();
    }
    open_window()
}

fn usage() {
    out("usage: kwick-force-quit [open]           the Force Quit Applications window
       kwick-force-quit --hotkey         stop AI agent control if an agent controls the computer, otherwise open the window
       kwick-force-quit list [--json]    running apps, one per line
       kwick-force-quit quit PID:START...        SIGTERM, then SIGKILL after a few seconds
       kwick-force-quit relaunch files|desktop PID:START...   quit and start the file manager or plasmashell again\n");
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| os_lossy(&a)).collect();
    let cmd = argv.first().map(|s| s.as_str()).unwrap_or("open");
    let rest = if argv.is_empty() { &argv[..] } else { &argv[1..] };
    let code = match cmd {
        "-h" | "--help" | "help" => {
            usage();
            0
        }
        "--hotkey" => cmd_hotkey(),
        "open" => open_window(),
        "list" => {
            let apps = list_apps(None, None);
            if rest.iter().any(|a| a == "--json") {
                let v = json!({"apps": apps.iter().map(|g| g.json()).collect::<Vec<_>>()});
                out(&(dumps(&v, Style::Compact, false) + "\n"));
            } else {
                let mut s = String::new();
                for a in &apps {
                    s.push_str(&format!("{:<12} {}{}\n", a.procs.join(" "), a.name, if a.hung { "  (Not Responding)" } else { "" }));
                }
                out(&s);
            }
            0
        }
        "quit" => cmd_quit(rest),
        "relaunch" => cmd_relaunch(rest),
        "config" => {
            out(&(dumps(&window_config(), Style::Spaced, false) + "\n"));
            0
        }
        _ => {
            usage();
            2
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_text_follows_the_layout() {
        assert_eq!(chord_text("Meta+Alt+Esc", "macos"), "Command-Option-Escape");
        assert_eq!(chord_text("Ctrl+Alt+Esc", "macos"), "Control-Option-Escape");
        assert_eq!(chord_text("Meta+Alt+Esc", "windows"), "Windows+Alt+Esc");
        assert_eq!(chord_text("Meta+Shift+Q", "linux"), "Super+Shift+Q");
        assert_eq!(chord_text("Shift+Ctrl+Meta+Alt+Meta+K", "macos"), "Command-Option-Control-Shift-K");
        assert_eq!(chord_text("Foo+Shift+Ctrl+X", "linux"), "Ctrl+Shift+X");
        assert_eq!(chord_text("", "macos"), "");
    }

    #[test]
    fn chord_filter() {
        assert!(chord_ok("Meta+Alt+Esc"));
        assert!(!chord_ok("Ctrl+Alt+Del\nExec=x"));
        assert!(!chord_ok(""));
        assert!(!chord_ok(&"a".repeat(41)));
    }

    #[test]
    fn not_responding_suffix() {
        assert!(not_responding_at("Untitled — Kate (Not Responding)").is_some());
        assert_eq!(strip_not_responding("Untitled — Kate (Not Responding)"), "Untitled — Kate");
        assert_eq!(strip_not_responding("Doc  (Ne répond pas) \n"), "Doc");
        assert!(not_responding_at("Not Responding notes.txt — Kate").is_none());
        assert!(not_responding_at("x (Not Responding) y").is_none());
    }

    #[test]
    fn desktop_labels() {
        assert_eq!(desktop_label("macos"), "Desktop & Dock");
        assert_eq!(desktop_label("windows"), "Desktop & Taskbar");
        assert_eq!(desktop_label("linux"), "Desktop & Panel");
    }

    fn e(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|(a, b)| (OsString::from(a), OsString::from(b))).collect()
    }

    fn sorted(mut v: Vec<(OsString, OsString)>) -> Vec<(OsString, OsString)> {
        v.sort();
        v
    }

    #[test]
    fn relaunched_apps_do_not_inherit_the_window_environment() {
        let mut window = e(&[("PATH", "/usr/bin"), ("QT_QUICK_CONTROLS_STYLE", "Basic"), ("KWICK_FORCE_QUIT_STYLE", ""), ("KWICK_APP_ID", "kwick-force-quit"),
                             ("KWICK_APP_NAME", "Force Quit Applications"), ("KWICK_APP_ICON", "kwick-force-quit"), ("KWICK_APP_QML", "/x/ForceQuit.qml")]);
        assert_eq!(child_env(window.clone()), e(&[("PATH", "/usr/bin")]));
        env_set(&mut window, "KWICK_FORCE_QUIT_STYLE", "org.kde.desktop");
        assert_eq!(sorted(child_env(window)), sorted(e(&[("PATH", "/usr/bin"), ("QT_QUICK_CONTROLS_STYLE", "org.kde.desktop")])));
        let other = e(&[("PATH", "/usr/bin"), ("QT_QUICK_CONTROLS_STYLE", "Fusion"), ("KWICK_APP_ID", "kwick-settings")]);
        assert_eq!(child_env(other.clone()), other);
    }

    #[test]
    fn tokens() {
        assert!(valid_token("12:34").is_some());
        for bad in ["12", "-9:1", "1;id:2", "$(id):1", "1:2:3", "", "12345678901:1", "1:"] {
            assert!(valid_token(bad).is_none(), "{}", bad);
        }
    }

    #[test]
    fn kwin_result_parsing() {
        let w = parse_kwin(r#"[{"pid":5,"cls":"kate","name":"kate","desktop":"org.kde.kate","caption":"a.txt — Kate (Not Responding)","unresponsive":false},3,{"pid":null,"caption":null}]"#).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].keys, vec!["org.kde.kate", "kate", "kate"]);
        assert_eq!(w[0].title, "a.txt — Kate");
        assert!(w[0].hung);
        assert_eq!((w[1].pid, w[1].title.as_str(), w[1].keys[0].as_str()), (0, "None", ""));
    }

    #[test]
    fn sway_tree() {
        let t: Value = serde_json::from_str(r#"{"nodes":[{"type":"con","pid":7,"app_id":null,"name":"T","window_properties":{"class":"Foo","instance":"foo"}},{"type":"workspace","floating_nodes":[{"type":"floating_con","pid":8,"app_id":"bar"}]}]}"#).unwrap();
        let mut f = Vec::new();
        sway_walk(&t, &mut f);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].keys, vec!["", "Foo", "foo"]);
        assert_eq!(f[1].keys, vec!["bar", "", ""]);
        assert_eq!(f[1].title, "");
    }
}
