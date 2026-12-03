use crate::common::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::CString;
use std::io;

pub const ITEMS: usize = 50;
pub const SYSTEM_MOUNTS: &[&str] = &["/", "/boot", "/boot/efi", "/efi", "/home", "/usr", "/var", "/opt", "/srv", "/tmp", "/root", "/nix", "/snap"];
pub const FALLBACK_SESSION: &[&str] = &["systemd", "plasmashell", "kwin_wayland", "kwin_x11", "ksmserver", "Xwayland", "Xorg", "gnome-shell", "sddm",
    "dbus-daemon", "pipewire", "wireplumber", "sway", "Hyprland", "gdm", "gdm3", "login", "agetty"];
pub const KINDS: &[(&str, &str)] = &[("exe", "Running program"), ("cwd", "Working folder"), ("root", "Root folder"), ("dir", "Open folder"),
    ("fd", "Open file"), ("map", "Loaded into memory")];

pub fn kind_text(k: &str) -> &'static str {
    KINDS.iter().find(|(a, _)| *a == k).map(|(_, b)| *b).unwrap_or("")
}

pub fn kind_static(k: &str) -> Option<&'static str> {
    KINDS.iter().find(|(a, _)| *a == k).map(|(a, _)| *a)
}

pub fn valid_token(t: &str) -> Option<(&str, &str)> {
    let (a, b) = t.split_once(':')?;
    let ok = |s: &str, n: usize| !s.is_empty() && s.len() <= n && s.bytes().all(|c| c.is_ascii_digit());
    if ok(a, 10) && ok(b, 20) {
        Some((a, b))
    } else {
        None
    }
}

pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && b.len() >= i + 4 &&b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
            let v = (b[i + 1] - b'0') as u32 * 64 + (b[i + 2] - b'0') as u32 * 8 + (b[i + 3] - b'0') as u32;
            out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
            i += 4;
            continue;
        }
        let c = s[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

#[derive(Clone, Debug)]
pub struct Mount {
    pub point: String,
    pub source: String,
}

pub fn mount_table(proc_root: &str) -> Vec<Mount> {
    let text = read_lossy(&join(&join(proc_root, "self"), "mountinfo")).unwrap_or_default();
    let mut out = Vec::new();
    for line in splitlines(&text) {
        let Some((left, right)) = line.split_once(" - ") else { continue };
        let a = split_ws(left);
        let b = split_ws(right);
        if a.len() < 5 || b.len() < 2 {
            continue;
        }
        out.push(Mount { point: unescape(a[4]), source: unescape(b[1]) });
    }
    out
}

pub fn mount_of<'a>(path: &str, mounts: &'a [Mount]) -> Option<&'a Mount> {
    let mut best: Option<&Mount> = None;
    for m in mounts {
        let p = &m.point;
        if path == p || p == "/" || path.starts_with(&format!("{}/", p.trim_end_matches('/'))) {
            if best.map_or(true, |b| p.chars().count() >= b.point.chars().count()) {
                best = Some(m);
            }
        }
    }
    best
}

#[derive(Clone, Debug)]
pub struct Target {
    pub arg: String,
    pub path: String,
    pub name: String,
    pub kind: String,
    pub mount: String,
    pub device: String,
    pub ejectable: bool,
    pub error: String,
    pub roots: Vec<(String, bool)>,
}

impl Target {
    pub fn public(&self) -> Value {
        json!({"arg": self.arg, "path": self.path, "name": self.name, "kind": self.kind, "mount": self.mount, "device": self.device,
               "ejectable": self.ejectable, "error": self.error})
    }
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = ((b[i + 1] as char).to_digit(16), (b[i + 2] as char).to_digit(16)) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn has_scheme(arg: &str) -> bool {
    let b = arg.as_bytes();
    if b.is_empty() || !b[0].is_ascii_alphabetic() {
        return false;
    }
    let mut i = 1;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'+' || b[i] == b'.' || b[i] == b'-') {
        i += 1;
    }
    arg[i..].starts_with("://")
}

pub fn local_path(arg: &str) -> Option<String> {
    if arg.starts_with("file://") {
        let url: String = arg.trim_start_matches(|c: char| (c as u32) <= 0x20).chars().filter(|c| !matches!(c, '\t' | '\r' | '\n')).collect();
        let rest = &url["file:".len()..];
        let (netloc, after) = if let Some(r) = rest.strip_prefix("//") {
            let end = r.find(|c| c == '/' || c == '?' || c == '#').unwrap_or(r.len());
            (&r[..end], &r[end..])
        } else {
            ("", rest)
        };
        let after = after.split('#').next().unwrap_or("");
        let path = after.split('?').next().unwrap_or("");
        if !netloc.is_empty() && netloc != "localhost" {
            return None;
        }
        return Some(pct_decode(path));
    }
    if has_scheme(arg) {
        return None;
    }
    Some(abspath(arg))
}

fn reason(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::EACCES) | Some(libc::EPERM) => "You don’t have permission to look at this item.".into(),
        Some(libc::ENOENT) => "This item no longer exists.".into(),
        Some(code) => {
            let s = strerror(code);
            let s = if s.is_empty() { "This item can’t be checked.".to_string() } else { s };
            format!("{}.", s.trim_end_matches('.'))
        }
        None => format!("{}.", e.to_string().trim_end_matches('.')),
    }
}

fn base_name_of(p: &str) -> String {
    let b = basename(p.trim_end_matches('/'));
    if b.is_empty() { p.to_string() } else { b.to_string() }
}

pub fn resolve_target(arg: &str, proc_root: &str, udisks: &dyn Fn() -> bool) -> Target {
    use std::os::unix::fs::FileTypeExt;
    let path = local_path(arg);
    let shown = match &path {
        Some(p) if !p.is_empty() => p.clone(),
        _ => arg.to_string(),
    };
    let mut t = Target { arg: arg.into(), path: shown.clone(), name: base_name_of(&shown), kind: "file".into(), mount: String::new(),
        device: String::new(), ejectable: false, error: String::new(), roots: Vec::new() };
    let Some(path) = path else {
        t.error = "Only items on this computer can be checked.".into();
        return t;
    };
    let real = realpath(&path);
    t.path = real.clone();
    t.name = base_name_of(&real);
    let st = match std::fs::metadata(&real) {
        Ok(m) => m,
        Err(e) => {
            t.error = reason(&e);
            return t;
        }
    };
    let mounts = mount_table(proc_root);
    if st.file_type().is_block_device() {
        let points: Vec<&str> = mounts.iter().filter(|m| m.source == real).map(|m| m.point.as_str()).collect();
        t.kind = "device".into();
        t.device = real.clone();
        t.mount = points.first().map(|s| s.to_string()).unwrap_or_default();
        t.roots = vec![(real.clone(), false)];
        t.roots.extend(points.iter().map(|p| (p.to_string(), true)));
    } else if st.is_dir() {
        t.kind = "folder".into();
        t.roots = vec![(real.clone(), true)];
        match mount_of(&real, &mounts) {
            Some(m) if m.point == real && m.source.starts_with("/dev/") => {
                t.kind = "drive".into();
                t.device = m.source.clone();
                t.mount = real.clone();
            }
            Some(m) => t.mount = m.point.clone(),
            None => {}
        }
    } else {
        t.roots = vec![(real.clone(), false)];
        t.mount = mount_of(&real, &mounts).map(|m| m.point.clone()).unwrap_or_default();
    }
    if (t.kind == "drive" || t.kind == "device") && !t.device.is_empty() {
        let sys = mounts.iter().any(|m| m.source == t.device && SYSTEM_MOUNTS.contains(&m.point.as_str()));
        t.ejectable = !sys && udisks();
    }
    t
}

pub fn roots_of(targets: &[Target]) -> Vec<(String, bool)> {
    targets.iter().flat_map(|t| t.roots.iter().cloned()).collect()
}

pub fn under(path: &str, roots: &[(String, bool)]) -> bool {
    under_bytes(path.as_bytes(), roots)
}

pub fn under_bytes(path: &[u8], roots: &[(String, bool)]) -> bool {
    for (r, is_dir) in roots {
        let r = r.as_bytes();
        if path == r {
            return true;
        }
        if *is_dir && (r == b"/" || (path.len() > r.len() && path.starts_with(r) && path[r.len()] == b'/')) {
            return true;
        }
    }
    false
}

pub fn root_for<'a>(path: &str, roots: &'a [(String, bool)]) -> Option<&'a str> {
    let mut best: Option<&str> = None;
    for (r, is_dir) in roots {
        if path == r || (*is_dir && (r == "/" || path.starts_with(&format!("{}/", r)))) {
            if best.map_or(true, |b| r.chars().count() > b.chars().count()) {
                best = Some(r);
            }
        }
    }
    best
}

pub fn label(path: &str, roots: &[(String, bool)]) -> String {
    let Some(r) = root_for(path, roots) else { return path.to_string() };
    if r == "/" {
        return path.to_string();
    }
    if path == r {
        let b = basename(r);
        return if b.is_empty() { r.to_string() } else { b.to_string() };
    }
    let d = dirname(r);
    let d = normpath(&d);
    if d == "/" {
        return normpath(&path[1..]);
    }
    let rest = &path[d.len()..];
    normpath(rest.trim_start_matches('/'))
}

fn clean_link(s: &[u8]) -> (&[u8], bool) {
    match s.strip_suffix(b" (deleted)") {
        Some(p) => (p, true),
        None => (s, false),
    }
}

pub fn clean_link_str(s: &str) -> (&str, bool) {
    match s.strip_suffix(" (deleted)") {
        Some(p) => (p, true),
        None => (s, false),
    }
}

pub fn pids(proc_root: &str) -> Vec<i64> {
    let Ok(rd) = std::fs::read_dir(proc_root) else { return Vec::new() };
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

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: String,
    pub kinds: Vec<&'static str>,
    pub deleted: bool,
}

#[derive(Clone, Debug)]
pub struct P {
    pub pid: i64,
    pub ppid: i64,
    pub start: String,
    pub state: String,
    pub uid: i64,
    pub comm: String,
    pub exe: String,
    pub argv: Vec<String>,
    pub base: String,
    pub token: String,
    pub kernel: bool,
    pub items: Vec<Item>,
}

impl P {
    pub fn json(&self) -> Value {
        let items: Vec<Value> = self.items.iter().map(|i| json!({"path": i.path, "kinds": i.kinds, "deleted": i.deleted})).collect();
        json!({"pid": self.pid, "ppid": self.ppid, "start": self.start, "state": self.state, "uid": self.uid, "comm": self.comm,
               "exe": self.exe, "argv": self.argv, "base": self.base, "token": self.token, "kernel": self.kernel, "items": items})
    }

    pub fn from_json(v: &Value) -> Option<P> {
        let o = v.as_object()?;
        let token = o.get("token")?.as_str()?;
        valid_token(token)?;
        let items = o.get("items")?.as_array()?;
        let argv = o.get("argv")?.as_array()?;
        let int = |k: &str| -> Option<i64> {
            match o.get(k)? {
                Value::Number(n) => n.as_i64(),
                Value::Bool(b) => Some(*b as i64),
                _ => None,
            }
        };
        let s = |k: &str| -> Option<String> { o.get(k)?.as_str().map(String::from) };
        let mut its = Vec::new();
        for it in items {
            let Some(io) = it.as_object() else { continue };
            let Some(path) = io.get("path").and_then(|p| p.as_str()) else { continue };
            let kinds = io.get("kinds").and_then(|k| k.as_array()).map(|a| a.iter().filter_map(|k| k.as_str().and_then(kind_static)).collect()).unwrap_or_default();
            its.push(Item { path: path.into(), kinds, deleted: io.get("deleted").map_or(false, truthy) });
        }
        Some(P {
            pid: int("pid")?,
            ppid: int("ppid")?,
            uid: int("uid")?,
            comm: s("comm")?,
            base: s("base")?,
            start: s("start")?,
            state: o.get("state").map(py_str).unwrap_or_default(),
            exe: o.get("exe").map(py_str).unwrap_or_default(),
            argv: argv.iter().map(py_str).collect(),
            token: token.into(),
            kernel: o.get("kernel").map_or(false, truthy),
            items: its,
        })
    }
}

struct Fd(i32);

impl Drop for Fd {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

fn cstr(s: &str) -> Option<CString> {
    CString::new(s).ok()
}

fn open_at(dir: i32, name: &[u8], flags: i32) -> io::Result<Fd> {
    let mut b = [0u8; 64];
    b[..name.len()].copy_from_slice(name);
    let fd = unsafe { libc::openat(dir, b.as_ptr() as *const libc::c_char, flags | libc::O_CLOEXEC) };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(Fd(fd))
    }
}

fn read_fd(fd: &Fd, buf: &mut Vec<u8>) -> io::Result<()> {
    buf.clear();
    loop {
        if buf.capacity() - buf.len() < 4096 {
            buf.reserve(buf.capacity().max(8192));
        }
        let spare = buf.capacity() - buf.len();
        let n = unsafe { libc::read(fd.0, buf.as_mut_ptr().add(buf.len()) as *mut libc::c_void, spare) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if n == 0 {
            return Ok(());
        }
        unsafe { buf.set_len(buf.len() + n as usize) };
    }
}

fn read_at(dir: i32, name: &[u8], buf: &mut Vec<u8>) -> io::Result<()> {
    let fd = open_at(dir, name, libc::O_RDONLY)?;
    read_fd(&fd, buf)
}

fn readlink_at(dir: i32, name: *const libc::c_char, buf: &mut Vec<u8>) -> io::Result<()> {
    if buf.capacity() < 4096 {
        buf.reserve(4096);
    }
    loop {
        let cap = buf.capacity();
        let n = unsafe { libc::readlinkat(dir, name, buf.as_mut_ptr() as *mut libc::c_char, cap) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        if (n as usize) < cap {
            unsafe { buf.set_len(n as usize) };
            return Ok(());
        }
        buf.reserve(cap * 2);
    }
}

fn readlink_name(dir: i32, name: &[u8], buf: &mut Vec<u8>) -> io::Result<()> {
    let mut b = [0u8; 64];
    b[..name.len()].copy_from_slice(name);
    readlink_at(dir, b.as_ptr() as *const libc::c_char, buf)
}

fn denied(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(libc::EACCES) | Some(libc::EPERM))
}

#[derive(Default)]
pub struct Scratch {
    a: Vec<u8>,
    b: Vec<u8>,
}

pub struct ProcDir(Fd);

pub fn open_proc(proc_root: &str, pid: i64) -> Option<ProcDir> {
    let c = cstr(&join(proc_root, &pid.to_string()))?;
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if fd < 0 {
        None
    } else {
        Some(ProcDir(Fd(fd)))
    }
}

pub fn proc_info_at(d: &ProcDir, pid: i64, sc: &mut Scratch) -> Option<P> {
    read_at(d.0 .0, b"stat", &mut sc.a).ok()?;
    let st = String::from_utf8_lossy(&sc.a);
    if st.is_empty() || !st.contains('(') || !st.contains(')') {
        return None;
    }
    let (comm, rest) = proc_start(&st)?;
    if rest.len() < 2 {
        return None;
    }
    let ppid: i64 = rest[1].parse().ok()?;
    let state = rest[0].to_string();
    let start = rest.get(19).map(|s| s.to_string()).unwrap_or_else(|| "0".into());
    let mut uid = -1;
    if read_at(d.0 .0, b"status", &mut sc.a).is_ok() {
        let s = String::from_utf8_lossy(&sc.a);
        for line in splitlines(&s) {
            if line.starts_with("Uid:") {
                if let Some(v) = split_ws(line).get(1).and_then(|v| v.parse::<i64>().ok()) {
                    uid = v;
                }
                break;
            }
        }
    }
    let exe = match readlink_name(d.0 .0, b"exe", &mut sc.a) {
        Ok(()) => {
            let s = String::from_utf8_lossy(&sc.a).into_owned();
            clean_link_str(&s).0.to_string()
        }
        Err(_) => String::new(),
    };
    let argv = match read_at(d.0 .0, b"cmdline", &mut sc.a) {
        Ok(()) => cmdline_argv(&sc.a),
        Err(_) => Vec::new(),
    };
    let base = if !exe.is_empty() {
        basename(&exe).to_string()
    } else if let Some(a) = argv.first() {
        basename(a).to_string()
    } else {
        comm.clone()
    };
    let token = format!("{}:{}", pid, start);
    Some(P { pid, ppid, start, state, uid, comm, exe, argv, base, token, kernel: pid == 2 || ppid == 2, items: Vec::new() })
}

pub fn proc_info(pid: i64, proc_root: &str) -> Option<P> {
    let d = open_proc(proc_root, pid)?;
    proc_info_at(&d, pid, &mut Scratch::default())
}

pub struct Found {
    items: Vec<Item>,
    index: HashMap<Vec<u8>, usize>,
}

impl Found {
    fn add(&mut self, raw: &[u8], kind: &'static str, roots: &[(String, bool)], fd: Option<(i32, *const libc::c_char)>) {
        let (path, deleted) = clean_link(raw);
        if !path.starts_with(b"/") || !under_bytes(path, roots) {
            return;
        }
        let mut kind = kind;
        if kind == "fd" {
            if let Some((dir, name)) = fd {
                let mut st: libc::stat = unsafe { std::mem::zeroed() };
                if unsafe { libc::fstatat(dir, name, &mut st, 0) } == 0 && st.st_mode & libc::S_IFMT == libc::S_IFDIR {
                    kind = "dir";
                }
            }
        }
        let i = match self.index.get(path) {
            Some(i) => *i,
            None => {
                self.items.push(Item { path: String::from_utf8_lossy(path).into_owned(), kinds: Vec::new(), deleted });
                self.index.insert(path.to_vec(), self.items.len() - 1);
                self.items.len() - 1
            }
        };
        let e = &mut self.items[i];
        if !e.kinds.contains(&kind) {
            e.kinds.push(kind);
        }
    }
}

#[cfg(test)]
thread_local! {
    pub static DENY_FD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn holdings_at(d: &ProcDir, roots: &[(String, bool)], needles: &[String], sc: &mut Scratch) -> (Vec<Item>, bool) {
    let dfd = d.0 .0;
    let mut found = Found { items: Vec::new(), index: HashMap::new() };
    let mut deny = false;
    for name in [&b"exe"[..], b"cwd", b"root"] {
        match readlink_name(dfd, name, &mut sc.a) {
            Ok(()) => {
                let k = match name {
                    b"exe" => "exe",
                    b"cwd" => "cwd",
                    _ => "root",
                };
                let raw = std::mem::take(&mut sc.a);
                found.add(&raw, k, roots, None);
                sc.a = raw;
            }
            Err(e) => {
                if denied(&e) {
                    deny = true;
                }
            }
        }
    }
    #[cfg(test)]
    let fake_deny = DENY_FD.with(|c| c.get());
    #[cfg(not(test))]
    let fake_deny = false;
    let fdd = if fake_deny { Err(io::Error::from_raw_os_error(libc::EACCES)) } else { open_at(dfd, b"fd", libc::O_RDONLY | libc::O_DIRECTORY) };
    match fdd {
        Ok(fdd) => {
            let dup = unsafe { libc::dup(fdd.0) };
            if dup >= 0 {
                let dirp = unsafe { libc::fdopendir(dup) };
                if dirp.is_null() {
                    unsafe { libc::close(dup) };
                } else {
                    loop {
                        let ent = unsafe { libc::readdir(dirp) };
                        if ent.is_null() {
                            break;
                        }
                        let name = unsafe { (*ent).d_name.as_ptr() };
                        let nb = unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes();
                        if nb == b"." || nb == b".." {
                            continue;
                        }
                        if readlink_at(fdd.0, name, &mut sc.a).is_err() {
                            continue;
                        }
                        if sc.a.first() == Some(&b'/') {
                            found.add(&sc.a, "fd", roots, Some((fdd.0, name)));
                        }
                    }
                    unsafe { libc::closedir(dirp) };
                }
            }
        }
        Err(e) => {
            if denied(&e) {
                deny = true;
            }
        }
    }
    if read_at(dfd, b"maps", &mut sc.b).is_ok() && !sc.b.is_empty() {
        let maps = &sc.b;
        if needles.iter().any(|n| memchr::memmem::find(maps, n.as_bytes()).is_some()) {
            for line in maps.split(|c| *c == b'\n') {
                let mut rest = line;
                let mut ok = true;
                for _ in 0..5 {
                    let s = rest.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(rest.len());
                    rest = &rest[s..];
                    let e = rest.iter().position(|c| c.is_ascii_whitespace()).unwrap_or(rest.len());
                    if e == 0 {
                        ok = false;
                        break;
                    }
                    rest = &rest[e..];
                }
                if !ok {
                    continue;
                }
                let s = rest.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(rest.len());
                let rest = &rest[s..];
                if rest.first() == Some(&b'/') {
                    found.add(rest, "map", roots, None);
                }
            }
        }
    }
    let mut items = found.items;
    items.sort_by(|a, b| a.path.cmp(&b.path));
    (items, deny)
}

pub fn scan(targets: &[Target], proc_root: &str, skip: &std::collections::HashSet<i64>, me: i64) -> (Vec<P>, i64) {
    let roots = roots_of(targets);
    if roots.is_empty() {
        return (Vec::new(), 0);
    }
    let needles: Vec<String> = roots.iter().map(|r| r.0.clone()).collect();
    let mut found = Vec::new();
    let mut hidden = 0;
    let mut sc = Scratch::default();
    for pid in pids(proc_root) {
        if skip.contains(&pid) {
            continue;
        }
        let Some(d) = open_proc(proc_root, pid) else { continue };
        let Some(mut p) = proc_info_at(&d, pid, &mut sc) else { continue };
        if p.state == "Z" || p.state == "X" || p.kernel {
            continue;
        }
        let (items, deny) = holdings_at(&d, &roots, &needles, &mut sc);
        if deny && p.uid != me {
            hidden += 1;
        }
        if !items.is_empty() {
            p.items = items;
            found.push(p);
        }
    }
    (found, hidden)
}

pub fn kernel_holders(targets: &[Target], proc_root: &str, sys_root: &str) -> Vec<Value> {
    let roots = roots_of(targets);
    let mut out = Vec::new();
    let mut seen: Vec<(&str, String)> = Vec::new();
    for m in mount_table(proc_root) {
        let p = &m.point;
        for (r, d) in &roots {
            if *d && r != "/" && p != r && p.starts_with(&format!("{}/", r)) && !seen.contains(&("mount", p.clone())) {
                seen.push(("mount", p.clone()));
                out.push(json!({"kind": "mount", "name": "Another drive is mounted inside", "path": p, "label": label(p, &roots),
                                "detail": "Eject it first", "device": m.source}));
            }
        }
    }
    let block = join(sys_root, "block");
    let mut names: Vec<String> = match std::fs::read_dir(&block) {
        Ok(rd) => rd.flatten().map(|e| os_lossy(&e.file_name())).filter(|n| n.starts_with("loop")).collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    for n in names {
        let backing = read_lossy(&join(&join(&join(&block, &n), "loop"), "backing_file")).unwrap_or_default();
        let backing = strip(&backing);
        if backing.is_empty() {
            continue;
        }
        let path = clean_link_str(backing).0.to_string();
        if under(&path, &roots) && !seen.contains(&("loop", path.clone())) {
            seen.push(("loop", path.clone()));
            out.push(json!({"kind": "loop", "name": format!("Disk image attached as /dev/{}", n), "path": path, "label": label(&path, &roots),
                            "detail": "Detach it in Disks first", "device": format!("/dev/{}", n)}));
        }
    }
    out
}

pub fn alive(token: &str, proc_root: &str) -> bool {
    let Some((a, b)) = valid_token(token) else { return false };
    let Ok(pid) = a.parse::<i64>() else { return false };
    match proc_info(pid, proc_root) {
        Some(p) => p.start == b && p.state != "Z" && p.state != "X",
        None => false,
    }
}

pub fn friendly(err: &str, name: &str) -> String {
    let text = strip(err);
    let low = lower(text);
    if low.contains("busy") {
        return format!("Something is still using “{}”. Check as administrator to see system processes.", name);
    }
    if low.contains("not authorized") || low.contains("dismissed") {
        return format!("Ejecting “{}” wasn’t allowed.", name);
    }
    let mut line: String = if text.is_empty() { String::new() } else { splitlines(text).last().copied().unwrap_or("").to_string() };
    if let Some(r) = line.strip_prefix("Error ") {
        let n = r.bytes().take_while(|c| c.is_ascii_lowercase()).count();
        if n >= 4 && r[..n].ends_with("ing") && r[n..].starts_with(' ') {
            let after = &r[n + 1..];
            if let Some(c) = after.find(':') {
                if c >= 1 && after[c + 1..].starts_with(' ') {
                    line = after[c + 2..].to_string();
                }
            }
        }
    }
    if let Some(r) = line.strip_prefix("GDBus.Error:") {
        let n: usize = r.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.').map(|c| c.len_utf8()).sum();
        if n >= 1 && r[n..].starts_with(": ") {
            line = r[n + 2..].to_string();
        }
    }
    let s = if line.is_empty() { format!("“{}” couldn’t be ejected.", name) } else { line };
    chars_prefix(&s, 240)
}
