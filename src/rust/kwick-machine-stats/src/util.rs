use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub fn is_ws(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_ws)
}

pub fn split(s: &str) -> impl Iterator<Item = &str> {
    s.split(is_ws).filter(|x| !x.is_empty())
}

pub fn join_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, w) in split(s).enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '\r' => {
                out.push(&s[start..i]);
                if let Some(&(_, '\n')) = it.peek() {
                    it.next();
                    start = i + 2;
                } else {
                    start = i + 1;
                }
            }
            '\n' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

pub fn basename(s: &str) -> &str {
    match s.rfind('/') {
        Some(i) => &s[i + 1..],
        None => s,
    }
}

pub fn dirname(s: &str) -> &str {
    match s.rfind('/') {
        Some(i) => {
            let head = &s[..i + 1];
            let t = head.trim_end_matches('/');
            if t.is_empty() {
                head
            } else {
                t
            }
        }
        None => "",
    }
}

pub fn join(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        return b.to_string();
    }
    let mut s = String::with_capacity(a.len() + b.len() + 1);
    s.push_str(a);
    if !(a.is_empty() || a.ends_with('/')) {
        s.push('/');
    }
    s.push_str(b);
    s
}

pub fn jn(parts: &[&str]) -> String {
    let mut s = String::new();
    for (i, p) in parts.iter().enumerate() {
        s = if i == 0 { p.to_string() } else { join(&s, p) };
    }
    s
}

fn digits_us(s: &str) -> Option<String> {
    if s.is_empty() || s.starts_with('_') || s.ends_with('_') || s.contains("__") {
        return None;
    }
    if !s.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    Some(s.replace('_', ""))
}

pub fn py_int(s: &str) -> Option<i64> {
    let s = strip(s);
    let (neg, body) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let d = digits_us(body)?;
    let v: i64 = d.parse().ok()?;
    Some(if neg { -v } else { v })
}

pub fn py_float(s: &str) -> Option<f64> {
    let s = strip(s);
    if s.is_empty() {
        return None;
    }
    let (sign, body) = match s.as_bytes()[0] {
        b'-' => (-1.0, &s[1..]),
        b'+' => (1.0, &s[1..]),
        _ => (1.0, s),
    };
    let low = body.to_ascii_lowercase();
    match low.as_str() {
        "inf" | "infinity" => return Some(sign * f64::INFINITY),
        "nan" => return Some(f64::NAN),
        _ => {}
    }
    let mut clean = String::with_capacity(body.len());
    let bs: Vec<char> = body.chars().collect();
    for (i, &c) in bs.iter().enumerate() {
        if c == '_' {
            let ok = i > 0 && bs[i - 1].is_ascii_digit() && bs.get(i + 1).is_some_and(|x| x.is_ascii_digit());
            if !ok {
                return None;
            }
            continue;
        }
        if !(c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')) {
            return None;
        }
        clean.push(c);
    }
    if !clean.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let mant_end = clean.find(['e', 'E']).unwrap_or(clean.len());
    if !clean[..mant_end].chars().any(|c| c.is_ascii_digit()) || clean[..mant_end].contains(['+', '-']) {
        return None;
    }
    clean.parse::<f64>().ok().map(|v| sign * v)
}

pub fn decode(b: &[u8]) -> String {
    match String::from_utf8_lossy(b) {
        std::borrow::Cow::Borrowed(s) => s.to_string(),
        std::borrow::Cow::Owned(s) => s,
    }
}

pub fn read(path: &str) -> Option<String> {
    let b = std::fs::read(path).ok()?;
    let s = decode(&b);
    if s.contains('\r') {
        Some(s.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Some(s)
    }
}

pub fn read_strict(path: &str) -> Option<String> {
    let b = std::fs::read(path).ok()?;
    let s = String::from_utf8(b).ok()?;
    if s.contains('\r') {
        Some(s.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Some(s)
    }
}

pub fn int_of_text(t: &str) -> Option<i64> {
    py_int(split(strip(t)).next()?)
}

pub fn read_int(path: &str) -> Option<i64> {
    int_of_text(&read(path)?)
}

pub fn read_int_or(path: &str, d: i64) -> i64 {
    read_int(path).unwrap_or(d)
}

pub fn read_str(path: &str) -> String {
    match read(path) {
        Some(t) => strip(&t).to_string(),
        None => String::new(),
    }
}

pub fn listdir(path: &str) -> Vec<String> {
    match std::fs::read_dir(path) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| decode(e.file_name().as_bytes())).collect(),
        Err(_) => Vec::new(),
    }
}

pub fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

pub fn isdir(p: &str) -> bool {
    Path::new(p).is_dir()
}

pub fn isfile(p: &str) -> bool {
    Path::new(p).is_file()
}

pub fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

pub fn readlink(p: &str) -> Option<String> {
    std::fs::read_link(p).ok().map(|t| decode(t.as_os_str().as_bytes()))
}

pub fn clamp(v: f64) -> f64 {
    if v < 0.0 {
        0.0
    } else if v > 100.0 {
        100.0
    } else {
        v
    }
}

pub fn monotonic() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

pub fn wall() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn cwd() -> String {
    std::env::current_dir().map(|p| decode(p.as_os_str().as_bytes())).unwrap_or_else(|_| "/".into())
}

pub fn normpath(p: &str) -> String {
    if p.is_empty() {
        return ".".into();
    }
    let abs = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for c in p.split('/') {
        if c.is_empty() || c == "." {
            continue;
        }
        if c == ".." {
            if !abs && (parts.is_empty() || *parts.last().unwrap() == "..") {
                parts.push(c);
            } else if !parts.is_empty() {
                parts.pop();
            }
            continue;
        }
        parts.push(c);
    }
    let body = parts.join("/");
    if abs {
        format!("/{}", body)
    } else if body.is_empty() {
        ".".into()
    } else {
        body
    }
}

pub fn abspath(p: &str) -> String {
    if p.starts_with('/') {
        normpath(p)
    } else {
        normpath(&join(&cwd(), p))
    }
}

fn is_link(p: &str) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

fn split_path(p: &str) -> (String, String) {
    match p.rfind('/') {
        Some(i) => {
            let head = &p[..i + 1];
            let tail = &p[i + 1..];
            let h = head.trim_end_matches('/');
            (if h.is_empty() { head.to_string() } else { h.to_string() }, tail.to_string())
        }
        None => (String::new(), p.to_string()),
    }
}

fn joinreal(mut path: String, rest: &str, seen: &mut Vec<(String, Option<String>)>, depth: usize) -> (String, bool) {
    let mut rest = rest.to_string();
    if rest.starts_with('/') {
        rest = rest[1..].to_string();
        path = "/".into();
    }
    if depth > 64 {
        return (join(&path, &rest), false);
    }
    while !rest.is_empty() {
        let (name, r) = match rest.find('/') {
            Some(i) => (rest[..i].to_string(), rest[i + 1..].to_string()),
            None => (rest.clone(), String::new()),
        };
        rest = r;
        if name.is_empty() || name == "." {
            continue;
        }
        if name == ".." {
            if !path.is_empty() {
                let (h, t) = split_path(&path);
                path = if t == ".." { jn(&[&h, "..", ".."]) } else { h };
            } else {
                path = "..".into();
            }
            continue;
        }
        let newpath = join(&path, &name);
        if !is_link(&newpath) {
            path = newpath;
            continue;
        }
        if let Some(e) = seen.iter().find(|e| e.0 == newpath) {
            match &e.1 {
                Some(p) => {
                    path = p.clone();
                    continue;
                }
                None => return (join(&newpath, &rest), false),
            }
        }
        seen.push((newpath.clone(), None));
        let target = readlink(&newpath).unwrap_or_default();
        let (p, ok) = joinreal(path, &target, seen, depth + 1);
        path = p;
        if !ok {
            return (join(&path, &rest), false);
        }
        for e in seen.iter_mut() {
            if e.0 == newpath {
                e.1 = Some(path.clone());
            }
        }
    }
    (path, true)
}

pub fn realpath(p: &str) -> String {
    let mut seen = Vec::new();
    let (path, _) = joinreal(String::new(), p, &mut seen, 0);
    abspath(&path)
}

pub fn home() -> String {
    match std::env::var_os("HOME") {
        Some(h) => {
            let h = decode(h.as_bytes());
            let t = h.trim_end_matches('/');
            if t.is_empty() {
                "/".into()
            } else {
                t.to_string()
            }
        }
        None => {
            let uid = unsafe { libc::getuid() };
            pw_field(uid, true).unwrap_or_else(|| "/".into())
        }
    }
}

pub fn env_or(key: &str, d: &str) -> String {
    match std::env::var_os(key) {
        Some(v) => decode(v.as_bytes()),
        None => d.to_string(),
    }
}

pub fn env_nonempty(key: &str) -> Option<String> {
    std::env::var_os(key).map(|v| decode(v.as_bytes())).filter(|v| !v.is_empty())
}

pub fn pw_field(uid: u32, dir: bool) -> Option<String> {
    let mut buf = vec![0u8; 16384];
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut res: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr() as *mut libc::c_char, buf.len(), &mut res) };
    if rc != 0 || res.is_null() {
        return None;
    }
    let p = if dir { pw.pw_dir } else { pw.pw_name };
    if p.is_null() {
        return None;
    }
    let c = unsafe { std::ffi::CStr::from_ptr(p) };
    Some(decode(c.to_bytes()))
}

pub fn cstr(p: &str) -> Option<CString> {
    CString::new(p.as_bytes()).ok()
}

pub fn which(name: &str) -> Option<String> {
    let path = match std::env::var_os("PATH") {
        Some(p) => decode(p.as_bytes()),
        None => "/bin:/usr/bin".into(),
    };
    for d in path.split(':') {
        let d = if d.is_empty() { "." } else { d };
        let p = join(d, name);
        if let Ok(m) = std::fs::metadata(&p) {
            if m.is_file() {
                if let Some(c) = cstr(&p) {
                    if unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0 {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

pub struct Reader {
    path: Vec<u8>,
    pub buf: Vec<u8>,
}

impl Reader {
    pub fn new() -> Reader {
        Reader { path: Vec::with_capacity(128), buf: Vec::with_capacity(8192) }
    }

    pub fn read(&mut self, parts: &[&[u8]], max: usize, once: bool) -> bool {
        self.path.clear();
        for p in parts {
            self.path.extend_from_slice(p);
        }
        self.path.push(0);
        self.buf.clear();
        let fd = unsafe { libc::open(self.path.as_ptr() as *const libc::c_char, libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            return false;
        }
        if self.buf.capacity() < max {
            self.buf.reserve(max);
        }
        let mut ok = true;
        while self.buf.len() < max {
            let len = self.buf.len();
            let n = unsafe { libc::read(fd, self.buf.as_mut_ptr().add(len) as *mut libc::c_void, max - len) };
            if n < 0 {
                if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                ok = false;
                break;
            }
            if n == 0 {
                break;
            }
            unsafe { self.buf.set_len(len + n as usize) };
            if once {
                break;
            }
        }
        unsafe { libc::close(fd) };
        ok
    }
}

pub fn list_pids(root: &str, out: &mut Vec<i64>) {
    out.clear();
    let c = match cstr(root) {
        Some(c) => c,
        None => return,
    };
    let d = unsafe { libc::opendir(c.as_ptr()) };
    if d.is_null() {
        return;
    }
    loop {
        let e = unsafe { libc::readdir64(d) };
        if e.is_null() {
            break;
        }
        let name = unsafe { std::ffi::CStr::from_ptr((*e).d_name.as_ptr()) }.to_bytes();
        if name.is_empty() || !name.iter().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let mut v: i64 = 0;
        let mut ok = true;
        for &c in name {
            match v.checked_mul(10).and_then(|x| x.checked_add((c - b'0') as i64)) {
                Some(x) => v = x,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            out.push(v);
        }
    }
    unsafe { libc::closedir(d) };
}

pub struct Walk {
    pub sub: String,
    pub rel: String,
    pub files: Vec<String>,
}

pub fn walk(top: &str, f: &mut dyn FnMut(Walk)) {
    walk_in(top, "", f, 0);
}

fn walk_in(top: &str, rel: &str, f: &mut dyn FnMut(Walk), depth: usize) {
    let rd = match std::fs::read_dir(top) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for e in rd.flatten() {
        let name = decode(e.file_name().as_bytes());
        let ft = match e.file_type() {
            Ok(t) => t,
            Err(_) => {
                files.push(name);
                continue;
            }
        };
        let isd = if ft.is_symlink() { std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false) } else { ft.is_dir() };
        if isd {
            dirs.push((name, ft.is_symlink()));
        } else {
            files.push(name);
        }
    }
    f(Walk { sub: top.to_string(), rel: if rel.is_empty() { ".".into() } else { rel.to_string() }, files });
    if depth > 64 {
        return;
    }
    for (d, link) in dirs {
        if link {
            continue;
        }
        let sub = join(top, &d);
        let r = if rel.is_empty() { d.clone() } else { format!("{}/{}", rel, d) };
        walk_in(&sub, &r, f, depth + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn py_helpers() {
        assert_eq!(py_int(" 42\n"), Some(42));
        assert_eq!(py_int("-7"), Some(-7));
        assert_eq!(py_int("1_000"), Some(1000));
        assert_eq!(py_int("1__0"), None);
        assert_eq!(py_int("x"), None);
        assert_eq!(py_float(" 2.5 "), Some(2.5));
        assert_eq!(py_float("[N/A]"), None);
        assert_eq!(py_float("1e3"), Some(1000.0));
        assert!(py_float("nan").unwrap().is_nan());
        assert_eq!(join_ws("  a \n b\tc "), "a b c");
        assert_eq!(splitlines("a\r\nb\rc\n\nd"), vec!["a", "b", "c", "", "d"]);
        assert_eq!(basename("/usr/bin/x"), "x");
        assert_eq!(dirname("/a/b/c"), "/a/b");
        assert_eq!(dirname("/a"), "/");
        assert_eq!(join("/a/", "b"), "/a/b");
        assert_eq!(normpath("/a//b/../c/."), "/a/c");
    }
}
