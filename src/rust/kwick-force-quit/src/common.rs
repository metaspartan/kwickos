#![allow(dead_code)]

use serde_json::Value;
use std::ffi::{CString, OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub fn env_get(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

pub fn env_or(name: &str, default: &str) -> String {
    match env_get(name) {
        Some(v) if !v.is_empty() => v,
        _ => default.to_string(),
    }
}

pub fn env_default(name: &str, default: &str) -> String {
    env_get(name).unwrap_or_else(|| default.to_string())
}

pub fn home() -> String {
    let h = match env_get("HOME") {
        Some(h) => h,
        None => match user_home(uid()) {
            Some(h) => h,
            None => return "~".to_string(),
        },
    };
    let t = h.trim_end_matches('/');
    if t.is_empty() {
        "/".to_string()
    } else {
        t.to_string()
    }
}

pub fn config_dir() -> String {
    match env_get("XDG_CONFIG_HOME") {
        Some(v) if !v.is_empty() => v,
        _ => join(&home(), ".config"),
    }
}

pub fn data_home() -> String {
    match env_get("XDG_DATA_HOME") {
        Some(v) if !v.is_empty() => v,
        _ => join(&join(&home(), ".local"), "share"),
    }
}

pub fn tempdir() -> String {
    for k in ["TMPDIR", "TEMP", "TMP"] {
        if let Some(v) = env_get(k) {
            if !v.is_empty() && Path::new(&v).is_dir() {
                return abspath(&v);
            }
        }
    }
    for d in ["/tmp", "/var/tmp", "/usr/tmp"] {
        if Path::new(d).is_dir() {
            return d.to_string();
        }
    }
    cwd()
}

pub fn runtime_dir() -> String {
    match env_get("XDG_RUNTIME_DIR") {
        Some(v) if !v.is_empty() => v,
        _ => tempdir(),
    }
}

pub fn uid() -> u32 {
    unsafe { libc::getuid() }
}

pub fn euid() -> u32 {
    unsafe { libc::geteuid() }
}

pub fn pid() -> i64 {
    std::process::id() as i64
}

pub fn ppid() -> i64 {
    unsafe { libc::getppid() as i64 }
}

fn passwd_field(uid: u32, name: bool) -> Option<String> {
    let mut buf = vec![0u8; 4096];
    loop {
        let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
        let mut res: *mut libc::passwd = std::ptr::null_mut();
        let rc = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr() as *mut libc::c_char, buf.len(), &mut res) };
        if rc == libc::ERANGE && buf.len() < 1 << 20 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        if rc != 0 || res.is_null() {
            return None;
        }
        let p = if name { pw.pw_name } else { pw.pw_dir };
        if p.is_null() {
            return None;
        }
        let s = unsafe { std::ffi::CStr::from_ptr(p) };
        return Some(String::from_utf8_lossy(s.to_bytes()).into_owned());
    }
}

pub fn user_name_of(uid: i64) -> String {
    if (0..=u32::MAX as i64 - 1).contains(&uid) {
        if let Some(n) = passwd_field(uid as u32, true) {
            return n;
        }
    }
    uid.to_string()
}

pub fn user_home(uid: u32) -> Option<String> {
    passwd_field(uid, false)
}

pub fn cwd() -> String {
    std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "/".to_string())
}

pub fn read_bytes(path: &str) -> Option<Vec<u8>> {
    std::fs::read(path).ok()
}

pub fn read_strict(path: &str) -> Option<String> {
    String::from_utf8(read_bytes(path)?).ok()
}

pub fn read_lossy(path: &str) -> Option<String> {
    read_bytes(path).map(|b| lossy(b))
}

pub fn lossy(b: Vec<u8>) -> String {
    match String::from_utf8(b) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}

pub fn os_lossy(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

pub fn split_ws(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|x| !x.is_empty()).collect()
}

pub fn split_ws_max(s: &str, max: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s.trim_start_matches(is_space);
    while !rest.is_empty() {
        if out.len() == max {
            out.push(rest);
            break;
        }
        match rest.find(is_space) {
            Some(i) => {
                out.push(&rest[..i]);
                rest = rest[i..].trim_start_matches(is_space);
            }
            None => {
                out.push(rest);
                break;
            }
        }
    }
    out
}

fn line_break(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if line_break(c) {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' {
                if let Some(&(_, '\n')) = it.peek() {
                    it.next();
                    end += 1;
                }
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

pub fn basename(p: &str) -> &str {
    match p.rfind('/') {
        Some(i) => &p[i + 1..],
        None => p,
    }
}

pub fn dirname(p: &str) -> String {
    let head = match p.rfind('/') {
        Some(i) => &p[..i + 1],
        None => "",
    };
    if !head.is_empty() && head.chars().any(|c| c != '/') {
        head.trim_end_matches('/').to_string()
    } else {
        head.to_string()
    }
}

pub fn join(a: &str, b: &str) -> String {
    if b.starts_with('/') || a.is_empty() {
        return b.to_string();
    }
    if a.ends_with('/') {
        format!("{}{}", a, b)
    } else {
        format!("{}/{}", a, b)
    }
}

pub fn normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let initial = if path.starts_with('/') {
        if path.starts_with("//") && !path.starts_with("///") {
            2
        } else {
            1
        }
    } else {
        0
    };
    let mut comps: Vec<&str> = Vec::new();
    for c in path.split('/') {
        if c.is_empty() || c == "." {
            continue;
        }
        if c != ".." || (initial == 0 && comps.is_empty()) || comps.last() == Some(&"..") {
            comps.push(c);
        } else if !comps.is_empty() {
            comps.pop();
        }
    }
    let s = "/".repeat(initial) + &comps.join("/");
    if s.is_empty() {
        ".".to_string()
    } else {
        s
    }
}

pub fn abspath(p: &str) -> String {
    if p.starts_with('/') {
        normpath(p)
    } else {
        normpath(&join(&cwd(), p))
    }
}

fn lstat_mode(p: &str) -> io::Result<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(p).map(|m| m.mode())
}

pub fn realpath(filename: &str) -> String {
    let mut rest: Vec<Option<String>> = filename.split('/').rev().map(|s| Some(s.to_string())).collect();
    let mut part_count = rest.len();
    let mut path = if filename.starts_with('/') { "/".to_string() } else { cwd() };
    let mut seen: std::collections::HashMap<String, Option<String>> = std::collections::HashMap::new();
    while part_count > 0 {
        let name = match rest.pop() {
            Some(n) => n,
            None => break,
        };
        let name = match name {
            None => {
                if let Some(Some(k)) = rest.pop() {
                    seen.insert(k, Some(path.clone()));
                }
                continue;
            }
            Some(n) => n,
        };
        part_count -= 1;
        if name.is_empty() || name == "." {
            continue;
        }
        if name == ".." {
            let i = path.rfind('/').unwrap_or(0);
            path = path[..i].to_string();
            if path.is_empty() {
                path = "/".to_string();
            }
            continue;
        }
        let newpath = if path == "/" { format!("/{}", name) } else { format!("{}/{}", path, name) };
        let target = match lstat_mode(&newpath) {
            Ok(m) if m & libc::S_IFMT != libc::S_IFLNK => {
                path = newpath;
                continue;
            }
            Ok(_) => {
                if let Some(v) = seen.get(&newpath) {
                    match v {
                        Some(p) => {
                            path = p.clone();
                            continue;
                        }
                        None => {
                            path = newpath;
                            continue;
                        }
                    }
                }
                match std::fs::read_link(&newpath) {
                    Ok(t) => t.to_string_lossy().into_owned(),
                    Err(_) => {
                        path = newpath;
                        continue;
                    }
                }
            }
            Err(_) => {
                path = newpath;
                continue;
            }
        };
        if target.starts_with('/') {
            path = "/".to_string();
        }
        seen.insert(newpath.clone(), None);
        rest.push(Some(newpath));
        rest.push(None);
        let parts: Vec<&str> = target.split('/').collect();
        part_count += parts.len();
        for p in parts.into_iter().rev() {
            rest.push(Some(p.to_string()));
        }
    }
    path
}

pub fn access_x(p: &str) -> bool {
    match CString::new(p) {
        Ok(c) => unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 },
        Err(_) => false,
    }
}

pub fn which(cmd: &str) -> Option<String> {
    let ok = |p: &str| Path::new(p).exists() && access_x(p) && !Path::new(p).is_dir();
    if cmd.contains('/') {
        return if ok(cmd) { Some(cmd.to_string()) } else { None };
    }
    let path = match std::env::var_os("PATH") {
        Some(p) => os_lossy(&p),
        None => "/bin:/usr/bin".to_string(),
    };
    if path.is_empty() {
        return None;
    }
    let mut seen: Vec<&str> = Vec::new();
    for d in path.split(':') {
        if seen.contains(&d) {
            continue;
        }
        seen.push(d);
        let p = join(d, cmd);
        if ok(&p) {
            return Some(p);
        }
    }
    None
}

pub fn self_path() -> String {
    let a0 = std::env::args_os().next().map(|a| os_lossy(&a)).unwrap_or_default();
    if a0.is_empty() {
        return String::new();
    }
    if a0.contains('/') {
        return abspath(&a0);
    }
    if let Some(p) = which(&a0) {
        return abspath(&p);
    }
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| abspath(&a0))
}

pub fn strerror(code: i32) -> String {
    let p = unsafe { libc::strerror(code) };
    if p.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

pub fn py_oserror(e: &io::Error, filename: Option<&str>) -> String {
    match e.raw_os_error() {
        Some(code) => match filename {
            Some(f) => format!("[Errno {}] {}: {}", code, strerror(code), py_repr_str(f)),
            None => format!("[Errno {}] {}", code, strerror(code)),
        },
        None => e.to_string(),
    }
}

pub fn py_repr_str(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

pub fn py_repr_list(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|s| py_repr_str(s)).collect::<Vec<_>>().join(", "))
}

pub fn mkstemp(dir: &str, prefix: &str, suffix: &str) -> io::Result<(File, String)> {
    let mut last = io::Error::from_raw_os_error(libc::EEXIST);
    for _ in 0..100 {
        let p = join(dir, &format!("{}{}{}", prefix, rand_name(), suffix));
        let c = CString::new(p.as_bytes()).map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))?;
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDWR | libc::O_CREAT | libc::O_EXCL | libc::O_CLOEXEC, 0o600 as libc::c_uint) };
        if fd >= 0 {
            return Ok((unsafe { File::from_raw_fd(fd) }, p));
        }
        last = io::Error::last_os_error();
        if last.raw_os_error() != Some(libc::EEXIST) {
            return Err(last);
        }
    }
    Err(last)
}

pub fn mkdtemp(dir: &str, prefix: &str) -> io::Result<String> {
    let mut last = io::Error::from_raw_os_error(libc::EEXIST);
    for _ in 0..100 {
        let p = join(dir, &format!("{}{}", prefix, rand_name()));
        let c = CString::new(p.as_bytes()).map_err(|_| io::Error::from_raw_os_error(libc::EINVAL))?;
        if unsafe { libc::mkdir(c.as_ptr(), 0o700) } == 0 {
            return Ok(abspath(&p));
        }
        last = io::Error::last_os_error();
        if last.raw_os_error() != Some(libc::EEXIST) {
            return Err(last);
        }
    }
    Err(last)
}

fn rand_name() -> String {
    const CH: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let mut b = [0u8; 8];
    let n = unsafe { libc::getrandom(b.as_mut_ptr() as *mut libc::c_void, 8, 0) };
    if n != 8 {
        let t = Instant::now().elapsed().as_nanos() as u64 ^ (std::process::id() as u64) << 32;
        let x = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0) ^ t;
        b = x.to_le_bytes();
    }
    b.iter().map(|v| CH[(*v as usize) % CH.len()] as char).collect()
}

pub fn write_atomic(dir: &str, prefix: &str, dest: &str, data: &[u8]) -> io::Result<()> {
    let (mut f, tmp) = mkstemp(dir, prefix, "")?;
    let r = f.write_all(data).and_then(|_| std::fs::rename(&tmp, dest));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

pub struct RunOut {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn exit_code(st: std::process::ExitStatus) -> i32 {
    match st.code() {
        Some(c) => c,
        None => -st.signal().unwrap_or(0),
    }
}

fn set_nonblock(fd: i32) {
    unsafe {
        let fl = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
    }
}

pub fn drain(r: &mut impl Read, out: &mut Vec<u8>) -> bool {
    let mut buf = [0u8; 8192];
    loop {
        match r.read(&mut buf) {
            Ok(0) => return true,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return false,
            Err(_) => return true,
        }
    }
}

pub fn run(argv: &[String], timeout: f64, devnull_stdin: bool) -> RunOut {
    let fail = |e: String| RunOut { code: 127, stdout: String::new(), stderr: e };
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).stdout(Stdio::piped()).stderr(Stdio::piped());
    if devnull_stdin {
        cmd.stdin(Stdio::null());
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return fail(py_oserror(&e, Some(&argv[0]))),
    };
    let deadline = Instant::now() + Duration::from_secs_f64(timeout.max(0.0));
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    set_nonblock(so.as_raw_fd());
    set_nonblock(se.as_raw_fd());
    let (mut ob, mut eb) = (Vec::new(), Vec::new());
    let (mut odone, mut edone) = (false, false);
    while !(odone && edone) {
        let now = Instant::now();
        if now >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return fail(format!("Command '{}' timed out after {} seconds", py_repr_list(argv), py_num(timeout)));
        }
        let mut fds = [
            libc::pollfd { fd: if odone { -1 } else { so.as_raw_fd() }, events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: if edone { -1 } else { se.as_raw_fd() }, events: libc::POLLIN, revents: 0 },
        ];
        let ms = (deadline - now).as_millis().min(i32::MAX as u128) as i32;
        unsafe { libc::poll(fds.as_mut_ptr(), 2, ms.max(1)) };
        if !odone && fds[0].revents != 0 {
            odone = drain(&mut so, &mut ob);
        }
        if !edone && fds[1].revents != 0 {
            edone = drain(&mut se, &mut eb);
        }
    }
    let code = loop {
        match child.try_wait() {
            Ok(Some(st)) => break exit_code(st),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return fail(format!("Command '{}' timed out after {} seconds", py_repr_list(argv), py_num(timeout)));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => break 127,
        }
    };
    RunOut { code, stdout: lossy(ob), stderr: lossy(eb) }
}

pub fn py_num(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e16 {
        format!("{}", f as i64)
    } else {
        py_float(f)
    }
}

pub fn spawn_child(argv: &[String]) -> io::Result<Child> {
    Command::new(&argv[0]).args(&argv[1..]).spawn()
}

pub fn env_map() -> Vec<(OsString, OsString)> {
    std::env::vars_os().collect()
}

pub fn env_find<'a>(env: &'a [(OsString, OsString)], k: &str) -> Option<&'a OsString> {
    env.iter().find(|(a, _)| a.as_bytes() == k.as_bytes()).map(|(_, v)| v)
}

pub fn env_set(env: &mut Vec<(OsString, OsString)>, k: &str, v: &str) {
    if let Some(e) = env.iter_mut().find(|(a, _)| a.as_bytes() == k.as_bytes()) {
        e.1 = OsString::from(v);
    } else {
        env.push((OsString::from(k), OsString::from(v)));
    }
}

pub fn env_del(env: &mut Vec<(OsString, OsString)>, k: &str) {
    env.retain(|(a, _)| a.as_bytes() != k.as_bytes());
}

pub fn env_setdefault(env: &mut Vec<(OsString, OsString)>, k: &str, v: OsString) {
    if env_find(env, k).is_none() {
        env.push((OsString::from(k), v));
    }
}

pub fn os(s: &[u8]) -> OsString {
    OsString::from_vec(s.to_vec())
}

pub fn py_float(f: f64) -> String {
    if f.is_nan() {
        return "NaN".to_string();
    }
    if f.is_infinite() {
        return if f > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0".to_string() } else { "0.0".to_string() };
    }
    let e = format!("{:e}", f);
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap_or(0);
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if neg { "-" } else { "" };
    if !(-4..16).contains(&exp) {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits.clone() };
        return format!("{}{}e{}{:02}", sign, m, if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let point = exp + 1;
    let s = if point <= 0 {
        format!("0.{}{}", "0".repeat((-point) as usize), digits)
    } else if point as usize >= digits.len() {
        format!("{}{}.0", digits, "0".repeat(point as usize - digits.len()))
    } else {
        format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
    };
    format!("{}{}", sign, s)
}

#[derive(Clone, Copy)]
pub enum Style {
    Compact,
    Spaced,
    Indent(usize),
}

pub fn dumps(v: &Value, style: Style, ascii: bool) -> String {
    let mut out = String::new();
    write_value(&mut out, v, style, ascii, 0);
    out
}

fn write_str(out: &mut String, s: &str, ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ascii && (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn newline(out: &mut String, n: usize, level: usize) {
    out.push('\n');
    for _ in 0..n * level {
        out.push(' ');
    }
}

fn write_value(out: &mut String, v: &Value, style: Style, ascii: bool, level: usize) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if n.is_f64() {
                out.push_str(&py_float(n.as_f64().unwrap_or(0.0)))
            } else {
                out.push_str(&n.to_string())
            }
        }
        Value::String(s) => write_str(out, s, ascii),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(match style {
                        Style::Spaced => ", ",
                        _ => ",",
                    });
                }
                if let Style::Indent(n) = style {
                    newline(out, n, level + 1);
                }
                write_value(out, x, style, ascii, level + 1);
            }
            if let Style::Indent(n) = style {
                newline(out, n, level);
            }
            out.push(']');
        }
        Value::Object(m) => {
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(match style {
                        Style::Spaced => ", ",
                        _ => ",",
                    });
                }
                if let Style::Indent(n) = style {
                    newline(out, n, level + 1);
                }
                write_str(out, k, ascii);
                out.push_str(match style {
                    Style::Compact => ":",
                    _ => ": ",
                });
                write_value(out, x, style, ascii, level + 1);
            }
            if let Style::Indent(n) = style {
                newline(out, n, level);
            }
            out.push('}');
        }
    }
}

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        Value::Number(n) => {
            if n.is_f64() {
                let f = n.as_f64().unwrap_or(0.0);
                if f.is_finite() {
                    py_float(f)
                } else if f.is_nan() {
                    "nan".to_string()
                } else if f > 0.0 {
                    "inf".to_string()
                } else {
                    "-inf".to_string()
                }
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, x)| format!("{}: {}", py_repr_str(k), py_repr(x))).collect::<Vec<_>>().join(", ")),
    }
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::String(s) => py_repr_str(s),
        _ => py_str(v),
    }
}

pub fn py_int(v: &Value) -> i64 {
    if !truthy(v) {
        return 0;
    }
    match v {
        Value::Bool(b) => *b as i64,
        Value::Number(n) => n.as_i64().unwrap_or_else(|| n.as_f64().map(|f| f.trunc() as i64).unwrap_or(0)),
        Value::String(s) => strip(s).replace('_', "").parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

pub fn parse_json(s: &str) -> Option<Value> {
    serde_json::from_str(s.trim_matches(|c| c == ' ' || c == '\t' || c == '\n' || c == '\r')).ok()
}

pub fn out(s: &str) {
    let mut o = io::stdout().lock();
    let _ = o.write_all(s.as_bytes());
    let _ = o.flush();
}

pub fn die(prog: &str, msg: &str, code: i32) -> ! {
    let _ = io::stdout().flush();
    let _ = writeln!(io::stderr(), "{}: {}", prog, msg);
    std::process::exit(code)
}

pub fn proc_start(stat: &str) -> Option<(String, Vec<&str>)> {
    let a = stat.find('(')?;
    let b = stat.rfind(')')?;
    let comm = if b > a { stat[a + 1..b].to_string() } else { String::new() };
    let rest = stat.get(b + 2..).unwrap_or("");
    Some((comm, split_ws(rest)))
}

pub fn cmdline_argv(raw: &[u8]) -> Vec<String> {
    raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect()
}

pub fn monotonic() -> f64 {
    thread_local! {
        static T0: Instant = Instant::now();
    }
    T0.with(|t| t.elapsed().as_secs_f64()) + 1_000_000.0
}

pub fn chars_prefix(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn floats_like_python() {
        assert_eq!(py_float(1.0), "1.0");
        assert_eq!(py_float(0.5), "0.5");
        assert_eq!(py_float(1e16), "1e+16");
        assert_eq!(py_float(1.5e-7), "1.5e-07");
        assert_eq!(py_float(123.456), "123.456");
        assert_eq!(py_float(0.0001), "0.0001");
        assert_eq!(py_float(-2.5), "-2.5");
        assert_eq!(py_float(1e15), "1000000000000000.0");
    }

    #[test]
    fn json_styles() {
        let v = json!({"a": [1, "é\n"], "b": {}, "c": []});
        assert_eq!(dumps(&v, Style::Compact, false), "{\"a\":[1,\"é\\n\"],\"b\":{},\"c\":[]}");
        assert_eq!(dumps(&v, Style::Spaced, true), "{\"a\": [1, \"\\u00e9\\n\"], \"b\": {}, \"c\": []}");
        assert_eq!(dumps(&v, Style::Indent(1), false), "{\n \"a\": [\n  1,\n  \"é\\n\"\n ],\n \"b\": {},\n \"c\": []\n}");
        assert_eq!(dumps(&json!("\u{1F600}\x7f\x01"), Style::Compact, true), "\"\\ud83d\\ude00\\u007f\\u0001\"");
        assert_eq!(dumps(&json!("\x7f"), Style::Compact, false), "\"\x7f\"");
    }

    #[test]
    fn paths() {
        assert_eq!(normpath("/a//b/./c/../d/"), "/a/b/d");
        assert_eq!(normpath("//a"), "//a");
        assert_eq!(normpath("///a"), "/a");
        assert_eq!(normpath("/.."), "/");
        assert_eq!(dirname("/a/b"), "/a");
        assert_eq!(dirname("/a"), "/");
        assert_eq!(dirname("a"), "");
        assert_eq!(basename("/a/b/"), "");
        assert_eq!(join("/a", "/b"), "/b");
    }

    #[test]
    fn text_helpers() {
        assert_eq!(splitlines("a\r\nb\rc\n\nd"), vec!["a", "b", "c", "", "d"]);
        assert_eq!(split_ws_max(" a  b c  d e f g  ", 5), vec!["a", "b", "c", "d", "e", "f g  "]);
        assert_eq!(strip("\x1c a \t"), "a");
    }

    #[test]
    fn realpath_resolves_links() {
        let d = std::env::temp_dir().join(format!("kwick-rp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("real")).unwrap();
        std::os::unix::fs::symlink("real", d.join("link")).unwrap();
        std::os::unix::fs::symlink("loop", d.join("loop")).unwrap();
        let ds = std::fs::canonicalize(&d).unwrap().to_string_lossy().into_owned();
        assert_eq!(realpath(&format!("{}/link/x", ds)), format!("{}/real/x", ds));
        assert_eq!(realpath(&format!("{}/loop", ds)), format!("{}/loop", ds));
        let _ = std::fs::remove_dir_all(&d);
    }
}
