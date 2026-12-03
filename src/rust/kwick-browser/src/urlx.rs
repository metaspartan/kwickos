#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Search(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    pub scheme: String,
    pub host: String,
    pub port: Option<u16>,
    pub rest: String,
}

const DIRECT_SCHEMES: &[&str] = &["http", "https", "file", "about", "kwick", "view-source", "data", "blob", "ftp", "mailto"];

pub fn parse(url: &str) -> Option<Parts> {
    let (scheme, after) = url.split_once("://")?;
    if scheme.is_empty() || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') {
        return None;
    }
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let authority = &after[..end];
    let rest = after[end..].to_string();
    let hostport = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let (host, port) = if let Some(stripped) = hostport.strip_prefix('[') {
        let close = stripped.find(']')?;
        let host = &stripped[..close];
        let tail = &stripped[close + 1..];
        let port = match tail.strip_prefix(':') {
            Some(p) if !p.is_empty() => Some(p.parse().ok()?),
            _ => None,
        };
        (format!("[{host}]"), port)
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => (h.to_string(), Some(p.parse().ok()?)),
            Some((h, "")) => (h.to_string(), None),
            _ => (hostport.to_string(), None),
        }
    };
    Some(Parts { scheme: scheme.to_ascii_lowercase(), host: host.to_ascii_lowercase(), port, rest })
}

pub fn host(url: &str) -> String {
    parse(url).map(|p| p.host).unwrap_or_default()
}

pub fn origin(url: &str) -> String {
    match parse(url) {
        Some(p) if !p.host.is_empty() => match p.port {
            Some(port) => format!("{}://{}:{}", p.scheme, p.host, port),
            None => format!("{}://{}", p.scheme, p.host),
        },
        _ => String::new(),
    }
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().map(|n| n < 256).unwrap_or(false))
}

fn plausible_host(h: &str) -> bool {
    if h.is_empty() || h.len() > 253 {
        return false;
    }
    if h == "localhost" || h.ends_with(".localhost") || is_ipv4(h) {
        return true;
    }
    if h.starts_with('[') && h.ends_with(']') {
        return h[1..h.len() - 1].chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') && h.contains(':');
    }
    let labels: Vec<&str> = h.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    for l in &labels {
        if l.is_empty() || l.len() > 63 || l.starts_with('-') || l.ends_with('-') {
            return false;
        }
        if !l.chars().all(|c| c.is_alphanumeric() || c == '-') {
            return false;
        }
    }
    let tld = labels[labels.len() - 1];
    tld.len() >= 2 && tld.chars().all(|c| c.is_alphabetic()) || tld.starts_with("xn--")
}

pub fn classify(input: &str) -> Option<Target> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(q) = t.strip_prefix('?') {
        let q = q.trim();
        return if q.is_empty() { None } else { Some(Target::Search(q.to_string())) };
    }
    if t.chars().any(char::is_whitespace) {
        return Some(Target::Search(t.to_string()));
    }
    let lower = t.to_ascii_lowercase();
    if let Some((scheme, _)) = lower.split_once(':') {
        if DIRECT_SCHEMES.contains(&scheme) && (lower.contains("://") || matches!(scheme, "about" | "kwick" | "view-source" | "data" | "mailto")) {
            if (scheme == "http" || scheme == "https") && parse(t).map(|p| p.host.is_empty()).unwrap_or(true) {
                return Some(Target::Search(t.to_string()));
            }
            return Some(Target::Url(t.to_string()));
        }
    }
    if t.starts_with('/') {
        return Some(Target::Url(format!("file://{t}")));
    }
    if let Some(rest) = t.strip_prefix("~/") {
        return Some(Target::Url(format!("file://{}/{}", crate::paths::home_dir().display(), rest)));
    }
    let auth_end = t.find(['/', '?', '#']).unwrap_or(t.len());
    if t[..auth_end].contains('@') {
        return Some(Target::Search(t.to_string()));
    }
    let probe = format!("http://{t}");
    if let Some(p) = parse(&probe) {
        if plausible_host(&p.host) {
            let local = p.host == "localhost" || p.host.ends_with(".localhost") || is_ipv4(&p.host) || p.host.starts_with('[') || p.host.ends_with(".local") || p.host.ends_with(".lan") || p.host.ends_with(".home.arpa");
            let scheme = if local { "http" } else { "https" };
            return Some(Target::Url(format!("{scheme}://{t}")));
        }
    }
    Some(Target::Search(t.to_string()))
}

pub fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn fill_template(template: &str, query: &str) -> String {
    template.replace("{q}", &encode_component(query))
}

pub fn dedupe_key(url: &str) -> String {
    let mut u = url.trim().to_ascii_lowercase();
    for p in ["https://", "http://"] {
        if let Some(r) = u.strip_prefix(p) {
            u = r.to_string();
            break;
        }
    }
    if let Some(r) = u.strip_prefix("www.") {
        u = r.to_string();
    }
    while u.ends_with('/') {
        u.pop();
    }
    u
}

pub fn display_host(url: &str) -> String {
    let h = host(url);
    h.strip_prefix("www.").map(str::to_string).unwrap_or(h)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Navigate,
    Search,
    Bookmark,
    History,
    Remote,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub kind: Kind,
    pub title: String,
    pub url: String,
    pub score: f64,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub url: String,
    pub title: String,
    pub visits: i64,
    pub last_visit: i64,
    pub bookmarked: bool,
}

fn word_prefix(hay: &str, needle: &str) -> bool {
    hay.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(needle))
}

pub fn score_entry(query: &str, e: &Entry, now: i64) -> Option<f64> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let key = dedupe_key(&e.url);
    let title = e.title.to_lowercase();
    let host = display_host(&e.url);
    let mut s = if host.starts_with(&q) {
        100.0
    } else if key.starts_with(&q) {
        90.0
    } else if word_prefix(&title, &q) {
        60.0
    } else if key.contains(&q) {
        40.0
    } else if title.contains(&q) {
        30.0
    } else {
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.len() > 1 && words.iter().all(|w| title.contains(w) || key.contains(w)) {
            25.0
        } else {
            return None;
        }
    };
    s += (e.visits.max(0) as f64 + 1.0).ln() * 8.0;
    let age_days = ((now - e.last_visit).max(0) as f64) / 86400.0;
    s += 12.0 / (1.0 + age_days / 7.0);
    if e.bookmarked {
        s += 20.0;
    }
    if key.len() > host.len() + 1 && host.starts_with(&q) {
        s -= ((key.len() - host.len()) as f64).min(30.0) * 0.3;
    }
    Some(s)
}

pub fn suggestions(query: &str, entries: &[Entry], remote: &[String], search_template: &str, now: i64, limit: usize) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let q = query.trim();
    if q.is_empty() {
        return out;
    }
    let target = classify(q);
    match &target {
        Some(Target::Url(u)) => out.push(Suggestion { kind: Kind::Navigate, title: u.clone(), url: u.clone(), score: 1000.0 }),
        Some(Target::Search(s)) => out.push(Suggestion { kind: Kind::Search, title: s.clone(), url: fill_template(search_template, s), score: 900.0 }),
        None => {}
    }
    let mut local: Vec<Suggestion> = entries
        .iter()
        .filter_map(|e| {
            score_entry(q, e, now).map(|score| Suggestion {
                kind: if e.bookmarked { Kind::Bookmark } else { Kind::History },
                title: if e.title.is_empty() { e.url.clone() } else { e.title.clone() },
                url: e.url.clone(),
                score,
            })
        })
        .collect();
    local.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let mut seen: Vec<String> = out.iter().map(|s| dedupe_key(&s.url)).collect();
    for s in local {
        let k = dedupe_key(&s.url);
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        out.push(s);
        if out.len() >= limit.saturating_sub(3).max(4) {
            break;
        }
    }
    let ql = q.to_lowercase();
    let mut remote_seen = vec![ql.clone()];
    for r in remote {
        let rl = r.trim().to_lowercase();
        if rl.is_empty() || remote_seen.contains(&rl) {
            continue;
        }
        remote_seen.push(rl);
        if out.len() >= limit {
            break;
        }
        out.push(Suggestion { kind: Kind::Remote, title: r.trim().to_string(), url: fill_template(search_template, r.trim()), score: 0.0 });
    }
    out.truncate(limit);
    out
}

pub fn parse_remote_suggestions(body: &str) -> Vec<String> {
    let v: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    match &v {
        serde_json::Value::Array(a) if a.len() >= 2 && a[1].is_array() => {
            for s in a[1].as_array().into_iter().flatten() {
                if let Some(s) = s.as_str() {
                    out.push(s.to_string());
                }
            }
        }
        serde_json::Value::Array(a) => {
            for item in a {
                if let Some(p) = item.get("phrase").and_then(|p| p.as_str()) {
                    out.push(p.to_string());
                }
            }
        }
        serde_json::Value::Object(_) => {
            if let Some(items) = v.pointer("/data/items").and_then(|i| i.as_array()) {
                for it in items {
                    if let Some(s) = it.get("value").and_then(|s| s.as_str()) {
                        out.push(s.to_string());
                    }
                }
            }
        }
        _ => {}
    }
    out.truncate(8);
    out
}

#[derive(Debug, Clone, Copy)]
pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    pub search: &'static str,
    pub suggest: &'static str,
}

pub const ENGINES: &[Engine] = &[
    Engine { id: "duckduckgo", name: "DuckDuckGo", search: "https://duckduckgo.com/?q={q}", suggest: "https://duckduckgo.com/ac/?q={q}&type=list" },
    Engine { id: "startpage", name: "Startpage", search: "https://www.startpage.com/do/search?q={q}", suggest: "https://www.startpage.com/osuggestions?q={q}" },
    Engine { id: "brave", name: "Brave Search", search: "https://search.brave.com/search?q={q}", suggest: "https://search.brave.com/api/suggest?q={q}" },
    Engine { id: "ecosia", name: "Ecosia", search: "https://www.ecosia.org/search?q={q}", suggest: "https://ac.ecosia.org/autocomplete?q={q}&type=list" },
    Engine { id: "mojeek", name: "Mojeek", search: "https://www.mojeek.com/search?q={q}", suggest: "" },
    Engine { id: "qwant", name: "Qwant", search: "https://www.qwant.com/?q={q}", suggest: "https://api.qwant.com/v3/suggest?q={q}" },
    Engine { id: "wikipedia", name: "Wikipedia", search: "https://en.wikipedia.org/w/index.php?search={q}", suggest: "https://en.wikipedia.org/w/api.php?action=opensearch&format=json&search={q}" },
];

pub fn engine(id: &str) -> Engine {
    ENGINES.iter().copied().find(|e| e.id == id).unwrap_or(ENGINES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Option<Target> {
        Some(Target::Url(s.to_string()))
    }
    fn search(s: &str) -> Option<Target> {
        Some(Target::Search(s.to_string()))
    }

    #[test]
    fn classifies_domains_as_https() {
        assert_eq!(classify("example.com"), url("https://example.com"));
        assert_eq!(classify("  debian.org/releases  "), url("https://debian.org/releases"));
        assert_eq!(classify("sub.example.co.uk/a?b=c#d"), url("https://sub.example.co.uk/a?b=c#d"));
        assert_eq!(classify("xn--bcher-kva.example"), url("https://xn--bcher-kva.example"));
        assert_eq!(classify("bücher.de"), url("https://bücher.de"));
    }

    #[test]
    fn classifies_local_hosts_as_http() {
        assert_eq!(classify("localhost:8080"), url("http://localhost:8080"));
        assert_eq!(classify("192.168.1.90"), url("http://192.168.1.90"));
        assert_eq!(classify("10.0.0.1:3000/x"), url("http://10.0.0.1:3000/x"));
        assert_eq!(classify("[::1]:8000"), url("http://[::1]:8000"));
        assert_eq!(classify("printer.local"), url("http://printer.local"));
        assert_eq!(classify("app.localhost"), url("http://app.localhost"));
    }

    #[test]
    fn keeps_explicit_schemes() {
        assert_eq!(classify("http://example.com"), url("http://example.com"));
        assert_eq!(classify("HTTPS://Example.com/Path"), url("HTTPS://Example.com/Path"));
        assert_eq!(classify("about:blank"), url("about:blank"));
        assert_eq!(classify("kwick:newtab"), url("kwick:newtab"));
        assert_eq!(classify("file:///etc/hosts"), url("file:///etc/hosts"));
        assert_eq!(classify("/etc/hosts"), url("file:///etc/hosts"));
        assert_eq!(classify("view-source:https://a.b"), url("view-source:https://a.b"));
    }

    #[test]
    fn treats_text_as_search() {
        assert_eq!(classify("rust borrow checker"), search("rust borrow checker"));
        assert_eq!(classify("rust"), search("rust"));
        assert_eq!(classify("what is 1.5"), search("what is 1.5"));
        assert_eq!(classify("1.5"), search("1.5"));
        assert_eq!(classify("?example.com"), search("example.com"));
        assert_eq!(classify("user@example.com"), search("user@example.com"));
        assert_eq!(classify("file.txt1"), search("file.txt1"));
        assert_eq!(classify("http://"), search("http://"));
        assert_eq!(classify("   "), None);
        assert_eq!(classify("?  "), None);
    }

    #[test]
    fn parses_url_parts() {
        let p = parse("https://user:pw@Example.COM:8443/a/b?c#d").unwrap();
        assert_eq!(p.scheme, "https");
        assert_eq!(p.host, "example.com");
        assert_eq!(p.port, Some(8443));
        assert_eq!(p.rest, "/a/b?c#d");
        assert_eq!(origin("https://a.b.c/x"), "https://a.b.c");
        assert_eq!(origin("http://[::1]:80/"), "http://[::1]:80");
        assert_eq!(host("not a url"), "");
        assert_eq!(display_host("https://www.debian.org/x"), "debian.org");
    }

    #[test]
    fn encodes_search_queries() {
        assert_eq!(fill_template("https://duckduckgo.com/?q={q}", "a b&c=d/é"), "https://duckduckgo.com/?q=a+b%26c%3Dd%2F%C3%A9");
        assert_eq!(engine("nope").id, "duckduckgo");
        assert_eq!(engine("brave").name, "Brave Search");
    }

    #[test]
    fn dedupes_variants() {
        assert_eq!(dedupe_key("https://www.Example.com/"), "example.com");
        assert_eq!(dedupe_key("http://example.com"), "example.com");
    }

    fn entries() -> Vec<Entry> {
        vec![
            Entry { url: "https://www.debian.org/".into(), title: "Debian -- The Universal Operating System".into(), visits: 40, last_visit: 1000, bookmarked: false },
            Entry { url: "https://wiki.debian.org/DebianTesting".into(), title: "DebianTesting - Debian Wiki".into(), visits: 3, last_visit: 900, bookmarked: false },
            Entry { url: "https://doc.rust-lang.org/book/".into(), title: "The Rust Programming Language".into(), visits: 12, last_visit: 1000, bookmarked: true },
            Entry { url: "https://example.org/programming".into(), title: "Misc".into(), visits: 1, last_visit: 10, bookmarked: false },
        ]
    }

    #[test]
    fn ranks_host_prefix_first() {
        let s = suggestions("deb", &entries(), &[], engine("duckduckgo").search, 1000, 8);
        assert_eq!(s[0].kind, Kind::Search);
        assert_eq!(s[1].url, "https://www.debian.org/");
        assert_eq!(s[2].url, "https://wiki.debian.org/DebianTesting");
    }

    #[test]
    fn matches_title_words_and_bookmarks() {
        let s = suggestions("programming", &entries(), &[], engine("duckduckgo").search, 1000, 8);
        assert_eq!(s[1].url, "https://doc.rust-lang.org/book/");
        assert_eq!(s[1].kind, Kind::Bookmark);
        assert!(s.iter().any(|x| x.url == "https://example.org/programming"));
    }

    #[test]
    fn merges_remote_without_duplicates() {
        let remote = vec!["deb".to_string(), "debian 13".to_string(), "Debian 13".to_string(), "debian trixie".to_string()];
        let s = suggestions("deb", &entries(), &remote, "https://s/?q={q}", 1000, 6);
        let r: Vec<&str> = s.iter().filter(|x| x.kind == Kind::Remote).map(|x| x.title.as_str()).collect();
        assert_eq!(r, vec!["debian 13", "debian trixie"]);
        assert_eq!(s.iter().find(|x| x.kind == Kind::Remote).unwrap().url, "https://s/?q=debian+13");
        assert!(s.len() <= 6);
    }

    #[test]
    fn url_input_navigates_first() {
        let s = suggestions("debian.org", &entries(), &[], "https://s/?q={q}", 1000, 8);
        assert_eq!(s[0].kind, Kind::Navigate);
        assert_eq!(s[0].url, "https://debian.org");
        assert!(s.iter().filter(|x| dedupe_key(&x.url) == "debian.org").count() == 1);
    }

    #[test]
    fn parses_remote_formats() {
        assert_eq!(parse_remote_suggestions(r#"["deb",["debian","debian 13"]]"#), vec!["debian", "debian 13"]);
        assert_eq!(parse_remote_suggestions(r#"[{"phrase":"rust"},{"phrase":"rustup"}]"#), vec!["rust", "rustup"]);
        assert_eq!(parse_remote_suggestions(r#"{"status":"success","data":{"items":[{"value":"kde"}]}}"#), vec!["kde"]);
        assert!(parse_remote_suggestions("<html>").is_empty());
    }
}
