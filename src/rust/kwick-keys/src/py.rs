use serde_json::Value;
use std::ffi::CString;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | '\x1c'..='\x20' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| !is_space(*c) && *c != '_').collect()
}

pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let sep = matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if sep {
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

pub fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\x00'..='\x1f' | '\x7f'..='\u{9f}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' => '?',
            _ => c,
        })
        .collect()
}

pub fn chars_prefix(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn ljust(s: &str, width: usize) -> String {
    let n = s.chars().count();
    if n >= width {
        s.to_string()
    } else {
        let mut o = s.to_string();
        o.extend(std::iter::repeat_n(' ', width - n));
        o
    }
}

pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(true),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

pub struct Fmt {
    pub indent: Option<usize>,
    pub item: &'static str,
    pub key: &'static str,
    pub ascii: bool,
    pub sort: bool,
}

pub const COMPACT: Fmt = Fmt { indent: None, item: ",", key: ":", ascii: false, sort: false };
pub const SPACED: Fmt = Fmt { indent: None, item: ", ", key: ": ", ascii: false, sort: false };
#[cfg(test)]
pub const SPACED_ASCII: Fmt = Fmt { indent: None, item: ", ", key: ": ", ascii: true, sort: false };

pub fn dumps(v: &Value, f: &Fmt) -> String {
    let mut out = String::new();
    dump(v, f, 0, &mut out);
    out
}

fn dump_str(s: &str, ascii: bool, out: &mut String) {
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

fn newline(f: &Fmt, level: usize, out: &mut String) {
    if let Some(n) = f.indent {
        out.push('\n');
        out.extend(std::iter::repeat_n(' ', n * level));
    }
}

fn dump(v: &Value, f: &Fmt, level: usize, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if n.is_f64() {
                let x = n.as_f64().unwrap_or(0.0);
                let s = format!("{:?}", x);
                out.push_str(&s);
            } else {
                out.push_str(&n.to_string());
            }
        }
        Value::String(s) => dump_str(s, f.ascii, out),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(f.item);
                }
                newline(f, level + 1, out);
                dump(x, f, level + 1, out);
            }
            newline(f, level, out);
            out.push(']');
        }
        Value::Object(o) => {
            if o.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            let mut items: Vec<(&String, &Value)> = o.iter().collect();
            if f.sort {
                items.sort_by(|a, b| a.0.cmp(b.0));
            }
            for (i, (k, x)) in items.into_iter().enumerate() {
                if i > 0 {
                    out.push_str(f.item);
                }
                newline(f, level + 1, out);
                dump_str(k, f.ascii, out);
                out.push_str(f.key);
                dump(x, f, level + 1, out);
            }
            newline(f, level, out);
            out.push('}');
        }
    }
}

pub fn indented(v: &Value, n: usize, ascii: bool, sort: bool) -> String {
    let item = ",";
    let f = Fmt { indent: Some(n), item, key: ": ", ascii, sort };
    dumps(v, &f)
}

pub fn read_text(path: &str) -> io::Result<String> {
    let b = fs::read(path)?;
    String::from_utf8(b).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf-8"))
}

pub fn read_lossy(path: &str) -> io::Result<String> {
    let b = fs::read(path)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

pub fn read_json(path: &str) -> Option<Value> {
    let text = read_text(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn join(a: &str, b: &str) -> String {
    if b.starts_with('/') || a.is_empty() {
        b.to_string()
    } else if a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}/{b}")
    }
}

pub fn dirname(p: &str) -> String {
    match p.rfind('/') {
        None => String::new(),
        Some(i) => {
            let head = &p[..=i];
            let t = head.trim_end_matches('/');
            if t.is_empty() { head.to_string() } else { t.to_string() }
        }
    }
}

pub fn basename(p: &str) -> &str {
    match p.rfind('/') {
        None => p,
        Some(i) => &p[i + 1..],
    }
}

pub fn env(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

pub fn env_or(name: &str) -> Option<String> {
    env(name).filter(|v| !v.is_empty())
}

pub fn home() -> String {
    if let Some(h) = env("HOME") {
        let t = h.trim_end_matches('/');
        return if t.is_empty() { "/".to_string() } else { t.to_string() };
    }
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_dir.is_null() {
            return "~".to_string();
        }
        let d = std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned();
        let t = d.trim_end_matches('/');
        if t.is_empty() { "/".to_string() } else { t.to_string() }
    }
}

pub fn expanduser(p: &str) -> String {
    if !p.starts_with('~') {
        return p.to_string();
    }
    let i = p.find('/').unwrap_or(p.len());
    if i != 1 {
        let name = &p[1..i];
        let Ok(c) = CString::new(name) else { return p.to_string() };
        unsafe {
            let pw = libc::getpwnam(c.as_ptr());
            if pw.is_null() || (*pw).pw_dir.is_null() {
                return p.to_string();
            }
            let d = std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned();
            let t = d.trim_end_matches('/').to_string();
            let r = t + &p[i..];
            return if r.is_empty() { "/".to_string() } else { r };
        }
    }
    let h = home();
    let t = h.trim_end_matches('/').to_string();
    let r = t + &p[i..];
    if r.is_empty() { "/".to_string() } else { r }
}

pub fn tempdir() -> String {
    for name in ["TMPDIR", "TEMP", "TMP"] {
        if let Some(v) = env_or(name) {
            if writable_dir(&v) {
                return v;
            }
        }
    }
    for d in ["/tmp", "/var/tmp", "/usr/tmp"] {
        if writable_dir(d) {
            return d.to_string();
        }
    }
    std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| ".".to_string())
}

fn writable_dir(p: &str) -> bool {
    let Ok(c) = CString::new(p) else { return false };
    Path::new(p).is_dir() && unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
}

pub fn executable(p: &str) -> bool {
    let Ok(c) = CString::new(p) else { return false };
    let ok = unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 };
    ok && !Path::new(p).is_dir() && Path::new(p).exists()
}

pub fn which(cmd: &str) -> Option<String> {
    if cmd.contains('/') {
        return if executable(cmd) { Some(cmd.to_string()) } else { None };
    }
    let path = match std::env::var_os("PATH") {
        Some(p) => p.to_string_lossy().into_owned(),
        None => "/bin:/usr/bin".to_string(),
    };
    for d in path.split(':') {
        let p = join(d, cmd);
        if executable(&p) {
            return Some(p);
        }
    }
    None
}

pub fn have(cmd: &str) -> bool {
    which(cmd).is_some()
}

pub fn run(argv: &[&str], input: Option<&str>, timeout: f64) -> (i32, String) {
    let mut cmd = Command::new(argv[0]);
    cmd.args(&argv[1..]).stdout(Stdio::piped()).stderr(Stdio::piped());
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let Ok(mut child) = cmd.spawn() else { return (127, String::new()) };
    let writer = input.map(|text| {
        let mut stdin = child.stdin.take();
        let data = text.as_bytes().to_vec();
        std::thread::spawn(move || {
            if let Some(s) = stdin.as_mut() {
                let _ = s.write_all(&data);
            }
        })
    });
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = stdout.as_mut() {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let errs = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(s) = stderr.as_mut() {
            let _ = s.read_to_end(&mut buf);
        }
    });
    let deadline = Instant::now() + Duration::from_secs_f64(timeout);
    let mut pause = Duration::from_micros(100);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(10));
            }
            Err(_) => break None,
        }
    };
    let out = reader.join().unwrap_or_default();
    let _ = errs.join();
    if let Some(w) = writer {
        let _ = w.join();
    }
    match status {
        None => (127, String::new()),
        Some(s) => {
            use std::os::unix::process::ExitStatusExt;
            let code = s.code().unwrap_or_else(|| -s.signal().unwrap_or(1));
            (code, String::from_utf8_lossy(&out).into_owned())
        }
    }
}

pub fn spawn_detached(cmd: &mut Command) -> io::Result<u32> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    Ok(child.id())
}

fn random_name(prefix: &str) -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let mut buf = [0u8; 8];
    let got = unsafe { libc::getrandom(buf.as_mut_ptr() as *mut libc::c_void, 8, 0) };
    if got != 8 {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let mut x = t ^ (std::process::id() as u128) << 64;
        for b in buf.iter_mut() {
            *b = (x & 0xff) as u8;
            x = x.rotate_right(8).wrapping_mul(6364136223846793005);
        }
    }
    let s: String = buf.iter().map(|b| CHARS[(*b as usize) % CHARS.len()] as char).collect();
    format!("{prefix}{s}")
}

pub fn makedirs(dir: &str) -> io::Result<()> {
    if dir.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "No such file or directory: ''"));
    }
    fs::create_dir_all(dir)
}

pub fn write_atomic(path: &str, text: &str) -> io::Result<()> {
    let dir = dirname(path);
    makedirs(&dir)?;
    let mut tries = 0;
    let (tmp, mut file) = loop {
        let tmp = join(&dir, &random_name(".kwick-keys-"));
        match fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            Err(e) => return Err(e),
        }
    };
    let res = file.write_all(text.as_bytes()).and_then(|_| {
        drop(file);
        fs::rename(&tmp, path)
    });
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn mtime_ns(path: &str) -> i128 {
    use std::os::unix::fs::MetadataExt;
    match fs::metadata(path) {
        Ok(m) => m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128,
        Err(_) => 0,
    }
}

pub fn sleep(secs: f64) {
    std::thread::sleep(Duration::from_secs_f64(secs));
}

pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub fn quoted_strings(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\'' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut body = String::new();
        let mut closed = false;
        while j < chars.len() {
            let c = chars[j];
            if c == '\\' && j + 1 < chars.len() && chars[j + 1] != '\n' {
                body.push(c);
                body.push(chars[j + 1]);
                j += 2;
            } else if c == '\\' {
                break;
            } else if c == '\'' {
                closed = true;
                break;
            } else {
                body.push(c);
                j += 1;
            }
        }
        if closed {
            out.push(body);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

pub fn parse_int(s: &str) -> Option<i64> {
    let t = strip(s);
    let (neg, digits) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') || digits.contains("__") {
        return None;
    }
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    if clean.is_empty() || !clean.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: i64 = clean.parse().ok()?;
    Some(if neg { -n } else { n })
}

pub fn err_line(s: &str) {
    let mut e = std::io::stderr().lock();
    let _ = e.write_all(s.as_bytes());
    let _ = e.write_all(b"\n");
}
