use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

pub fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

pub fn py_strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            '\r' => {
                out.push(&s[start..i]);
                start = i + 1;
                if let Some(&(_, '\n')) = it.peek() {
                    it.next();
                    start += 1;
                }
            }
            _ => {}
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

pub fn normpath_bytes(p: &[u8]) -> Vec<u8> {
    if p.is_empty() {
        return b".".to_vec();
    }
    let initial = if p.starts_with(b"//") && !p.starts_with(b"///") {
        2
    } else if p.starts_with(b"/") {
        1
    } else {
        0
    };
    let mut comps: Vec<&[u8]> = Vec::new();
    for c in p.split(|&b| b == b'/') {
        if c.is_empty() || c == b"." {
            continue;
        }
        if c != b".." || (initial == 0 && comps.is_empty()) || comps.last() == Some(&&b".."[..]) {
            comps.push(c);
        } else if !comps.is_empty() {
            comps.pop();
        }
    }
    let mut out = vec![b'/'; initial];
    out.extend_from_slice(&comps.join(&b'/'));
    if out.is_empty() {
        b".".to_vec()
    } else {
        out
    }
}

pub fn normpath(p: &str) -> String {
    String::from_utf8_lossy(&normpath_bytes(p.as_bytes())).into_owned()
}

pub fn join_bytes(a: &[u8], b: &[u8]) -> Vec<u8> {
    if b.starts_with(b"/") {
        return b.to_vec();
    }
    let mut out = a.to_vec();
    if !out.is_empty() && !out.ends_with(b"/") {
        out.push(b'/');
    }
    out.extend_from_slice(b);
    out
}

pub fn join(a: &str, b: &str) -> String {
    String::from_utf8_lossy(&join_bytes(a.as_bytes(), b.as_bytes())).into_owned()
}

pub fn abspath_bytes(p: &[u8]) -> Vec<u8> {
    if p.starts_with(b"/") {
        return normpath_bytes(p);
    }
    let cwd = std::env::current_dir().map(|d| d.into_os_string().into_vec()).unwrap_or_else(|_| b"/".to_vec());
    normpath_bytes(&join_bytes(&cwd, p))
}

pub fn basename(p: &str) -> &str {
    match p.rfind('/') {
        Some(i) => &p[i + 1..],
        None => p,
    }
}

pub fn split_bytes(p: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let i = p.iter().rposition(|&b| b == b'/').map(|i| i + 1).unwrap_or(0);
    let mut head = p[..i].to_vec();
    if !head.is_empty() && head.iter().any(|&b| b != b'/') {
        while head.ends_with(b"/") {
            head.pop();
        }
    }
    (head, p[i..].to_vec())
}

pub fn to_path(b: &[u8]) -> PathBuf {
    PathBuf::from(OsString::from_vec(b.to_vec()))
}

pub fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

pub fn os_bytes(s: &std::ffi::OsStr) -> &[u8] {
    s.as_bytes()
}

fn hexval(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|v| v as u8)
}

pub fn unquote(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let n = rest.bytes().take_while(|b| b.is_ascii()).count();
        if n == 0 {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let run = rest[..n].as_bytes();
        let mut bytes = Vec::with_capacity(run.len());
        let mut i = 0;
        while i < run.len() {
            if run[i] == b'%' {
                if let (Some(h), Some(l)) = (run.get(i + 1).copied().and_then(hexval), run.get(i + 2).copied().and_then(hexval)) {
                    bytes.push(h * 16 + l);
                    i += 3;
                    continue;
                }
            }
            bytes.push(run[i]);
            i += 1;
        }
        out.push_str(&String::from_utf8_lossy(&bytes));
        rest = &rest[n..];
    }
    out
}

pub enum Local {
    Remote,
    Path(Vec<u8>),
}

fn has_scheme(arg: &[u8]) -> bool {
    if arg.first().map_or(true, |c| !c.is_ascii_alphabetic()) {
        return false;
    }
    let n = arg.iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-')).count();
    arg[n..].starts_with(b"://")
}

pub fn local_path(arg: &[u8]) -> Local {
    if let Some(rest) = arg.strip_prefix(b"file://") {
        let rest: String = String::from_utf8_lossy(rest).chars().filter(|c| !matches!(c, '\t' | '\r' | '\n')).collect();
        let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let netloc = &rest[..cut];
        let mut path = &rest[cut..];
        if let Some(i) = path.find('#') {
            path = &path[..i];
        }
        if let Some(i) = path.find('?') {
            path = &path[..i];
        }
        if !netloc.is_empty() && netloc != "localhost" {
            return Local::Remote;
        }
        return Local::Path(unquote(path).into_bytes());
    }
    if has_scheme(arg) {
        return Local::Remote;
    }
    Local::Path(abspath_bytes(arg))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lp(s: &str) -> Option<String> {
        match local_path(s.as_bytes()) {
            Local::Remote => None,
            Local::Path(p) => Some(lossy(&p)),
        }
    }

    #[test]
    fn normalizes_like_posixpath() {
        assert_eq!(normpath("/a//b/./c/../d/"), "/a/b/d");
        assert_eq!(normpath("//a/b"), "//a/b");
        assert_eq!(normpath("///a/b"), "/a/b");
        assert_eq!(normpath("/.."), "/");
        assert_eq!(normpath("../a/.."), "..");
        assert_eq!(normpath(""), ".");
        assert_eq!(normpath("a/../.."), "..");
        assert_eq!(join("/x", "/y"), "/y");
        assert_eq!(join("/x/", "y"), "/x/y");
        assert_eq!(split_bytes(b"/a/b"), (b"/a".to_vec(), b"b".to_vec()));
        assert_eq!(split_bytes(b"/b"), (b"/".to_vec(), b"b".to_vec()));
        assert_eq!(split_bytes(b"b"), (b"".to_vec(), b"b".to_vec()));
    }

    #[test]
    fn file_uris_and_schemes() {
        assert_eq!(lp("file:///tmp/a%20b.bin").as_deref(), Some("/tmp/a b.bin"));
        assert_eq!(lp("file://localhost/x?y#z").as_deref(), Some("/x"));
        assert_eq!(lp("file:///%C3%A9").as_deref(), Some("/\u{e9}"));
        assert_eq!(lp("file:///%C3").as_deref(), Some("/\u{fffd}"));
        assert_eq!(lp("file:///a%zz%4").as_deref(), Some("/a%zz%4"));
        assert_eq!(lp("file://host/x"), None);
        assert_eq!(lp("smb://host/share/x"), None);
        assert_eq!(lp("sftp://host/x"), None);
        assert_eq!(lp("/a/./b/../c").as_deref(), Some("/a/c"));
        assert!(lp("rel").unwrap().ends_with("/rel"));
        assert!(lp("a:b").unwrap().ends_with("/a:b"));
    }

    #[test]
    fn python_lines_and_spaces() {
        assert_eq!(splitlines("a\r\nb\rc\nd\x0be\u{2028}f\n"), vec!["a", "b", "c", "d", "e", "f"]);
        assert_eq!(splitlines("a\n\nb"), vec!["a", "", "b"]);
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(py_strip("\x1f\u{a0} x \t"), "x");
    }
}
