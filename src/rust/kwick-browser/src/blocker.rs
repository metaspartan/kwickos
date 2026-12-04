use serde_json::{json, Map, Value};

pub const BUILTIN: &str = include_str!("../data/builtin-filters.txt");

pub struct ListSource {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
}

pub const LISTS: &[ListSource] = &[
    ListSource { id: "easylist", name: "EasyList (ads)", url: "https://easylist.to/easylist/easylist.txt" },
    ListSource { id: "easyprivacy", name: "EasyPrivacy (trackers)", url: "https://easylist.to/easylist/easyprivacy.txt" },
];

pub const MAX_RULES: usize = 150_000;

const ALL_TYPES: &[&str] = &["document", "image", "style-sheet", "script", "font", "raw", "svg-document", "media", "popup", "ping", "other"];

#[derive(Debug, Default)]
pub struct Compiled {
    pub json: String,
    pub rules: usize,
    pub skipped: usize,
}

#[derive(Debug, Default)]
struct Opts {
    types: Vec<&'static str>,
    not_types: Vec<&'static str>,
    third_party: Option<bool>,
    if_domain: Vec<String>,
    unless_domain: Vec<String>,
    case_sensitive: bool,
    document: bool,
    child_frame: bool,
}

fn type_for(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "script" => &["script"],
        "image" => &["image", "svg-document"],
        "stylesheet" | "css" => &["style-sheet"],
        "font" => &["font"],
        "media" => &["media"],
        "xmlhttprequest" | "xhr" | "websocket" | "fetch" => &["raw"],
        "subdocument" | "frame" => &["document"],
        "popup" => &["popup"],
        "ping" | "beacon" => &["ping"],
        "other" | "object" | "object-subrequest" => &["other"],
        _ => return None,
    })
}

fn ascii_domain(d: &str) -> Option<String> {
    let d = d.trim().trim_start_matches('.').to_ascii_lowercase();
    if d.is_empty() || !d.is_ascii() || d.contains('*') || d.contains('/') || d.ends_with('.') {
        return None;
    }
    if !d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        return None;
    }
    Some(format!("*{d}"))
}

fn parse_opts(s: &str) -> Option<Opts> {
    let mut o = Opts::default();
    for raw in s.split(',') {
        let opt = raw.trim();
        if opt.is_empty() {
            continue;
        }
        let (neg, name) = match opt.strip_prefix('~') {
            Some(n) => (true, n),
            None => (false, opt),
        };
        let (key, val) = match name.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (name, None),
        };
        match key {
            "third-party" | "3p" => o.third_party = Some(!neg),
            "first-party" | "1p" => o.third_party = Some(neg),
            "match-case" => o.case_sensitive = true,
            "important" | "all" => {}
            "document" | "doc" if !neg => o.document = true,
            "domain" | "from" => {
                for d in val?.split('|') {
                    let (dn, dd) = match d.strip_prefix('~') {
                        Some(x) => (true, x),
                        None => (false, d),
                    };
                    let dom = ascii_domain(dd)?;
                    if dn {
                        o.unless_domain.push(dom);
                    } else {
                        o.if_domain.push(dom);
                    }
                }
            }
            k => {
                let t = type_for(k)?;
                if k == "subdocument" || k == "frame" {
                    o.child_frame = !neg;
                }
                if neg {
                    o.not_types.extend_from_slice(t);
                } else {
                    o.types.extend_from_slice(t);
                }
            }
        }
    }
    Some(o)
}

fn escape_char(c: char, out: &mut String) {
    if matches!(c, '.' | '+' | '?' | '{' | '}' | '(' | ')' | '[' | ']' | '\\' | '$' | '|') {
        out.push('\\');
    }
    out.push(c);
}

pub fn pattern_to_regex(pattern: &str) -> Option<String> {
    if !pattern.is_ascii() {
        return None;
    }
    let mut p = pattern;
    let mut out = String::new();
    if let Some(r) = p.strip_prefix("||") {
        out.push_str("^[^:]+://+([^:/]+\\.)?");
        p = r;
    } else if let Some(r) = p.strip_prefix('|') {
        out.push('^');
        p = r;
    }
    let mut end_anchor = false;
    if let Some(r) = p.strip_suffix('|') {
        end_anchor = true;
        p = r;
    }
    let p = p.trim_start_matches('*');
    let mut body = String::new();
    let mut last_star = false;
    for c in p.chars() {
        match c {
            '*' => {
                if !last_star {
                    body.push_str(".*");
                }
                last_star = true;
                continue;
            }
            '^' => body.push_str("[^a-zA-Z0-9_.%-]"),
            c => escape_char(c, &mut body),
        }
        last_star = false;
    }
    while body.ends_with(".*") {
        body.truncate(body.len() - 2);
    }
    if body.is_empty() && out.is_empty() {
        return None;
    }
    out.push_str(&body);
    if end_anchor {
        out.push('$');
    }
    if out == "^" {
        return None;
    }
    Some(out)
}

fn trigger(url_filter: &str, o: &Opts) -> Map<String, Value> {
    let mut t = Map::new();
    t.insert("url-filter".into(), json!(url_filter));
    if o.case_sensitive {
        t.insert("url-filter-is-case-sensitive".into(), json!(true));
    }
    let mut types: Vec<&str> = if o.types.is_empty() && !o.not_types.is_empty() {
        ALL_TYPES.iter().copied().filter(|t| !o.not_types.contains(t)).collect()
    } else {
        o.types.iter().copied().filter(|t| !o.not_types.contains(t)).collect()
    };
    types.sort();
    types.dedup();
    if !types.is_empty() {
        t.insert("resource-type".into(), json!(types));
    }
    if o.child_frame && types == ["document"] {
        t.insert("load-context".into(), json!(["child-frame"]));
    }
    match o.third_party {
        Some(true) => {
            t.insert("load-type".into(), json!(["third-party"]));
        }
        Some(false) => {
            t.insert("load-type".into(), json!(["first-party"]));
        }
        None => {}
    }
    if !o.if_domain.is_empty() {
        t.insert("if-domain".into(), json!(o.if_domain));
    } else if !o.unless_domain.is_empty() {
        t.insert("unless-domain".into(), json!(o.unless_domain));
    }
    t
}

enum Parsed {
    Block(Value),
    Allow(Value),
    Hide(Vec<String>, String),
    GenericHide(String),
    Skip,
    Ignore,
}

fn split_options(line: &str) -> (&str, Option<&str>) {
    if line.starts_with('/') && line.len() > 1 {
        if let Some(i) = line.rfind("/$") {
            if i > 0 {
                return (&line[..=i], Some(&line[i + 2..]));
            }
        }
    }
    match line.rfind('$') {
        Some(i) if i + 1 < line.len() && !line[i + 1..].contains('/') => (&line[..i], Some(&line[i + 1..])),
        _ => (line, None),
    }
}

fn valid_selector(sel: &str) -> bool {
    !sel.is_empty()
        && sel.is_ascii()
        && !sel.contains(":-abp-")
        && !sel.contains(":has-text(")
        && !sel.contains(":contains(")
        && !sel.contains(":xpath(")
        && !sel.contains(":matches-css")
        && !sel.contains(":upward(")
        && !sel.contains(":remove(")
        && !sel.contains(":style(")
        && !sel.contains("+js(")
        && !sel.starts_with('+')
        && !sel.contains('{')
        && !sel.contains("\\")
}

fn parse_line(line: &str) -> Parsed {
    let line = line.trim();
    if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
        return Parsed::Ignore;
    }
    if line.contains("#@#") || line.contains("#?#") || line.contains("#$#") || line.contains("#%#") || line.contains("#@$#") || line.contains("#+js") {
        return Parsed::Skip;
    }
    if let Some((doms, sel)) = line.split_once("##") {
        if !valid_selector(sel) {
            return Parsed::Skip;
        }
        if doms.is_empty() {
            return Parsed::GenericHide(sel.to_string());
        }
        let mut pos = Vec::new();
        for d in doms.split(',') {
            if d.starts_with('~') {
                continue;
            }
            match ascii_domain(d) {
                Some(x) => pos.push(x),
                None => return Parsed::Skip,
            }
        }
        if pos.is_empty() {
            return Parsed::Skip;
        }
        return Parsed::Hide(pos, sel.to_string());
    }
    let (exception, body) = match line.strip_prefix("@@") {
        Some(b) => (true, b),
        None => (false, line),
    };
    let (pat, opts) = split_options(body);
    if pat.len() > 2 && pat.starts_with('/') && pat.ends_with('/') {
        return Parsed::Skip;
    }
    let o = match opts.map(parse_opts) {
        Some(Some(o)) => o,
        Some(None) => return Parsed::Skip,
        None => Opts::default(),
    };
    if exception && o.document {
        let host = pat.strip_prefix("||").map(|h| h.trim_end_matches('^').trim_end_matches('/'));
        if let Some(h) = host.and_then(ascii_domain) {
            let t = json!({"url-filter": ".*", "if-domain": [h]});
            return Parsed::Allow(json!({"trigger": t, "action": {"type": "ignore-previous-rules"}}));
        }
        return Parsed::Skip;
    }
    if o.document {
        return Parsed::Skip;
    }
    let regex = match pattern_to_regex(pat) {
        Some(r) => r,
        None => {
            if o.if_domain.is_empty() {
                return Parsed::Skip;
            }
            ".*".to_string()
        }
    };
    let t = trigger(&regex, &o);
    if exception {
        Parsed::Allow(json!({"trigger": t, "action": {"type": "ignore-previous-rules"}}))
    } else {
        Parsed::Block(json!({"trigger": t, "action": {"type": "block"}}))
    }
}

pub fn compile(lists: &[&str], max_rules: usize) -> Compiled {
    let mut blocks = Vec::new();
    let mut allows = Vec::new();
    let mut hides: Vec<Value> = Vec::new();
    let mut generic: Vec<String> = Vec::new();
    let mut skipped = 0;
    let mut seen = std::collections::HashSet::new();
    for list in lists {
        for line in list.lines() {
            if !seen.insert(line.trim().to_string()) {
                continue;
            }
            match parse_line(line) {
                Parsed::Block(v) => blocks.push(v),
                Parsed::Allow(v) => allows.push(v),
                Parsed::Hide(doms, sel) => hides.push(json!({"trigger": {"url-filter": ".*", "if-domain": doms}, "action": {"type": "css-display-none", "selector": sel}})),
                Parsed::GenericHide(sel) => generic.push(sel),
                Parsed::Skip => skipped += 1,
                Parsed::Ignore => {}
            }
        }
    }
    let mut generic_rules = Vec::new();
    for chunk in generic.chunks(200) {
        generic_rules.push(json!({"trigger": {"url-filter": ".*"}, "action": {"type": "css-display-none", "selector": chunk.join(", ")}}));
    }
    let fixed = allows.len().min(max_rules);
    let mut budget = max_rules - fixed;
    let take_blocks = blocks.len().min(budget);
    budget -= take_blocks;
    let take_hides = hides.len().min(budget);
    budget -= take_hides;
    let take_generic = generic_rules.len().min(budget);
    skipped += blocks.len() - take_blocks + hides.len() - take_hides + (generic_rules.len() - take_generic) + (allows.len() - fixed);
    let mut all: Vec<Value> = Vec::with_capacity(max_rules.min(take_blocks + take_hides + take_generic + fixed));
    all.extend(blocks.into_iter().take(take_blocks));
    all.extend(generic_rules.into_iter().take(take_generic));
    all.extend(hides.into_iter().take(take_hides));
    all.extend(allows.into_iter().take(fixed));
    let rules = all.len();
    Compiled { json: serde_json::to_string(&all).unwrap_or_else(|_| "[]".into()), rules, skipped }
}

pub fn allowlist_rules(hosts: &[String]) -> String {
    let doms: Vec<String> = hosts.iter().filter_map(|h| ascii_domain(h)).collect();
    if doms.is_empty() {
        return "[]".into();
    }
    serde_json::to_string(&json!([{"trigger": {"url-filter": ".*", "if-domain": doms}, "action": {"type": "ignore-previous-rules"}}])).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(src: &str) -> Vec<Value> {
        serde_json::from_str(&compile(&[src], MAX_RULES).json).unwrap()
    }

    #[test]
    fn domain_anchor_becomes_host_regex() {
        let r = rules("||ads.example.com^");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0]["trigger"]["url-filter"], "^[^:]+://+([^:/]+\\.)?ads\\.example\\.com[^a-zA-Z0-9_.%-]");
        assert_eq!(r[0]["action"]["type"], "block");
    }

    #[test]
    fn options_map_to_trigger_fields() {
        let r = rules("||tracker.net^$third-party,script,image,domain=a.com|b.org");
        let t = &r[0]["trigger"];
        assert_eq!(t["load-type"], json!(["third-party"]));
        assert_eq!(t["resource-type"], json!(["image", "script", "svg-document"]));
        assert_eq!(t["if-domain"], json!(["*a.com", "*b.org"]));
        let r = rules("/banner/*/ad.$~script,domain=~x.com,1p");
        let t = &r[0]["trigger"];
        assert_eq!(t["url-filter"], "/banner/.*/ad\\.");
        assert_eq!(t["unless-domain"], json!(["*x.com"]));
        assert_eq!(t["load-type"], json!(["first-party"]));
        assert!(!t["resource-type"].as_array().unwrap().iter().any(|v| v == "script"));
        assert!(t["resource-type"].as_array().unwrap().iter().any(|v| v == "image"));
    }

    #[test]
    fn anchors_and_wildcards() {
        assert_eq!(pattern_to_regex("|https://x.com/a|").unwrap(), "^https://x\\.com/a$");
        assert_eq!(pattern_to_regex("*ad*banner**").unwrap(), "ad.*banner");
        assert_eq!(pattern_to_regex("a+b?(c)").unwrap(), "a\\+b\\?\\(c\\)");
        assert_eq!(pattern_to_regex("*"), None);
        assert_eq!(pattern_to_regex("ünïcode"), None);
    }

    #[test]
    fn exceptions_come_last() {
        let r = rules("@@||good.com^\n||bad.com^\n@@||site.org^$document\nexample.com##.ad");
        let kinds: Vec<&str> = r.iter().map(|v| v["action"]["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, vec!["block", "css-display-none", "ignore-previous-rules", "ignore-previous-rules"]);
        assert_eq!(r[3]["trigger"]["if-domain"], json!(["*site.org"]));
    }

    #[test]
    fn cosmetic_rules() {
        let r = rules("##.ad-banner\n##div[id^=\"sponsor\"]\nnews.com,~m.news.com##.promo\n##.x:-abp-has(.y)\nsite.com#@#.ad\nsite.com##+js(nobab)");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0]["action"]["selector"], ".ad-banner, div[id^=\"sponsor\"]");
        assert_eq!(r[0]["trigger"]["url-filter"], ".*");
        assert_eq!(r[1]["trigger"]["if-domain"], json!(["*news.com"]));
        let c = compile(&["##.x:-abp-has(.y)\nsite.com#@#.ad\nsite.com##+js(nobab)"], MAX_RULES);
        assert_eq!(c.skipped, 3);
    }

    #[test]
    fn skips_unsupported() {
        let c = compile(&["||x.com^$csp=script-src 'none'\n/ads[0-9]+/\n||y.com^$redirect=noopjs\n! comment\n[Adblock Plus 2.0]\n$script"], MAX_RULES);
        assert_eq!(c.rules, 0);
        assert_eq!(c.skipped, 4);
    }

    #[test]
    fn respects_rule_cap_and_dedupes() {
        let mut s = String::new();
        for i in 0..50 {
            s.push_str(&format!("||ad{i}.com^\n||ad{i}.com^\n"));
        }
        s.push_str("@@||ok.com^\n");
        let c = compile(&[&s], 10);
        let v: Vec<Value> = serde_json::from_str(&c.json).unwrap();
        assert_eq!(v.len(), 10);
        assert_eq!(v[9]["action"]["type"], "ignore-previous-rules");
        assert_eq!(c.skipped, 41);
    }

    #[test]
    fn subdocument_maps_to_child_frames() {
        let r = rules("||frames.example^$subdocument");
        assert_eq!(r[0]["trigger"]["resource-type"], json!(["document"]));
        assert_eq!(r[0]["trigger"]["load-context"], json!(["child-frame"]));
    }

    #[test]
    fn builtin_list_compiles() {
        let c = compile(&[BUILTIN], MAX_RULES);
        assert!(c.rules >= 300, "{} rules", c.rules);
        assert_eq!(c.skipped, 0, "{} skipped", c.skipped);
        let v: Vec<Value> = serde_json::from_str(&c.json).unwrap();
        for r in v {
            let f = r["trigger"]["url-filter"].as_str().unwrap();
            assert!(f.is_ascii() && !f.is_empty());
        }
    }

    #[test]
    fn allowlist_builds_ignore_rule() {
        let v: Value = serde_json::from_str(&allowlist_rules(&["Example.com".into(), "bad domain".into()])).unwrap();
        assert_eq!(v[0]["trigger"]["if-domain"], json!(["*example.com"]));
        assert_eq!(allowlist_rules(&[]), "[]");
    }
}
