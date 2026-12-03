#[path = "../../kwick-force-quit/src/apps.rs"]
mod apps;
#[path = "../../kwick-force-quit/src/common.rs"]
mod common;
mod scan;
#[cfg(test)]
mod tests;

use apps::{session_component, Apps, Icons};
use common::*;
use scan::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

const PROG: &str = "kwick-whats-using";
const APP_ID: &str = "kwick-whats-using";
const HELPER: &str = "/usr/bin/kwick-whats-using";
const REFRESH: f64 = 2.0;
const TICK: f64 = 0.1;
const OPS: &[&str] = &["end", "kill", "endall", "admin", "eject", "refresh"];

fn proc_root() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| env_default("KWICK_PROC", "/proc"))
}

fn sys_root() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| env_default("KWICK_SYS", "/sys"))
}

fn force_quit_path() -> String {
    env_default("KWICK_FORCE_QUIT", "/usr/bin/kwick-force-quit")
}

fn wait_secs() -> f64 {
    static W: OnceLock<f64> = OnceLock::new();
    *W.get_or_init(|| {
        let v = env_default("KWICK_WHATS_USING_WAIT", "3");
        match strip(&v).replace('_', "").parse::<f64>() {
            Ok(f) => f,
            Err(_) => die(PROG, &format!("could not convert string to float: {}", py_repr_str(&v)), 1),
        }
    })
}

fn self_exe() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(self_path)
}

fn me() -> i64 {
    uid() as i64
}

fn has_udisks() -> bool {
    which("udisksctl").is_some()
}

fn resolve(arg: &str) -> Target {
    resolve_target(arg, proc_root(), &has_udisks)
}

fn user_name(uid: i64) -> String {
    thread_local! {
        static USERS: RefCell<HashMap<i64, String>> = RefCell::new(HashMap::new());
    }
    USERS.with(|u| u.borrow_mut().entry(uid).or_insert_with(|| user_name_of(uid)).clone())
}

fn force_quit_present() -> bool {
    std::fs::metadata(force_quit_path()).map(|m| m.is_file()).unwrap_or(false)
}

pub struct Namer {
    proc_root: String,
    fq: bool,
    apps: Option<Apps>,
    icons: Option<Box<dyn FnMut(&str) -> String>>,
    cache: HashMap<String, Option<usize>>,
    icon_cache: HashMap<String, String>,
}

impl Namer {
    pub fn new(proc_root: &str, names: bool) -> Namer {
        let fq = force_quit_present();
        let (apps, icons) = if fq && names {
            let mut ic = Icons::new();
            (Some(Apps::load()), Some(Box::new(move |n: &str| ic.find(n)) as Box<dyn FnMut(&str) -> String>))
        } else {
            (None, None)
        };
        Namer::with(proc_root, fq, apps, icons)
    }

    pub fn with(proc_root: &str, fq: bool, apps: Option<Apps>, icons: Option<Box<dyn FnMut(&str) -> String>>) -> Namer {
        Namer { proc_root: proc_root.into(), fq, apps, icons, cache: HashMap::new(), icon_cache: HashMap::new() }
    }

    fn session(&self, p: &P) -> bool {
        if self.fq {
            return session_component(&p.comm, &p.base, &p.argv);
        }
        FALLBACK_SESSION.contains(&p.comm.as_str()) || FALLBACK_SESSION.contains(&p.base.as_str())
    }

    fn protected(&self, p: &P) -> bool {
        p.pid <= 1 || p.kernel || self.session(p)
    }

    fn find(&self, base: &str, comm: &str) -> Option<usize> {
        self.apps.as_ref()?.find_idx(&[base, comm])
    }

    fn entry(&mut self, p: &P) -> Option<usize> {
        self.apps.as_ref()?;
        if let Some(h) = self.cache.get(&p.token) {
            return *h;
        }
        let mut hit = self.find(&p.base, &p.comm);
        let mut cur = p.clone();
        let mut steps = 0;
        while hit.is_none() && steps < 8 && !self.session(&cur) {
            let parent = proc_info(cur.ppid, &self.proc_root);
            let Some(parent) = parent else { break };
            if parent.pid <= 1 || parent.uid != p.uid || self.session(&parent) {
                break;
            }
            hit = self.find(&parent.base, &parent.comm);
            cur = parent;
            steps += 1;
        }
        self.cache.insert(p.token.clone(), hit);
        hit
    }

    fn icon(&mut self, idx: usize) -> String {
        let name = self.apps.as_ref().and_then(|a| a.entries[idx].icon.clone()).unwrap_or_default();
        if name.is_empty() {
            return String::new();
        }
        let Some(f) = self.icons.as_mut() else { return String::new() };
        if let Some(v) = self.icon_cache.get(&name) {
            return v.clone();
        }
        let v = f(&name);
        self.icon_cache.insert(name, v.clone());
        v
    }
}

#[derive(Clone, Debug)]
pub struct OutItem {
    pub path: String,
    pub label: String,
    pub kinds: Vec<&'static str>,
    pub text: String,
    pub deleted: bool,
}

#[derive(Clone, Debug)]
pub struct GProc {
    pub token: String,
    pub pid: i64,
    pub name: String,
    pub cmd: String,
    pub user: String,
    pub mine: bool,
    pub protected: bool,
    pub items: Vec<OutItem>,
    pub more: usize,
}

#[derive(Clone, Debug)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub uid: i64,
    pub user: String,
    pub mine: bool,
    pub system: bool,
    pub procs: Vec<GProc>,
    pub protected: bool,
    pub tokens: Vec<String>,
    pub pids: Vec<i64>,
}

impl Group {
    pub fn json(&self) -> Value {
        let procs: Vec<Value> = self
            .procs
            .iter()
            .map(|x| {
                let items: Vec<Value> = x
                    .items
                    .iter()
                    .map(|i| json!({"path": i.path, "label": i.label, "kinds": i.kinds, "text": i.text, "deleted": i.deleted}))
                    .collect();
                json!({"token": x.token, "pid": x.pid, "name": x.name, "cmd": x.cmd, "user": x.user, "mine": x.mine,
                       "protected": x.protected, "items": items, "more": x.more})
            })
            .collect();
        json!({"id": self.id, "name": self.name, "icon": self.icon, "uid": self.uid, "user": self.user, "mine": self.mine,
               "system": self.system, "procs": procs, "protected": self.protected, "tokens": self.tokens, "pids": self.pids})
    }
}

pub fn items_out(items: &[Item], roots: &[(String, bool)]) -> (Vec<OutItem>, usize) {
    let mut out = Vec::new();
    for it in items.iter().take(ITEMS) {
        let mut kinds: Vec<&'static str> = KINDS.iter().map(|(k, _)| *k).filter(|k| it.kinds.contains(k)).collect();
        if kinds.contains(&"exe") && kinds.contains(&"map") {
            kinds.retain(|k| *k != "map");
        }
        let mut text = String::new();
        for (i, k) in kinds.iter().enumerate() {
            if i == 0 {
                text.push_str(kind_text(k));
            } else {
                text.push_str(", ");
                text.push_str(&lower(kind_text(k)));
            }
        }
        if it.deleted {
            text.push_str(" (deleted)");
        }
        out.push(OutItem { path: it.path.clone(), label: label(&it.path, roots), kinds, text, deleted: it.deleted });
    }
    (out, items.len().saturating_sub(ITEMS))
}

pub fn build_groups(procs: &[P], targets: &[Target], me: i64, namer: &mut Namer) -> Vec<Group> {
    let roots = roots_of(targets);
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for p in procs {
        let entry = namer.entry(p);
        let uid = p.uid;
        let key = match entry {
            Some(i) => namer.apps.as_ref().unwrap().entries[i].id.clone(),
            None => format!("cmd:{}", p.base),
        };
        let gid = format!("{}@{}", key, uid);
        let gi = match index.get(&gid) {
            Some(i) => *i,
            None => {
                let name = match entry {
                    Some(i) => namer.apps.as_ref().unwrap().entries[i].name.clone(),
                    None => if p.comm.is_empty() { p.base.clone() } else { p.comm.clone() },
                };
                let icon = match entry {
                    Some(i) => namer.icon(i),
                    None => String::new(),
                };
                groups.push(Group { id: gid.clone(), name, icon, uid, user: user_name(uid), mine: uid == me, system: uid != me && uid < 1000,
                    procs: Vec::new(), protected: false, tokens: Vec::new(), pids: Vec::new() });
                index.insert(gid, groups.len() - 1);
                groups.len() - 1
            }
        };
        let prot = namer.protected(p);
        let (items, more) = items_out(&p.items, &roots);
        let g = &mut groups[gi];
        g.procs.push(GProc { token: p.token.clone(), pid: p.pid, name: p.comm.clone(), cmd: chars_prefix(&p.argv.join(" "), 300),
            user: g.user.clone(), mine: uid == me, protected: prot, items, more });
    }
    for g in groups.iter_mut() {
        g.procs.sort_by_key(|x| x.pid);
        g.protected = g.procs.iter().all(|x| x.protected);
        g.tokens = g.procs.iter().filter(|x| !x.protected).map(|x| x.token.clone()).collect();
        g.pids = g.procs.iter().map(|x| x.pid).collect();
    }
    groups.sort_by_cached_key(|g| (!g.mine, g.protected, lower(&g.name), g.uid));
    groups
}

fn send(pid: i64, sig: i32) -> bool {
    if unsafe { libc::kill(pid as libc::pid_t, sig) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

struct Ending {
    state: &'static str,
    deadline: f64,
}

struct Helper {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
    buf: Vec<u8>,
}

struct Job {
    child: Option<Child>,
    argv: Vec<String>,
    timeout: f64,
    deadline: f64,
    out: Vec<u8>,
    err: Vec<u8>,
    failed: Option<String>,
}

impl Job {
    fn start(argv: Vec<String>, timeout: f64) -> Job {
        let mut c = Command::new(&argv[0]);
        c.args(&argv[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let (child, failed) = match c.spawn() {
            Ok(ch) => {
                for fd in [ch.stdout.as_ref().map(|s| s.as_raw_fd()), ch.stderr.as_ref().map(|s| s.as_raw_fd())].into_iter().flatten() {
                    unsafe {
                        let fl = libc::fcntl(fd, libc::F_GETFL);
                        libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
                    }
                }
                (Some(ch), None)
            }
            Err(e) => (None, Some(py_oserror(&e, Some(&argv[0])))),
        };
        Job { child, argv, timeout, deadline: monotonic() + timeout, out: Vec::new(), err: Vec::new(), failed }
    }

    fn poll(&mut self) -> Option<(i32, String)> {
        if let Some(e) = self.failed.take() {
            return Some((127, e));
        }
        let ch = self.child.as_mut()?;
        if let Some(s) = ch.stdout.as_mut() {
            drain(s, &mut self.out);
        }
        if let Some(s) = ch.stderr.as_mut() {
            drain(s, &mut self.err);
        }
        match ch.try_wait() {
            Ok(Some(st)) => {
                if let Some(s) = ch.stdout.as_mut() {
                    drain(s, &mut self.out);
                }
                if let Some(s) = ch.stderr.as_mut() {
                    drain(s, &mut self.err);
                }
                Some((exit_code(st), lossy(std::mem::take(&mut self.err))))
            }
            Ok(None) if monotonic() >= self.deadline => {
                let _ = ch.kill();
                let _ = ch.wait();
                Some((127, format!("Command '{}' timed out after {} seconds", py_repr_list(&self.argv), py_num(self.timeout))))
            }
            Ok(None) => None,
            Err(e) => Some((127, e.to_string())),
        }
    }
}

enum Stage {
    Unmount,
    UnmountAsk,
    PowerOff,
}

struct Eject {
    dev: String,
    name: String,
    stage: Stage,
    job: Job,
}

pub struct Session {
    pub targets: Vec<Target>,
    state_path: String,
    dir: String,
    pub skip: HashSet<i64>,
    proc_root: String,
    me: i64,
    namer: Option<Namer>,
    admin_state: &'static str,
    admin_message: String,
    admin_procs: Vec<P>,
    helper: Option<Helper>,
    ending: Vec<(String, Ending)>,
    eject: (&'static str, String),
    eject_job: Option<Eject>,
    pub groups: Vec<Group>,
    kernel: Vec<Value>,
    hidden: i64,
    current: Vec<GProc>,
    scanned: bool,
    last: f64,
    dirty: bool,
    serial: u64,
}

impl Session {
    pub fn new(targets: Vec<Target>, state_path: &str, proc_root: &str, namer: Option<Namer>) -> Session {
        Session {
            targets,
            state_path: state_path.into(),
            dir: if state_path.is_empty() { String::new() } else { dirname(state_path) },
            skip: HashSet::new(),
            proc_root: proc_root.into(),
            me: me(),
            namer,
            admin_state: "off",
            admin_message: String::new(),
            admin_procs: Vec::new(),
            helper: None,
            ending: Vec::new(),
            eject: ("", String::new()),
            eject_job: None,
            groups: Vec::new(),
            kernel: Vec::new(),
            hidden: 0,
            current: Vec::new(),
            scanned: false,
            last: 0.0,
            dirty: true,
            serial: 0,
        }
    }

    fn snapshot(&self) -> Value {
        let mut ending = serde_json::Map::new();
        for (k, v) in &self.ending {
            ending.insert(k.clone(), json!(v.state));
        }
        json!({"targets": self.targets.iter().map(|t| t.public()).collect::<Vec<_>>(),
               "groups": self.groups.iter().map(|g| g.json()).collect::<Vec<_>>(),
               "kernel": self.kernel, "hidden": self.hidden, "admin": self.admin_state, "adminMessage": self.admin_message,
               "canAdmin": self.me != 0 && which("pkexec").is_some(), "ending": ending,
               "eject": {"state": self.eject.0, "message": self.eject.1}, "scanned": self.scanned, "serial": self.serial})
    }

    pub fn write(&mut self) {
        self.serial += 1;
        if self.state_path.is_empty() {
            return;
        }
        let data = dumps(&self.snapshot(), Style::Compact, false);
        let _ = write_atomic(&self.dir, ".tmp-", &self.state_path, data.as_bytes());
    }

    fn skip_pids(&self) -> HashSet<i64> {
        let mut s = self.skip.clone();
        s.insert(pid());
        if let Some(h) = &self.helper {
            s.insert(h.child.id() as i64);
        }
        s
    }

    fn rescan(&mut self) {
        if self.namer.is_none() {
            self.namer = Some(Namer::new(&self.proc_root, true));
        }
        let skip = self.skip_pids();
        let (mut procs, hidden) = scan(&self.targets, &self.proc_root, &skip, self.me);
        let admin_on = self.admin_state == "on";
        let mut have: HashSet<String> = procs.iter().map(|p| p.token.clone()).collect();
        for p in &self.admin_procs {
            if !have.contains(&p.token) && !skip.contains(&p.pid) && alive(&p.token, &self.proc_root) {
                procs.push(p.clone());
                have.insert(p.token.clone());
            }
        }
        self.groups = build_groups(&procs, &self.targets, self.me, self.namer.as_mut().unwrap());
        self.kernel = kernel_holders(&self.targets, &self.proc_root, sys_root());
        self.hidden = if admin_on { 0 } else { hidden };
        self.current = self.groups.iter().flat_map(|g| g.procs.iter().cloned()).collect();
        let cur: HashSet<&str> = self.current.iter().map(|x| x.token.as_str()).collect();
        self.ending.retain(|(k, _)| cur.contains(k.as_str()));
        self.scanned = true;
        self.last = monotonic();
    }

    pub fn tick(&mut self) {
        if self.poll_helper() {
            self.dirty = true;
        }
        if self.poll_eject() {
            self.dirty = true;
        }
        if self.requests() {
            self.dirty = true;
        }
        if self.check_ending() {
            self.dirty = true;
        }
        if self.dirty || monotonic() - self.last >= REFRESH {
            self.dirty = false;
            self.rescan();
            self.write();
        }
    }

    fn requests(&mut self) -> bool {
        if self.dir.is_empty() {
            return false;
        }
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return false };
        let mut names: Vec<String> = rd.flatten().map(|e| os_lossy(&e.file_name())).filter(|n| n.starts_with("req-") && n.ends_with(".json")).collect();
        names.sort();
        for n in &names {
            let path = join(&self.dir, n);
            let text = read_lossy(&path);
            let _ = std::fs::remove_file(&path);
            let Some(Value::Object(req)) = text.as_deref().and_then(parse_json) else { continue };
            let op = req.get("op").map(py_str).unwrap_or_default();
            let tokens: Vec<String> = match req.get("tokens") {
                Some(Value::Array(a)) => a.iter().filter_map(|t| t.as_str()).filter(|t| valid_token(t).is_some()).map(String::from).collect(),
                _ => Vec::new(),
            };
            self.handle(&op, tokens);
        }
        !names.is_empty()
    }

    fn find_current(&self, token: &str) -> Option<&GProc> {
        self.current.iter().find(|x| x.token == token)
    }

    fn endable(&self, token: &str) -> Option<GProc> {
        let x = self.find_current(token)?;
        if x.protected {
            return None;
        }
        if x.mine || self.admin_state == "on" {
            return Some(x.clone());
        }
        None
    }

    fn set_ending(&mut self, token: &str, state: &'static str, deadline: f64) {
        match self.ending.iter_mut().find(|(k, _)| k == token) {
            Some(e) => e.1 = Ending { state, deadline },
            None => self.ending.push((token.to_string(), Ending { state, deadline })),
        }
    }

    pub fn handle(&mut self, op: &str, tokens: Vec<String>) {
        let now = monotonic();
        let (op, tokens) = if op == "endall" {
            ("end", self.current.iter().filter(|x| self.endable(&x.token).is_some()).map(|x| x.token.clone()).collect())
        } else {
            (op, tokens)
        };
        if op == "end" || op == "kill" {
            let mut mine = Vec::new();
            let mut others = Vec::new();
            for t in &tokens {
                let Some(x) = self.endable(t) else { continue };
                if x.mine {
                    mine.push(x)
                } else {
                    others.push(x)
                }
            }
            let sig = if op == "end" { libc::SIGTERM } else { libc::SIGKILL };
            let dl = now + if op == "end" { wait_secs() } else { 2.0 };
            let busy = if op == "end" { "ending" } else { "killing" };
            for x in &mine {
                let ok = send(x.pid, sig);
                if op == "end" {
                    send(x.pid, libc::SIGCONT);
                }
                self.set_ending(&x.token, if ok { busy } else { "failed" }, dl);
            }
            if !others.is_empty() {
                let msg = json!({"op": op, "tokens": others.iter().map(|x| x.token.clone()).collect::<Vec<_>>()});
                if self.to_helper(&msg) {
                    for x in &others {
                        self.set_ending(&x.token, busy, dl);
                    }
                } else {
                    for x in &others {
                        self.set_ending(&x.token, "failed", now);
                    }
                }
            }
        } else if op == "admin" {
            self.start_admin();
        } else if op == "eject" {
            self.start_eject();
        }
    }

    fn check_ending(&mut self) -> bool {
        let mut changed = false;
        let now = monotonic();
        let pr = self.proc_root.clone();
        self.ending.retain_mut(|(tok, e)| {
            if !alive(tok, &pr) {
                changed = true;
                return false;
            }
            if (e.state == "ending" || e.state == "killing") && now >= e.deadline {
                e.state = if e.state == "ending" { "stuck" } else { "failed" };
                changed = true;
            }
            true
        });
        changed
    }

    fn start_admin(&mut self) {
        if self.helper.is_some() || self.me == 0 {
            return;
        }
        if which("pkexec").is_none() {
            self.admin_state = "failed";
            self.admin_message = "Administrator access isn’t available (pkexec is missing).".into();
            return;
        }
        let exe = if access_x(HELPER) { HELPER.to_string() } else { self_exe().to_string() };
        let mut argv = vec!["pkexec".to_string(), exe, "watch".into(), "--".into()];
        argv.extend(self.targets.iter().filter(|t| t.error.is_empty()).map(|t| t.path.clone()));
        let r = Command::new(&argv[0]).args(&argv[1..]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
        match r {
            Ok(mut child) => {
                let stdin = child.stdin.take();
                let stdout = child.stdout.take().unwrap();
                unsafe {
                    let fd = stdout.as_raw_fd();
                    let fl = libc::fcntl(fd, libc::F_GETFL);
                    libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
                }
                self.helper = Some(Helper { child, stdin, stdout, buf: Vec::new() });
                self.admin_state = "starting";
                self.admin_message.clear();
                self.admin_procs.clear();
            }
            Err(e) => {
                self.admin_state = "failed";
                self.admin_message = py_oserror(&e, Some(&argv[0]));
            }
        }
    }

    fn poll_helper(&mut self) -> bool {
        let Some(h) = self.helper.as_mut() else { return false };
        let eof = drain(&mut h.stdout, &mut h.buf);
        let mut lines = Vec::new();
        while let Some(i) = h.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = h.buf.drain(..=i).collect();
            lines.push(lossy(line));
        }
        if eof && !h.buf.is_empty() {
            lines.push(lossy(std::mem::take(&mut h.buf)));
        }
        let mut changed = false;
        for line in lines {
            let Some(Value::Object(msg)) = parse_json(&line) else { continue };
            match msg.get("type").and_then(|t| t.as_str()) {
                Some("scan") => {
                    self.admin_state = "on";
                    self.admin_message.clear();
                    self.admin_procs = match msg.get("procs") {
                        Some(Value::Array(a)) => a.iter().filter_map(P::from_json).collect(),
                        _ => Vec::new(),
                    };
                }
                Some("sent") => {
                    if let Some(Value::Array(a)) = msg.get("failed") {
                        for t in a.iter().filter_map(|t| t.as_str()) {
                            if let Some(e) = self.ending.iter_mut().find(|(k, _)| k == t) {
                                e.1.state = "failed";
                            }
                        }
                    }
                }
                _ => {}
            }
            changed = true;
        }
        if eof {
            let mut h = self.helper.take().unwrap();
            drop(h.stdin.take());
            let code = h.child.wait().map(exit_code).unwrap_or(-1);
            let failed = self.admin_state == "starting";
            self.admin_state = if failed { "failed" } else { "off" };
            self.admin_procs.clear();
            self.admin_message = if failed && (code == 126 || code == 127) { "Administrator access wasn’t granted.".into() } else { String::new() };
            changed = true;
        }
        changed
    }

    fn to_helper(&mut self, msg: &Value) -> bool {
        let Some(h) = self.helper.as_mut() else { return false };
        let Some(stdin) = h.stdin.as_mut() else { return false };
        let line = dumps(msg, Style::Spaced, true) + "\n";
        stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush()).is_ok()
    }

    fn start_eject(&mut self) {
        if self.eject.0 == "working" {
            return;
        }
        let Some(t) = self.targets.iter().find(|t| t.ejectable) else { return };
        let (dev, name) = (t.device.clone(), t.name.clone());
        self.eject = ("working", String::new());
        let mounted = mount_table(&self.proc_root).iter().any(|m| m.source == dev);
        let (stage, job) = if mounted {
            (Stage::Unmount, Job::start(vec!["udisksctl".into(), "unmount".into(), "--no-user-interaction".into(), "-b".into(), dev.clone()], 60.0))
        } else {
            (Stage::PowerOff, Job::start(vec!["udisksctl".into(), "power-off".into(), "--no-user-interaction".into(), "-b".into(), dev.clone()], 60.0))
        };
        self.eject_job = Some(Eject { dev, name, stage, job });
    }

    fn poll_eject(&mut self) -> bool {
        let Some(ej) = self.eject_job.as_mut() else { return false };
        let Some((code, err)) = ej.job.poll() else { return false };
        match ej.stage {
            Stage::Unmount if code != 0 && lower(&err).contains("not authorized") => {
                ej.stage = Stage::UnmountAsk;
                ej.job = Job::start(vec!["udisksctl".into(), "unmount".into(), "-b".into(), ej.dev.clone()], 120.0);
                false
            }
            Stage::Unmount | Stage::UnmountAsk => {
                if code != 0 {
                    self.eject = ("failed", friendly(&err, &ej.name));
                    self.eject_job = None;
                    return true;
                }
                ej.stage = Stage::PowerOff;
                ej.job = Job::start(vec!["udisksctl".into(), "power-off".into(), "--no-user-interaction".into(), "-b".into(), ej.dev.clone()], 60.0);
                false
            }
            Stage::PowerOff => {
                let msg = if code == 0 {
                    format!("“{}” was ejected. You can unplug it now.", ej.name)
                } else {
                    format!("“{}” was unmounted. You can unplug it once its light stops blinking.", ej.name)
                };
                self.eject = ("done", msg);
                self.eject_job = None;
                true
            }
        }
    }

    pub fn close(&mut self) {
        if let Some(h) = self.helper.as_mut() {
            drop(h.stdin.take());
        }
    }
}

fn emit(obj: &Value) -> bool {
    let line = dumps(obj, Style::Compact, false) + "\n";
    let mut o = std::io::stdout().lock();
    o.write_all(line.as_bytes()).and_then(|_| o.flush()).is_ok()
}

fn watch(args: &[String]) -> i32 {
    let targets: Vec<Target> = args.iter().map(|a| resolve(a)).collect();
    let namer = Namer::new(proc_root(), false);
    let mut latest: HashMap<String, P> = HashMap::new();
    let mut last = 0.0;
    let mut buf: Vec<u8> = Vec::new();
    let mut stop = false;
    let mut eof = false;
    let skip: HashSet<i64> = [pid(), ppid()].into_iter().collect();
    let stdin = std::io::stdin();
    let mut sin = stdin.lock();
    while !stop {
        let mut handled = false;
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let Some(Value::Object(msg)) = parse_json(&lossy(line)) else { continue };
            let op = match msg.get("op").and_then(|o| o.as_str()) {
                Some(o @ ("end" | "kill")) => o.to_string(),
                _ => continue,
            };
            let mut ok: Vec<Value> = Vec::new();
            let mut bad: Vec<Value> = Vec::new();
            let toks = match msg.get("tokens") {
                Some(Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            };
            for t in toks {
                let p = t.as_str().and_then(|s| latest.get(s));
                let Some(p) = p else {
                    bad.push(t);
                    continue;
                };
                if namer.protected(p) || !alive(t.as_str().unwrap(), proc_root()) {
                    bad.push(t);
                    continue;
                }
                let sent = send(p.pid, if op == "end" { libc::SIGTERM } else { libc::SIGKILL });
                if op == "end" {
                    send(p.pid, libc::SIGCONT);
                }
                if sent {
                    ok.push(t)
                } else {
                    bad.push(t)
                }
            }
            if !emit(&json!({"type": "sent", "op": op, "tokens": ok, "failed": bad})) {
                stop = true;
            }
            handled = true;
        }
        if eof || stop {
            break;
        }
        if handled || monotonic() - last >= REFRESH {
            let (procs, _) = scan(&targets, proc_root(), &skip, me());
            latest = procs.iter().map(|p| (p.token.clone(), p.clone())).collect();
            if !emit(&json!({"type": "scan", "procs": procs.iter().map(|p| p.json()).collect::<Vec<_>>()})) {
                break;
            }
            last = monotonic();
        }
        let mut fds = [libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 }];
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 1, (TICK * 1000.0) as i32) };
        if n > 0 && fds[0].revents != 0 {
            let mut chunk = [0u8; 65536];
            match sin.read(&mut chunk) {
                Ok(0) => eof = true,
                Ok(k) => buf.extend_from_slice(&chunk[..k]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => eof = true,
            }
        }
    }
    0
}

pub fn report(targets: &[Target], proc_root: &str, namer: &mut Namer) -> (Value, Vec<Group>, Vec<Value>, i64) {
    let skip: HashSet<i64> = [pid()].into_iter().collect();
    let (procs, hidden) = scan(targets, proc_root, &skip, me());
    let groups = build_groups(&procs, targets, me(), namer);
    let kernel = kernel_holders(targets, proc_root, sys_root());
    let v = json!({"targets": targets.iter().map(|t| t.public()).collect::<Vec<_>>(), "groups": groups.iter().map(|g| g.json()).collect::<Vec<_>>(),
                   "kernel": kernel, "hidden": hidden});
    (v, groups, kernel, hidden)
}

fn pad(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n >= w {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(w - n))
    }
}

fn print_table(targets: &[Target], as_json: bool) -> i32 {
    let mut namer = Namer::new(proc_root(), true);
    let (r, groups, kernel, hidden) = report(targets, proc_root(), &mut namer);
    let used = !groups.is_empty() || !kernel.is_empty();
    let errors: Vec<&Target> = targets.iter().filter(|t| !t.error.is_empty()).collect();
    if as_json {
        out(&(dumps(&r, Style::Indent(1), false) + "\n"));
        return if !errors.is_empty() && errors.len() == targets.len() { 2 } else if used { 1 } else { 0 };
    }
    let mut s = String::new();
    for t in &errors {
        s.push_str(&format!("{}: {}\n", t.path, t.error));
    }
    let good: Vec<&Target> = targets.iter().filter(|t| t.error.is_empty()).collect();
    if good.is_empty() {
        out(&s);
        return 2;
    }
    if !used {
        s.push_str(&format!("Nothing is using {}.\n", good.iter().map(|t| t.path.as_str()).collect::<Vec<_>>().join(", ")));
    } else {
        let mut rows: Vec<[String; 4]> = vec![["PID".into(), "USER".into(), "APP".into(), "USING".into()]];
        for g in &groups {
            for x in &g.procs {
                let mut name = if x.name == g.name || g.id.starts_with("cmd:") { g.name.clone() } else { format!("{} ({})", g.name, x.name) };
                if x.protected {
                    name.push_str(" [desktop]");
                }
                for (i, it) in x.items.iter().enumerate() {
                    rows.push([
                        if i == 0 { x.pid.to_string() } else { String::new() },
                        if i == 0 { x.user.clone() } else { String::new() },
                        if i == 0 { name.clone() } else { String::new() },
                        format!("{}  {}", it.label, lower(&it.text)),
                    ]);
                }
                if x.more > 0 {
                    rows.push([String::new(), String::new(), String::new(), format!("and {} more", x.more)]);
                }
            }
        }
        for k in &kernel {
            rows.push(["-".into(), "kernel".into(), k["name"].as_str().unwrap_or("").into(), k["label"].as_str().unwrap_or("").into()]);
        }
        let widths: Vec<usize> = (0..3).map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0)).collect();
        for row in &rows {
            let line = format!("{}  {}  {}  {}", pad(&row[0], widths[0]), pad(&row[1], widths[1]), pad(&row[2], widths[2]), row[3]);
            s.push_str(rstrip(&line));
            s.push('\n');
        }
    }
    if hidden != 0 && euid() != 0 {
        s.push_str(&format!("{} process{} of other users or the system could not be checked; run with sudo to include them.\n", hidden,
                            if hidden == 1 { "" } else { "es" }));
    }
    out(&s);
    if used { 1 } else { 0 }
}

fn detect_layout() -> String {
    let v = read_lossy(&join(&join(&config_dir(), "kwick"), "layout")).unwrap_or_default();
    let v = strip(&v);
    if ["macos", "windows", "linux"].contains(&v) {
        v.to_string()
    } else {
        "macos".into()
    }
}

fn colors() -> Value {
    if let Some(v) = read_lossy(&join(&join(&config_dir(), "kwick"), "colors.json")).and_then(|t| parse_json(&t)) {
        if v.is_object() && v.get("dark").map_or(false, |d| d.is_object()) {
            return v;
        }
    }
    let r = run(&["kwick-layout".into(), "colors".into(), "--json".into()], 3.0, true);
    if r.code == 0 {
        if let Some(v) = parse_json(&r.stdout) {
            if v.is_object() {
                return v;
            }
        }
    }
    json!({})
}

fn window_config() -> Value {
    let layout = detect_layout();
    let appearance = if strip(&read_lossy(&join(&join(&config_dir(), "kwick"), "appearance")).unwrap_or_default()) == "light" { "light" } else { "dark" };
    let (mut font, mut mono) = (String::new(), String::new());
    let r = run(&["kwick-fonts".into(), "names".into(), layout.clone()], 3.0, true);
    if r.code == 0 {
        let lines: Vec<&str> = splitlines(&r.stdout).into_iter().map(strip).filter(|l| !l.is_empty()).collect();
        font = lines.first().map(|s| s.to_string()).unwrap_or_default();
        mono = lines.get(1).map(|s| s.to_string()).unwrap_or_default();
    }
    let b = self_exe();
    json!({"layout": layout, "appearance": appearance, "colors": colors(), "font": font, "mono": mono,
           "backend": if b.is_empty() { PROG } else { b }})
}

fn has_display() -> bool {
    env_get("WAYLAND_DISPLAY").map_or(false, |v| !v.is_empty()) || env_get("DISPLAY").map_or(false, |v| !v.is_empty())
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_sigint(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

fn open_window(args: &[String]) -> i32 {
    self_exe();
    let _ = std::env::set_current_dir("/");
    let targets: Vec<Target> = args.iter().map(|a| resolve(a)).collect();
    let data = env_default("KWICK_WHATS_USING_DATA", "/usr/share/kwick/whats-using");
    let app = env_default("KWICK_SETTINGS_APP", "/usr/lib/kwick/kwick-settings-app");
    let view = join(&data, "WhatsUsing.qml");
    let qml = which("qml6").or_else(|| which("qml"));
    let app_ok = access_x(&app);
    if !std::path::Path::new(&view).exists() || !(qml.is_some() || app_ok) || !has_display() {
        return print_table(&targets, false);
    }
    let base = join(&runtime_dir(), "kwick-whats-using");
    let made = {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&base)
    };
    let state_dir = match made.and_then(|_| mkdtemp(&base, "job-")) {
        Ok(d) => d,
        Err(e) => die(PROG, &format!("cannot create a state directory: {}", py_oserror(&e, None)), 1),
    };
    let state = join(&state_dir, "state.json");
    let mut session = Session::new(targets.clone(), &state, proc_root(), None);
    session.write();
    let mut cfg = window_config();
    if let Value::Object(m) = &mut cfg {
        m.insert("state".into(), json!(state));
        m.insert("targets".into(), json!(targets.iter().map(|t| t.public()).collect::<Vec<_>>()));
    }
    let mut env = env_map();
    let qstyle = env_find(&env, "QT_QUICK_CONTROLS_STYLE").cloned().unwrap_or_default();
    env_setdefault(&mut env, "KWICK_WHATS_USING_STYLE", qstyle);
    env_set(&mut env, "QT_QUICK_CONTROLS_STYLE", "Basic");
    env_set(&mut env, "QML_XHR_ALLOW_FILE_READ", "1");
    let payload = dumps(&cfg, Style::Compact, false);
    let cmd: Vec<String> = if app_ok {
        env_set(&mut env, "KWICK_APP_ID", APP_ID);
        env_set(&mut env, "KWICK_APP_NAME", "What’s Using This?");
        env_set(&mut env, "KWICK_APP_ICON", APP_ID);
        env_set(&mut env, "KWICK_APP_QML", &view);
        vec![app, "--".into(), payload]
    } else {
        vec![qml.unwrap(), view, "--".into(), payload]
    };
    let spawned = Command::new(&cmd[0])
        .args(&cmd[1..])
        .env_clear()
        .envs(env.iter().map(|(a, b)| (a, b)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let mut win = match spawned {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&state_dir);
            die(PROG, &format!("cannot open the window: {}", py_oserror(&e, Some(&cmd[0]))), 1)
        }
    };
    session.skip.insert(win.id() as i64);
    unsafe { libc::signal(libc::SIGINT, on_sigint as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    loop {
        if INTERRUPTED.load(Ordering::SeqCst) {
            let _ = unsafe { libc::kill(win.id() as libc::pid_t, libc::SIGTERM) };
            break;
        }
        match win.try_wait() {
            Ok(None) => {}
            _ => break,
        }
        session.tick();
        if INTERRUPTED.load(Ordering::SeqCst) {
            continue;
        }
        std::thread::sleep(Duration::from_secs_f64(TICK));
    }
    session.close();
    let _ = std::fs::remove_dir_all(&state_dir);
    0
}

fn cmd_request(args: &[String]) -> i32 {
    if args.len() < 2 || !OPS.contains(&args[1].as_str()) {
        die(PROG, &format!("usage: kwick-whats-using request STATE {} [PID:START...]", OPS.join("|")), 2);
    }
    let d = dirname(&abspath(&args[0]));
    if !std::path::Path::new(&d).is_dir() {
        die(PROG, "no such window", 1);
    }
    let toks: Vec<&String> = args[2..].iter().filter(|t| valid_token(t).is_some()).collect();
    let req = json!({"op": args[1], "tokens": toks});
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dest = join(&d, &format!("req-{:020}-{}.json", ns, pid()));
    if let Err(e) = write_atomic(&d, ".tmp-", &dest, dumps(&req, Style::Spaced, true).as_bytes()) {
        die(PROG, &format!("cannot send the request: {}", py_oserror(&e, None)), 1);
    }
    0
}

fn usage() {
    out("usage: kwick-whats-using [--json] [--] PATH...   which processes have PATH open (files, working folders, loaded
                                                 files, and for a folder or drive anything inside it); exits 1 if
                                                 something uses it, 0 if nothing does
       kwick-whats-using open [--] PATH...       the What's Using This? window (prints the table without a display)\n");
}

fn split_paths(args: &[String]) -> &[String] {
    if args.first().map(|s| s.as_str()) == Some("--") {
        &args[1..]
    } else {
        args
    }
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| os_lossy(&a)).collect();
    let cmd = argv.first().map(|s| s.as_str()).unwrap_or("");
    let code = if argv.is_empty() || ["-h", "--help", "help"].contains(&cmd) {
        usage();
        if argv.is_empty() { 2 } else { 0 }
    } else if cmd == "open" {
        let paths = split_paths(&argv[1..]);
        if paths.is_empty() {
            usage();
            2
        } else {
            open_window(paths)
        }
    } else if cmd == "watch" {
        watch(split_paths(&argv[1..]))
    } else if cmd == "request" {
        cmd_request(&argv[1..])
    } else if cmd == "config" {
        out(&(dumps(&window_config(), Style::Spaced, false) + "\n"));
        0
    } else {
        let as_json = cmd == "--json";
        let paths = split_paths(if as_json { &argv[1..] } else { &argv[..] });
        if paths.is_empty() {
            usage();
            2
        } else {
            let targets: Vec<Target> = paths.iter().map(|a| resolve(a)).collect();
            print_table(&targets, as_json)
        }
    };
    std::process::exit(code);
}
