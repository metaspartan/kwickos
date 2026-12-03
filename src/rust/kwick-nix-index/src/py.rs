use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub type Obj = Map<String, Value>;

pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn split_ws(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|x| !x.is_empty()).collect()
}

pub fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for c in s.chars() {
        if is_space(c) {
            if !in_ws {
                out.push(' ');
            }
            in_ws = true;
        } else {
            out.push(c);
            in_ws = false;
        }
    }
    out
}

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn opt_truthy(v: Option<&Value>) -> bool {
    v.map(truthy).unwrap_or(false)
}

pub fn py_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if f == f.trunc() && f.abs() < 1e16 {
        return format!("{:.1}", f);
    }
    let s = format!("{}", f);
    s
}

pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => {
            if n.is_f64() {
                py_float(n.as_f64().unwrap_or(0.0))
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py_repr(&Value::String(k.clone())), py_repr(v))).collect::<Vec<_>>().join(", ")),
    }
}

pub fn py_repr(v: &Value) -> String {
    match v {
        Value::String(s) => {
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
        other => py_str(other),
    }
}

pub fn s_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(x) => py_str(x),
        _ => String::new(),
    }
}

pub fn get_str<'a>(o: &'a Obj, k: &str) -> &'a str {
    o.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

pub fn dumps(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

pub fn dumps_ascii(v: &Value) -> String {
    let s = dumps(v);
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if (c as u32) < 0x80 {
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            for u in c.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{:04x}", u));
            }
        }
    }
    out
}

pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

pub fn first_longest<'a>(keys: &'a [Vec<u8>]) -> &'a [u8] {
    let mut best: &[u8] = &[];
    let mut found = false;
    for k in keys {
        if !found || k.len() > best.len() {
            best = k;
            found = true;
        }
    }
    best
}

pub fn ascii_lower(b: &[u8]) -> Vec<u8> {
    b.to_ascii_lowercase()
}

pub fn read_text(path: &str) -> std::io::Result<String> {
    let b = fs::read(path)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

pub fn load_json(path: &str) -> Option<Value> {
    let b = fs::read(path).ok()?;
    let s = std::str::from_utf8(&b).ok()?;
    serde_json::from_str(s).ok()
}

pub fn load_obj(path: &str) -> Obj {
    match load_json(path) {
        Some(Value::Object(o)) => o,
        _ => Obj::new(),
    }
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn mtime(path: &str) -> Option<f64> {
    let m = fs::metadata(path).ok()?;
    Some(m.mtime() as f64 + m.mtime_nsec() as f64 / 1e9)
}

pub fn is_file(path: &str) -> bool {
    fs::metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

pub fn is_dir(path: &str) -> bool {
    fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn exists(path: &str) -> bool {
    fs::metadata(path).is_ok()
}

pub fn join(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        return b.to_string();
    }
    if a.is_empty() || a.ends_with('/') {
        format!("{}{}", a, b)
    } else {
        format!("{}/{}", a, b)
    }
}

pub fn basename(p: &str) -> &str {
    match p.rfind('/') {
        Some(i) => &p[i + 1..],
        None => p,
    }
}

pub fn dirname(p: &str) -> &str {
    match p.rfind('/') {
        Some(0) => "/",
        Some(i) => &p[..i],
        None => "",
    }
}

pub fn makedirs(path: &str) -> std::io::Result<()> {
    fs::create_dir_all(path)
}

pub fn replace_file(tmp: &str, dest: &str) -> std::io::Result<()> {
    fs::rename(tmp, dest)
}

pub fn write_atomic(path: &str, tmp: &str, data: &[u8]) -> std::io::Result<()> {
    {
        let mut f = fs::File::create(tmp)?;
        f.write_all(data)?;
    }
    fs::rename(tmp, path)
}

pub fn home() -> String {
    if let Ok(h) = std::env::var("HOME") {
        return h;
    }
    let uid = fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0);
    if let Ok(t) = read_text("/etc/passwd") {
        for l in t.lines() {
            let p: Vec<&str> = l.split(':').collect();
            if p.len() >= 6 && p[2].parse::<u32>().ok() == Some(uid) {
                return p[5].to_string();
            }
        }
    }
    "/".into()
}

pub fn env_or(name: &str, default: &str) -> String {
    match std::env::var(name) {
        Ok(v) => v,
        Err(_) => default.to_string(),
    }
}

pub fn env_nonempty_or(name: &str, default: &str) -> String {
    match std::env::var(name) {
        Ok(v) if !v.is_empty() => v,
        _ => default.to_string(),
    }
}

pub fn machine() -> String {
    unsafe {
        let mut u: libc::utsname = std::mem::zeroed();
        if libc::uname(&mut u) == 0 {
            let b: Vec<u8> = u.machine.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
            return String::from_utf8_lossy(&b).into_owned();
        }
    }
    std::env::consts::ARCH.to_string()
}

pub fn which(name: &str, path: &str) -> Option<String> {
    if name.contains('/') {
        return if is_exec(name) { Some(name.to_string()) } else { None };
    }
    for d in path.split(':') {
        let d = if d.is_empty() { "." } else { d };
        let p = join(d, name);
        if is_exec(&p) {
            return Some(p);
        }
    }
    None
}

pub fn is_exec(p: &str) -> bool {
    match fs::metadata(p) {
        Ok(m) => !m.is_dir() && access(p, libc::X_OK),
        Err(_) => false,
    }
}

pub fn access(p: &str, mode: i32) -> bool {
    match std::ffi::CString::new(p) {
        Ok(c) => unsafe { libc::access(c.as_ptr(), mode) == 0 },
        Err(_) => false,
    }
}

pub fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn chars_prefix(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => &s[..i],
        None => s,
    }
}

pub fn dollar(s: &str) -> &str {
    s.strip_suffix('\n').unwrap_or(s)
}

pub fn path_exists_ok(p: &Path) -> bool {
    p.exists()
}
