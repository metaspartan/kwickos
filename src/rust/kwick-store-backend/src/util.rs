pub use kwick_nix_index::py::*;
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

pub fn mtime_py(path: &str) -> Option<f64> {
    let m = fs::metadata(path).ok()?;
    Some(m.mtime() as f64 + m.mtime_nsec() as f64 * 1e-9)
}

pub type Stamp1 = Option<(i128, u64, u64)>;

pub fn stamp1(p: Option<&str>) -> Stamp1 {
    let p = p?;
    let m = fs::metadata(p).ok()?;
    Some((m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128, m.size(), m.ino()))
}

pub fn stamp(paths: &[Option<&str>]) -> Vec<Stamp1> {
    paths.iter().map(|p| stamp1(*p)).collect()
}

pub fn stamp_key(s: &[Stamp1]) -> String {
    stamp_repr(s)
}

pub fn stamp_repr(s: &[Stamp1]) -> String {
    let items: Vec<String> = s
        .iter()
        .map(|x| match x {
            Some((a, b, c)) => format!("({}, {}, {})", a, b, c),
            None => "None".into(),
        })
        .collect();
    if items.len() == 1 {
        format!("({},)", items[0])
    } else {
        format!("({})", items.join(", "))
    }
}

pub fn stamp_json(s: &[Stamp1]) -> Value {
    Value::Array(
        s.iter()
            .map(|x| match x {
                Some((a, b, c)) => serde_json::json!([*a as i64, b, c]),
                None => Value::Null,
            })
            .collect(),
    )
}

pub struct RunOut {
    pub rc: i32,
    pub out: String,
    pub err: String,
}

pub fn run(cmd: &[&str], timeout: u64, env: Option<&[(String, String)]>) -> RunOut {
    let mut c = Command::new(cmd[0]);
    c.args(&cmd[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(e) = env {
        c.env_clear();
        for (k, v) in e {
            c.env(k, v);
        }
    }
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => return RunOut { rc: 127, out: String::new(), err: os_error_text(&e, cmd[0]) },
    };
    let mut so = child.stdout.take();
    let mut se = child.stderr.take();
    let (tx, rx) = mpsc::channel();
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(s) = se.as_mut() {
            let _ = s.read_to_end(&mut b);
        }
        b
    });
    std::thread::spawn(move || {
        let mut b = Vec::new();
        if let Some(s) = so.as_mut() {
            let _ = s.read_to_end(&mut b);
        }
        let _ = tx.send(b);
    });
    let out = match rx.recv_timeout(Duration::from_secs(timeout)) {
        Ok(b) => b,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return RunOut { rc: 127, out: String::new(), err: format!("Command '{:?}' timed out after {} seconds", cmd, timeout) };
        }
    };
    let err = t_err.join().unwrap_or_default();
    let st = child.wait();
    let rc = match st {
        Ok(s) => s.code().unwrap_or_else(|| -s.signal().unwrap_or(1)),
        Err(_) => 127,
    };
    RunOut { rc, out: String::from_utf8_lossy(&out).into_owned(), err: String::from_utf8_lossy(&err).into_owned() }
}

pub fn os_error_text(e: &std::io::Error, path: &str) -> String {
    match e.raw_os_error() {
        Some(n) => format!("[Errno {}] {}: '{}'", n, errno_text(e), path),
        None => e.to_string(),
    }
}

fn errno_text(e: &std::io::Error) -> String {
    let s = e.to_string();
    match s.find(" (os error") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

pub fn html_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#x27;"),
            c => o.push(c),
        }
    }
    o
}

const ENTITIES: &[(&str, &str)] = &[
    ("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("nbsp", "\u{a0}"), ("copy", "\u{a9}"), ("reg", "\u{ae}"),
    ("trade", "\u{2122}"), ("hellip", "\u{2026}"), ("mdash", "\u{2014}"), ("ndash", "\u{2013}"), ("laquo", "\u{ab}"), ("raquo", "\u{bb}"),
    ("lsquo", "\u{2018}"), ("rsquo", "\u{2019}"), ("ldquo", "\u{201c}"), ("rdquo", "\u{201d}"), ("bull", "\u{2022}"), ("middot", "\u{b7}"),
    ("deg", "\u{b0}"), ("times", "\u{d7}"), ("eacute", "\u{e9}"), ("egrave", "\u{e8}"), ("aacute", "\u{e1}"), ("agrave", "\u{e0}"),
    ("uuml", "\u{fc}"), ("ouml", "\u{f6}"), ("auml", "\u{e4}"), ("szlig", "\u{df}"), ("ccedil", "\u{e7}"), ("euro", "\u{20ac}"),
];

const LEGACY: &[&str] = &["amp", "lt", "gt", "quot", "nbsp", "copy", "reg", "laquo", "raquo", "middot", "deg", "times", "eacute", "egrave", "aacute", "agrave", "uuml", "ouml", "auml", "szlig", "ccedil"];

fn invalid_charref(n: u32) -> Option<char> {
    let m = match n {
        0x80 => 0x20ac, 0x82 => 0x201a, 0x83 => 0x0192, 0x84 => 0x201e, 0x85 => 0x2026, 0x86 => 0x2020, 0x87 => 0x2021, 0x88 => 0x02c6,
        0x89 => 0x2030, 0x8a => 0x0160, 0x8b => 0x2039, 0x8c => 0x0152, 0x8e => 0x017d, 0x91 => 0x2018, 0x92 => 0x2019, 0x93 => 0x201c,
        0x94 => 0x201d, 0x95 => 0x2022, 0x96 => 0x2013, 0x97 => 0x2014, 0x98 => 0x02dc, 0x99 => 0x2122, 0x9a => 0x0161, 0x9b => 0x203a,
        0x9c => 0x0153, 0x9e => 0x017e, 0x9f => 0x0178, 0x00 => 0xfffd, 0x0d => 0x0d,
        _ => return None,
    };
    char::from_u32(m)
}

pub fn html_unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let b: Vec<char> = s.chars().collect();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] != '&' {
            o.push(b[i]);
            i += 1;
            continue;
        }
        if i + 1 < b.len() && b[i + 1] == '#' {
            let mut j = i + 2;
            let hex = j < b.len() && (b[j] == 'x' || b[j] == 'X');
            if hex {
                j += 1;
            }
            let st = j;
            while j < b.len() && (if hex { b[j].is_ascii_hexdigit() } else { b[j].is_ascii_digit() }) {
                j += 1;
            }
            if j > st {
                let digits: String = b[st..j].iter().collect();
                let n = u32::from_str_radix(&digits, if hex { 16 } else { 10 }).unwrap_or(0x110000);
                if j < b.len() && b[j] == ';' {
                    j += 1;
                }
                if let Some(c) = invalid_charref(n) {
                    o.push(c);
                } else if (0xd800..=0xdfff).contains(&n) || n > 0x10ffff {
                    o.push('\u{fffd}');
                } else if !(matches!(n, 0x1..=0x8 | 0xb | 0xe..=0x1f | 0x7f..=0x9f | 0xfdd0..=0xfdef) || (n & 0xfffe) == 0xfffe) {
                    o.push(char::from_u32(n).unwrap_or('\u{fffd}'));
                }
                i = j;
                continue;
            }
            o.push('&');
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < b.len() && b[j].is_ascii_alphanumeric() && j - i <= 32 {
            j += 1;
        }
        let name: String = b[i + 1..j].iter().collect();
        if j < b.len() && b[j] == ';' {
            if let Some((_, v)) = ENTITIES.iter().find(|(k, _)| *k == name) {
                o.push_str(v);
                i = j + 1;
                continue;
            }
        }
        let mut done = false;
        for k in (1..=name.len()).rev() {
            let pre = &name[..k];
            if LEGACY.contains(&pre) {
                if let Some((_, v)) = ENTITIES.iter().find(|(n, _)| *n == pre) {
                    o.push_str(v);
                    i = i + 1 + k;
                    done = true;
                    break;
                }
            }
        }
        if !done {
            o.push('&');
            i += 1;
        }
    }
    o
}

pub fn strip_tags(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '<' {
            if let Some(off) = b[i + 1..].iter().position(|c| *c == '>') {
                if off > 0 {
                    o.push(' ');
                    i = i + 1 + off + 1;
                    continue;
                }
            }
        }
        o.push(b[i]);
        i += 1;
    }
    strip(&collapse_ws(&html_unescape(&o))).to_string()
}

pub fn splitlines(s: &str) -> Vec<&str> {
    let mut res = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let brk = matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if brk {
            res.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' {
                if let Some((_, '\n')) = it.peek() {
                    it.next();
                    end += 1;
                }
            }
            start = end;
        }
    }
    if start < s.len() {
        res.push(&s[start..]);
    }
    res
}

pub fn splitlines_keepends(s: &str) -> Vec<&str> {
    let mut res = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let brk = matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if brk {
            let mut end = i + c.len_utf8();
            if c == '\r' {
                if let Some((_, '\n')) = it.peek() {
                    it.next();
                    end += 1;
                }
            }
            res.push(&s[start..end]);
            start = end;
        }
    }
    if start < s.len() {
        res.push(&s[start..]);
    }
    res
}

pub fn glob_in(dir: &str, prefix: &str, suffix: &str) -> Vec<String> {
    let mut res = Vec::new();
    let rd = match fs::read_dir(if dir.is_empty() { "." } else { dir }) {
        Ok(r) => r,
        Err(_) => return res,
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && !prefix.starts_with('.') {
            continue;
        }
        if name.len() >= prefix.len() + suffix.len() && name.starts_with(prefix) && name.ends_with(suffix) {
            res.push(join(dir, &name));
        }
    }
    res
}

pub fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

pub fn lexists(p: &str) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub fn human(n: f64) -> String {
    for (u, d) in [("GB", 1e9), ("MB", 1e6), ("KB", 1e3)] {
        if n >= d {
            return format!("{:.1} {}", n / d, u).replace(".0 ", " ");
        }
    }
    format!("{} bytes", n.trunc() as i64)
}

pub fn human_v(v: &Value) -> String {
    match v {
        Value::Number(n) => human(n.as_f64().unwrap_or(0.0)),
        Value::Bool(b) => human(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => match strip(s).parse::<f64>() {
            Ok(f) => human(f),
            Err(_) => String::new(),
        },
        _ => String::new(),
    }
}

pub fn gib(n: f64) -> String {
    if n >= 1073741824.0 {
        format!("{:.1} GB", n / 1073741824.0)
    } else {
        format!("{} MB", (n / 1048576.0).round_ties_even() as i64)
    }
}

pub fn norm_id(s: &str) -> String {
    let s = strip(s);
    let s = s.strip_suffix(".desktop").unwrap_or(s);
    s.to_lowercase()
}

pub fn norm_id_v(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => norm_id(s),
        Some(x) if truthy(x) => norm_id(&py_str(x)),
        _ => String::new(),
    }
}

pub fn as_str(v: Option<&Value>) -> &str {
    v.and_then(|x| x.as_str()).unwrap_or("")
}

pub fn or_str(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(x) => py_str(x),
        _ => String::new(),
    }
}

pub fn or_val(v: Option<&Value>, d: Value) -> Value {
    match v {
        Some(x) if truthy(x) => x.clone(),
        _ => d,
    }
}

pub fn get_or(o: &Obj, k: &str, d: Value) -> Value {
    o.get(k).cloned().unwrap_or(d)
}

pub fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    h.iter().map(|x| format!("{:08x}", x)).collect()
}

pub fn deb_arch() -> String {
    let m = machine();
    match m.as_str() {
        "x86_64" => "amd64".into(),
        "aarch64" => "arm64".into(),
        "riscv64" => "riscv64".into(),
        "armv7l" => "armhf".into(),
        "i686" => "i386".into(),
        _ => m,
    }
}

pub fn fp_arch() -> String {
    match deb_arch().as_str() {
        "amd64" => "x86_64".into(),
        "arm64" => "aarch64".into(),
        _ => machine(),
    }
}

pub fn capitalize(w: &str) -> String {
    let mut it = w.chars();
    match it.next() {
        Some(c) => {
            let mut s: String = c.to_uppercase().collect();
            s.push_str(&it.as_str().to_lowercase());
            s
        }
        None => String::new(),
    }
}

pub fn py_int(v: Option<&Value>) -> Option<i64> {
    match v {
        None | Some(Value::Null) => Some(0),
        Some(Value::Bool(b)) => Some(*b as i64),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Some(Value::String(s)) => {
            if s.is_empty() {
                Some(0)
            } else {
                strip(s).replace('_', "").parse::<i64>().ok()
            }
        }
        _ => None,
    }
}

pub fn int_or0(v: Option<&Value>) -> i64 {
    match v {
        Some(x) if truthy(x) => py_int(Some(x)).unwrap_or(0),
        _ => 0,
    }
}

#[derive(Clone, Copy)]
pub struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl std::hash::Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for b in bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

pub type FMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<Fnv>>;
