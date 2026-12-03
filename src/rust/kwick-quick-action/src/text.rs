use crate::tables;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::sync::OnceLock;

pub fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | '\x1c'..='\x20' | '\u{85}' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}')
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

pub fn split_ws(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|t| !t.is_empty()).collect()
}

pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') {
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
            '\x00'..='\x1f' | '\x7f'..='\u{9f}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' => '?',
            _ => c,
        })
        .collect()
}

pub fn lossy(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

pub fn basename(p: &OsStr) -> &OsStr {
    let b = p.as_bytes();
    match b.iter().rposition(|c| *c == b'/') {
        Some(i) => OsStr::from_bytes(&b[i + 1..]),
        None => p,
    }
}

pub fn dirname(p: &OsStr) -> OsString {
    let b = p.as_bytes();
    match b.iter().rposition(|c| *c == b'/') {
        None => OsString::new(),
        Some(i) => {
            let head = &b[..=i];
            let t: &[u8] = {
                let mut e = head.len();
                while e > 0 && head[e - 1] == b'/' {
                    e -= 1;
                }
                &head[..e]
            };
            OsString::from_vec(if t.is_empty() { head.to_vec() } else { t.to_vec() })
        }
    }
}

pub fn join(a: &OsStr, b: &OsStr) -> OsString {
    let bb = b.as_bytes();
    if bb.starts_with(b"/") || a.is_empty() {
        return b.to_os_string();
    }
    let mut v = a.as_bytes().to_vec();
    if !v.ends_with(b"/") {
        v.push(b'/');
    }
    v.extend_from_slice(bb);
    OsString::from_vec(v)
}

pub fn splitext(p: &[u8]) -> (&[u8], &[u8]) {
    let sep = p.iter().rposition(|c| *c == b'/').map(|i| i + 1).unwrap_or(0);
    let dot = match p.iter().rposition(|c| *c == b'.') {
        Some(d) if d >= sep => d,
        _ => return (p, &p[p.len()..]),
    };
    if p[sep..dot].iter().all(|c| *c == b'.') {
        return (p, &p[p.len()..]);
    }
    (&p[..dot], &p[dot..])
}

pub fn normpath(p: &[u8]) -> Vec<u8> {
    if p.is_empty() {
        return b".".to_vec();
    }
    let initial = if p.starts_with(b"//") && !p.starts_with(b"///") { 2 } else if p.starts_with(b"/") { 1 } else { 0 };
    let mut parts: Vec<&[u8]> = Vec::new();
    for comp in p.split(|c| *c == b'/') {
        if comp.is_empty() || comp == b"." {
            continue;
        }
        if comp == b".." && (initial == 0 && parts.is_empty() || parts.last() == Some(&&b".."[..])) {
            parts.push(comp);
            continue;
        }
        if comp == b".." {
            parts.pop();
            continue;
        }
        parts.push(comp);
    }
    let mut out = vec![b'/'; initial];
    out.extend_from_slice(&parts.join(&b'/'));
    if out.is_empty() {
        out.push(b'.');
    }
    out
}

pub fn abspath(p: &OsStr) -> OsString {
    let joined = if p.as_bytes().starts_with(b"/") {
        p.to_os_string()
    } else {
        let cwd = std::env::current_dir().map(|d| d.into_os_string()).unwrap_or_default();
        join(&cwd, p)
    };
    OsString::from_vec(normpath(joined.as_bytes()))
}

fn digit_value(c: char) -> Option<u32> {
    let cp = c as u32;
    for z in tables::DIGIT_ZEROS {
        if cp >= *z && cp < z + 10 {
            return Some(cp - z);
        }
    }
    None
}

pub fn casefold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match tables::FOLD.binary_search_by_key(&(c as u32), |(k, _)| *k) {
            Ok(i) => out.push_str(tables::FOLD[i].1),
            Err(_) => out.extend(c.to_lowercase()),
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Num(Vec<u8>),
}

fn cmp_num(a: &[u8], b: &[u8]) -> Ordering {
    let ta: &[u8] = &a[a.iter().position(|d| *d != 0).unwrap_or(a.len())..];
    let tb: &[u8] = &b[b.iter().position(|d| *d != 0).unwrap_or(b.len())..];
    ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb))
}

impl PartialOrd for Part {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Part {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Part::Text(a), Part::Text(b)) => a.cmp(b),
            (Part::Num(a), Part::Num(b)) => cmp_num(a, b),
            (Part::Text(_), Part::Num(_)) => Ordering::Less,
            (Part::Num(_), Part::Text(_)) => Ordering::Greater,
        }
    }
}

pub fn natural_key(name: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut num: Option<Vec<u8>> = None;
    for c in name.chars() {
        match digit_value(c) {
            Some(d) => {
                if num.is_none() {
                    out.push(Part::Text(casefold(&std::mem::take(&mut text))));
                    num = Some(Vec::new());
                }
                if let Some(n) = num.as_mut() {
                    n.push(d as u8);
                }
            }
            None => {
                if let Some(n) = num.take() {
                    out.push(Part::Num(n));
                }
                text.push(c);
            }
        }
    }
    match num {
        Some(n) => {
            out.push(Part::Num(n));
            out.push(Part::Text(String::new()));
        }
        None => out.push(Part::Text(casefold(&text))),
    }
    out
}

pub fn natural_sorted(paths: &[OsString]) -> Vec<OsString> {
    let mut keyed: Vec<(Vec<Part>, String, String, OsString)> = paths
        .iter()
        .map(|p| {
            let b = lossy(basename(p));
            (natural_key(&b), b, lossy(p), p.clone())
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)).then_with(|| a.2.cmp(&b.2)));
    keyed.into_iter().map(|k| k.3).collect()
}

struct MimeDb {
    strict: HashMap<String, String>,
    common: HashMap<String, String>,
}

const KNOWN: [&str; 9] = [
    "/etc/mime.types",
    "/etc/httpd/mime.types",
    "/etc/httpd/conf/mime.types",
    "/etc/apache/mime.types",
    "/etc/apache2/mime.types",
    "/usr/local/etc/httpd/conf/mime.types",
    "/usr/local/lib/netscape/mime.types",
    "/usr/local/etc/httpd/conf/mime.types",
    "/usr/local/etc/mime.types",
];

fn db() -> &'static MimeDb {
    static DB: OnceLock<MimeDb> = OnceLock::new();
    DB.get_or_init(|| {
        let mut strict: HashMap<String, String> = tables::STRICT.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let common = tables::COMMON.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        for f in KNOWN {
            if !std::path::Path::new(f).is_file() {
                continue;
            }
            let Ok(b) = std::fs::read(f) else { continue };
            let text = String::from_utf8_lossy(&b);
            for line in text.split_inclusive('\n') {
                let mut words = split_ws(line);
                if let Some(i) = words.iter().position(|w| w.starts_with('#')) {
                    words.truncate(i);
                }
                if words.len() < 2 {
                    continue;
                }
                for suff in &words[1..] {
                    strict.insert(format!(".{suff}"), words[0].to_string());
                }
            }
        }
        MimeDb { strict, common }
    })
}

fn split_text_ext(p: &str) -> (String, String) {
    let (a, b) = splitext(p.as_bytes());
    (String::from_utf8_lossy(a).into_owned(), String::from_utf8_lossy(b).into_owned())
}

fn guess_file_type(path: &str) -> Option<String> {
    let (mut base, mut ext) = split_text_ext(path);
    loop {
        let low = ext.to_lowercase();
        let Some((_, to)) = tables::SUFFIX.iter().find(|(k, _)| *k == low) else { break };
        let (b, e) = split_text_ext(&format!("{base}{to}"));
        base = b;
        ext = e;
    }
    if tables::ENCODINGS.contains(&ext.as_str()) {
        let (_, e) = split_text_ext(&base);
        ext = e;
    }
    let ext = ext.to_lowercase();
    let d = db();
    d.strict.get(&ext).or_else(|| d.common.get(&ext)).cloned()
}

const USES_PARAMS: [&str; 16] = ["", "ftp", "hdl", "prospero", "http", "imap", "https", "shttp", "rtsp", "rtsps", "rtspu", "sip", "sips", "mms", "sftp", "tel"];

pub fn guess_type(url: &str) -> Option<String> {
    let cleaned: String = url.trim_start_matches(|c: char| (c as u32) <= 0x20).chars().filter(|c| !matches!(c, '\t' | '\r' | '\n')).collect();
    let mut scheme = String::new();
    let mut rest = cleaned.as_str();
    if let Some(i) = cleaned.find(':') {
        let head = &cleaned[..i];
        if i > 0 && head.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && head.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
            scheme = head.to_ascii_lowercase();
            rest = &cleaned[i + 1..];
        }
    }
    if scheme.chars().count() <= 1 {
        return guess_file_type(url);
    }
    let mut r = rest.to_string();
    if r.starts_with("//") {
        let after = &r[2..];
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        r = after[end..].to_string();
    }
    if let Some(i) = r.find('#') {
        r.truncate(i);
    }
    if let Some(i) = r.find('?') {
        r.truncate(i);
    }
    if USES_PARAMS.contains(&scheme.as_str()) {
        let from = r.rfind('/').unwrap_or(0);
        if let Some(i) = r[from..].find(';') {
            r.truncate(from + i);
        }
    }
    if scheme == "data" {
        let comma = r.find(',')?;
        let semi = r[..comma].find(';');
        let t = match semi {
            Some(s) => &r[..s],
            None => &r[..comma],
        };
        return Some(if t.contains('=') || !t.contains('/') { "text/plain".to_string() } else { t.to_string() });
    }
    guess_file_type(&r)
}
