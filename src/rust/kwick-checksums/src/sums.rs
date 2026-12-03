use std::fs;

use serde_json::{json, Map, Value};

use crate::paths::{basename, join, lossy, normpath, os_bytes, py_space, py_strip, split_bytes, splitlines, to_path};

pub const ALGOS: [(&str, &str); 7] = [
    ("md5", "MD5"),
    ("sha1", "SHA-1"),
    ("sha256", "SHA-256"),
    ("sha512", "SHA-512"),
    ("sha3_256", "SHA3-256"),
    ("sha3_512", "SHA3-512"),
    ("blake2b", "BLAKE2b"),
];

pub const SUMS_LIMIT: u64 = 4 << 20;
pub const SUMS_FILES: usize = 32;
pub const LIST_LIMIT: usize = 5000;
pub const TEXT_LIMIT: usize = 8192;

pub type Hashes = Vec<(&'static str, String)>;

pub fn label(a: &str) -> &'static str {
    ALGOS.iter().find(|(id, _)| *id == a).map(|(_, l)| *l).unwrap_or("")
}

pub fn length(a: &str) -> Option<usize> {
    match a {
        "md5" => Some(32),
        "sha1" => Some(40),
        "sha256" | "sha3_256" => Some(64),
        "sha512" | "sha3_512" | "blake2b" => Some(128),
        _ => None,
    }
}

pub fn default_by_length(n: usize) -> Option<&'static str> {
    match n {
        32 => Some("md5"),
        40 => Some("sha1"),
        64 => Some("sha256"),
        128 => Some("sha512"),
        _ => None,
    }
}

pub fn algo_of_tag(tag: &str) -> Option<&'static str> {
    let key: String = tag.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect();
    Some(match key.as_str() {
        "md5" => "md5",
        "sha1" => "sha1",
        "sha256" | "sha2256" => "sha256",
        "sha512" | "sha2512" => "sha512",
        "sha3256" => "sha3_256",
        "sha3512" => "sha3_512",
        "b2" | "blake2b" | "blake2b512" | "blake2" => "blake2b",
        _ => return None,
    })
}

const TOKENS: [&str; 13] = ["md5", "sha1", "sha256", "sha512", "sha3256", "sha3-256", "sha3_256", "sha3512", "sha3-512", "sha3_512", "b2", "blake2", "blake2b"];
const DOT_TOKENS: [&str; 8] = ["md5", "sha1", "sha256", "sha512", "sha3-256", "sha3-512", "b2", "blake2b"];
const HINTS: [&str; 13] = ["sha3256", "sha3-256", "sha3_256", "sha3512", "sha3-512", "sha3_512", "sha256", "sha512", "sha1", "md5", "blake2b", "blake2", "b2"];

fn lit(s: &[u8], i: usize, l: &str) -> Option<usize> {
    let l = l.as_bytes();
    let e = i.checked_add(l.len())?;
    (e <= s.len() && s[i..e].eq_ignore_ascii_case(l)).then_some(e)
}

fn alts(s: &[u8], starts: &[usize], opts: &[&str]) -> Vec<usize> {
    let mut out = Vec::new();
    for &i in starts {
        for o in opts {
            if let Some(e) = lit(s, i, o) {
                if !out.contains(&e) {
                    out.push(e);
                }
            }
        }
    }
    out
}

fn opt(s: &[u8], starts: Vec<usize>, opts: &[&str]) -> Vec<usize> {
    let mut out = starts.clone();
    for e in alts(s, &starts, opts) {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

fn at_end(s: &[u8], ends: &[usize]) -> bool {
    ends.iter().any(|&i| i == s.len() || (i + 1 == s.len() && s[i] == b'\n'))
}

fn sums_suffix(rest: &str) -> bool {
    let s = rest.as_bytes();
    let p = alts(s, &[0], &TOKENS);
    let p = opt(s, p, &["sum", "sums"]);
    let p = opt(s, p, &[".txt", ".asc"]);
    at_end(s, &p)
}

fn sums_name(low: &str) -> bool {
    let s = low.as_bytes();
    let p = alts(s, &[0], &TOKENS);
    let p = alts(s, &p, &["sum", "sums"]);
    let p = opt(s, p, &[".txt", ".asc"]);
    if at_end(s, &p) {
        return true;
    }
    (0..=s.len()).any(|i| {
        if i > 0 && !matches!(s[i - 1], b'-' | b'_' | b'.') {
            return false;
        }
        let p = alts(s, &[i], &["checksum", "checksums"]);
        let p = opt(s, p, &[".txt", ".asc"]);
        at_end(s, &p)
    })
}

fn dotted_suffix(low: &str) -> bool {
    let s = low.as_bytes();
    (0..s.len()).filter(|&i| s[i] == b'.').any(|i| {
        let p = alts(s, &[i + 1], &DOT_TOKENS);
        let p = opt(s, p, &["sum", "sums"]);
        let p = opt(s, p, &[".txt"]);
        at_end(s, &p)
    })
}

pub fn algo_hint(filename: &str) -> Option<&'static str> {
    let s = filename.as_bytes();
    for i in 0..s.len() {
        for h in HINTS {
            if lit(s, i, h).is_some() {
                return algo_of_tag(h);
            }
        }
    }
    None
}

pub fn is_sums_file(name: &str, target: &str) -> bool {
    if name == target {
        return false;
    }
    if let Some(rest) = name.strip_prefix(target).and_then(|r| r.strip_prefix('.')) {
        if sums_suffix(rest) {
            return true;
        }
    }
    let low = name.to_lowercase();
    sums_name(&low) || dotted_suffix(&low)
}

pub fn sibling_sums(path: &[u8]) -> Vec<Vec<u8>> {
    let (d, target) = split_bytes(&crate::paths::abspath_bytes(path));
    let target = lossy(&target);
    let Ok(rd) = fs::read_dir(to_path(&d)) else { return Vec::new() };
    let mut names: Vec<Vec<u8>> = rd.filter_map(|e| e.ok()).map(|e| os_bytes(&e.file_name()).to_vec()).collect();
    names.sort();
    names.truncate(LIST_LIMIT);
    let mut found: Vec<(Vec<u8>, String)> = names.into_iter().map(|n| { let s = lossy(&n); (n, s) }).filter(|(_, s)| is_sums_file(s, &target)).collect();
    let prefix = format!("{}.", target);
    found.sort_by_cached_key(|(_, s)| (!s.starts_with(&prefix), s.to_lowercase()));
    found.into_iter().take(SUMS_FILES).map(|(n, _)| crate::paths::join_bytes(&d, &n)).collect()
}

fn same_file(entry_name: &str, sums_dir: &str, path: &str) -> u8 {
    let mut name = py_strip(entry_name);
    if let Some(r) = name.strip_prefix("./") {
        name = r;
    }
    if name.is_empty() {
        return 0;
    }
    if normpath(&join(sums_dir, name)) == normpath(path) {
        return 2;
    }
    if basename(&name.replace('\\', "/")) == basename(path) {
        1
    } else {
        0
    }
}

fn hex_len(b: &[u8]) -> usize {
    b.iter().take_while(|c| c.is_ascii_hexdigit()).count()
}

fn all_hex(s: &str) -> bool {
    (32..=128).contains(&s.len()) && hex_len(s.as_bytes()) == s.len()
}

fn bsd_line(line: &str) -> Option<(&str, &str, &str)> {
    let b = line.as_bytes();
    let t = b.iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')).count();
    if t == 0 {
        return None;
    }
    let after_tag = line[t..].trim_start_matches(py_space);
    let inner = after_tag.strip_prefix('(')?;
    let start = line.len() - inner.len();
    let close = line.rfind(')')?;
    if close <= start {
        return None;
    }
    let tail = line[close + 1..].trim_start_matches(py_space).strip_prefix('=')?.trim_start_matches(py_space);
    if !all_hex(tail) {
        return None;
    }
    Some((&line[..t], &line[start..close], tail))
}

fn gnu_line(line: &str) -> Option<(&str, &str)> {
    let b = line.as_bytes();
    let p = usize::from(b.first() == Some(&b'\\'));
    let h = hex_len(&b[p..]);
    if !(32..=128).contains(&h) {
        return None;
    }
    let i = p + h;
    let ws = b[i..].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
    if ws == 0 {
        return None;
    }
    let j = i + ws;
    let rest = &line[j..];
    let name = if rest.len() > 1 && rest.starts_with('*') {
        &rest[1..]
    } else if !rest.is_empty() {
        rest
    } else if ws >= 2 {
        &line[j - 1..]
    } else {
        return None;
    };
    Some((&line[p..i], name))
}

fn read_sums(sums_path: &[u8]) -> Option<String> {
    let p = to_path(sums_path);
    if fs::metadata(&p).ok()?.len() > SUMS_LIMIT {
        return None;
    }
    let data = fs::read(&p).ok()?;
    match String::from_utf8(data) {
        Ok(s) => Some(s),
        Err(e) => {
            let mut b = e.into_bytes();
            b.truncate(SUMS_LIMIT as usize);
            Some(String::from_utf8_lossy(&b).into_owned())
        }
    }
}

pub fn expected_from(sums_path: &[u8], path: &[u8], text: Option<&str>) -> Vec<(Option<&'static str>, String)> {
    let owned;
    let text = match text {
        Some(t) => t,
        None => match read_sums(sums_path) {
            Some(t) => {
                owned = t;
                owned.as_str()
            }
            None => return Vec::new(),
        },
    };
    let (sd, sn) = split_bytes(sums_path);
    let (sums_dir, sums_name) = (lossy(&sd), lossy(&sn));
    let path = lossy(path);
    let target = basename(&path);
    let dedicated = sums_name.starts_with(&format!("{}.", target));
    let hint = algo_hint(if dedicated { &sums_name[target.len()..] } else { &sums_name });
    let mut out: Vec<(Option<&'static str>, String, u8)> = Vec::new();
    let mut bare = Vec::new();
    for raw in splitlines(text) {
        let mut line = py_strip(raw);
        if let Some(r) = line.strip_prefix("- ") {
            line = r;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((tag, name, value)) = bsd_line(line) {
            let how = same_file(name, &sums_dir, &path);
            if how > 0 {
                out.push((algo_of_tag(tag).or(hint), value.to_ascii_lowercase(), how));
            }
            continue;
        }
        if let Some((value, name)) = gnu_line(line) {
            let mut name = name.to_string();
            if raw.starts_with('\\') {
                name = name.replace("\\n", "\n").replace("\\\\", "\\");
            }
            let how = same_file(&name, &sums_dir, &path);
            if how > 0 {
                out.push((hint, value.to_ascii_lowercase(), how));
            }
            continue;
        }
        if all_hex(line) {
            bare.push((hint, line.to_ascii_lowercase(), 2u8));
        }
    }
    if dedicated && out.is_empty() && bare.len() == 1 {
        out = bare;
    }
    let best = out.iter().map(|x| x.2).max().unwrap_or(0);
    let mut result: Vec<(Option<&'static str>, String)> = Vec::new();
    for (algo, value, how) in out {
        if how < best || default_by_length(value.len()).is_none() || result.iter().any(|(a, v)| *a == algo && *v == value) {
            continue;
        }
        result.push((algo, value));
    }
    result
}

fn get<'a>(hashes: &'a Hashes, a: &str) -> Option<&'a str> {
    hashes.iter().find(|(k, _)| *k == a).map(|(_, v)| v.as_str())
}

pub fn verify(expected: &str, hashes: &Hashes, hint: Option<&'static str>) -> (bool, Option<&'static str>) {
    let value = expected.to_lowercase();
    let mut order: Vec<&'static str> = hint.into_iter().collect();
    order.extend(ALGOS.iter().map(|(a, _)| *a).filter(|a| Some(*a) != hint));
    for a in order {
        if let Some(h) = get(hashes, a) {
            if !h.is_empty() && h.chars().count() == value.chars().count() && h == value {
                return (true, Some(a));
            }
        }
    }
    if let Some(h) = hint {
        if length(h) == Some(value.chars().count()) {
            return (false, Some(h));
        }
    }
    (false, default_by_length(value.chars().count()))
}

pub struct Check {
    pub source: String,
    pub algo: &'static str,
    pub ok: bool,
    pub expected: String,
}

impl Check {
    pub fn to_value(&self) -> Value {
        json!({"source": self.source, "algo": self.algo, "label": label(self.algo), "ok": self.ok, "expected": self.expected})
    }
}

pub fn checks_for(path: &[u8], hashes: &Hashes, sums: Option<Vec<Vec<u8>>>) -> Vec<Check> {
    let mut out = Vec::new();
    for s in sums.unwrap_or_else(|| sibling_sums(path)) {
        for (hint, value) in expected_from(&s, path, None) {
            let (ok, algo) = verify(&value, hashes, hint);
            let Some(algo) = algo else { continue };
            out.push(Check { source: basename(&lossy(&s)).to_string(), algo, ok, expected: value });
        }
    }
    out
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let data = s.trim_end_matches('=');
    let have = s.len() - data.len();
    let d = data.len();
    let pad = have + (4 - (d + have) % 4) % 4;
    let ok = match d % 4 {
        0 => pad == 0,
        2 => pad == 2,
        3 => pad == 1,
        _ => false,
    };
    if !ok {
        return None;
    }
    let mut out = Vec::with_capacity(d * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in data.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn sri(t: &str) -> Option<String> {
    let s = t.as_bytes();
    let e = lit(s, 0, "sha256-").or_else(|| lit(s, 0, "sha512-"))?;
    let body = &t[e..];
    let n = body.bytes().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'_' | b'-')).count();
    let eq = body[n..].bytes().take_while(|&c| c == b'=').count();
    if n == 0 || eq > 2 || n + eq != body.len() {
        return None;
    }
    let b64: String = body.chars().map(|c| match c {
        '-' => '+',
        '_' => '/',
        c => c,
    }).collect();
    let raw = b64_decode(&b64)?;
    Some(raw.iter().map(|b| format!("{:02x}", b)).collect())
}

fn is_lower_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn strip_prefix_label(t: &str) -> Option<&str> {
    let b = t.as_bytes();
    if !b.first()?.is_ascii_alphabetic() {
        return None;
    }
    let r = b.iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')).count();
    if !(2..=16).contains(&r) {
        return None;
    }
    let after = t[r..].trim_start_matches(py_space);
    let after = after.strip_prefix(':').or_else(|| after.strip_prefix('='))?;
    if is_lower_hex(&t[..r].to_ascii_lowercase()) {
        return None;
    }
    Some(after.trim_start_matches(py_space))
}

pub fn candidates(text: &str) -> Vec<String> {
    let stripped = py_strip(text);
    let t = match stripped.char_indices().nth(TEXT_LIMIT) {
        Some((i, _)) => &stripped[..i],
        None => stripped,
    };
    if t.is_empty() {
        return Vec::new();
    }
    let nows: String = t.chars().filter(|c| !py_space(*c)).collect();
    if let Some(v) = sri(&nows) {
        return vec![v];
    }
    let t = strip_prefix_label(t).unwrap_or(t);
    let compact: String = t.chars().filter(|c| !py_space(*c) && *c != ':' && *c != '-').collect::<String>().to_lowercase();
    if is_lower_hex(&compact) && default_by_length(compact.len()).is_some() {
        return vec![compact];
    }
    let mut out: Vec<String> = Vec::new();
    let b = t.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_hexdigit() {
            let n = hex_len(&b[i..]);
            if (32..=128).contains(&n) {
                let v = t[i..i + n].to_ascii_lowercase();
                if default_by_length(n).is_some() && !out.contains(&v) {
                    out.push(v);
                }
            }
            i += n;
        } else {
            i += 1;
        }
    }
    out
}

pub fn kinds_for(len: usize) -> Vec<&'static str> {
    ALGOS.iter().filter(|(a, _)| length(a) == Some(len)).map(|(_, l)| *l).collect()
}

pub fn match_expected(text: &str, files: &[Value]) -> Value {
    let cands = candidates(text);
    if py_strip(text).is_empty() {
        return json!({"status": "empty"});
    }
    if cands.is_empty() {
        return json!({"status": "invalid"});
    }
    let empty = Map::new();
    for v in &cands {
        for (i, f) in files.iter().enumerate() {
            let hashes = f.get("hashes").and_then(Value::as_object).unwrap_or(&empty);
            for (a, l) in ALGOS {
                if hashes.get(a).and_then(Value::as_str) == Some(v.as_str()) {
                    let name = f.get("name").cloned().unwrap_or_else(|| json!(""));
                    return json!({"status": "match", "algo": a, "label": l, "file": i, "name": name, "value": v});
                }
            }
        }
    }
    let pending = files.iter().any(|f| matches!(f.get("state").and_then(Value::as_str), Some("waiting" | "hashing")));
    json!({"status": if pending { "pending" } else { "nomatch" }, "kinds": kinds_for(cands[0].chars().count()), "value": cands[0]})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_hints() {
        assert_eq!(algo_of_tag("SHA3-256"), Some("sha3_256"));
        assert_eq!(algo_of_tag("BLAKE2b-512"), Some("blake2b"));
        assert_eq!(algo_of_tag("SHA2-256"), Some("sha256"));
        assert_eq!(algo_of_tag("crc32"), None);
        assert_eq!(algo_hint("SHA512SUMS"), Some("sha512"));
        assert_eq!(algo_hint(".sha3-512"), Some("sha3_512"));
        assert_eq!(algo_hint("B2SUMS"), Some("blake2b"));
        assert_eq!(algo_hint("Fedora-CHECKSUM"), None);
        assert_eq!(algo_hint("x.sha256sum"), Some("sha256"));
    }

    #[test]
    fn sums_file_names() {
        assert!(!is_sums_file("SHA256SUMS", "SHA256SUMS"));
        assert!(is_sums_file("SHA256SUMS", "x.iso"));
        assert!(is_sums_file("x.iso.sha256sum", "x.iso"));
        assert!(is_sums_file("x.iso.SHA3_512", "x.iso"));
        assert!(is_sums_file("release.md5", "x.iso"));
        assert!(is_sums_file("Fedora-CHECKSUM", "x.iso"));
        assert!(is_sums_file("checksums.txt", "x.iso"));
        assert!(is_sums_file("SHA512SUMS.asc", "x.iso"));
        assert!(is_sums_file("b2sums.txt", "x.iso"));
        assert!(is_sums_file("a.sha3-256sums.txt", "x.iso"));
        assert!(!is_sums_file("x.iso.sig", "x.iso"));
        assert!(!is_sums_file("readme.txt", "x.iso"));
        assert!(!is_sums_file("mychecksum", "x.iso"));
        assert!(!is_sums_file("sha256", "x.iso"));
        assert!(!is_sums_file("a.sha3_256", "x.iso"));
    }

    #[test]
    fn line_parsers() {
        let h = "a".repeat(64);
        assert_eq!(bsd_line(&format!("SHA256 (a (1).iso) = {}", h)), Some(("SHA256", "a (1).iso", h.as_str())));
        assert_eq!(bsd_line(&format!("SHA256(x)={}", h)), Some(("SHA256", "x", h.as_str())));
        assert_eq!(bsd_line(&format!("SHA256 () = {}", h)), None);
        assert_eq!(bsd_line(&format!("SHA256 (x) = {}0", "a".repeat(128))), None);
        assert_eq!(gnu_line(&format!("{} *a b", h)), Some((h.as_str(), "a b")));
        assert_eq!(gnu_line(&format!("\\{}  x\\ny", h)), Some((h.as_str(), "x\\ny")));
        assert_eq!(gnu_line(&format!("{} *", h)), Some((h.as_str(), "*")));
        assert_eq!(gnu_line(&format!("{}x  y", h)), None);
        assert_eq!(gnu_line(&format!("{}  y", "a".repeat(31))), None);
    }

    #[test]
    fn candidate_forms() {
        let h = "ab".repeat(32);
        assert_eq!(candidates(&format!("sha256:{}", h)), vec![h.clone()]);
        assert_eq!(candidates(&format!("SHA256 = {}", h.to_uppercase())), vec![h.clone()]);
        assert_eq!(candidates(&format!("deadbeef: {}", h)), vec![h.clone()]);
        assert_eq!(candidates(&format!("deadbeef: {}", &h[..62])), Vec::<String>::new());
        assert_eq!(candidates(&format!("x {} y {} z {}", h, h, "c".repeat(40))), vec![h.clone(), "c".repeat(40)]);
        assert_eq!(candidates(&"a".repeat(129)), Vec::<String>::new());
        assert_eq!(candidates("sha256-AAAA"), vec!["000000".to_string()]);
        assert_eq!(candidates("sha256-A"), Vec::<String>::new());
        assert_eq!(candidates("sha512-q83vEjRWeJA="), vec!["abcdef1234567890".to_string()]);
        assert_eq!(candidates("sha512-q83vEjRWeJA"), vec!["abcdef1234567890".to_string()]);
        assert_eq!(candidates("sha512-q83vEjRWeJA=="), Vec::<String>::new());
        assert_eq!(candidates("   "), Vec::<String>::new());
    }
}
