use crate::state::cfg;
use crate::util::*;
use crate::yaml;
use quick_xml::events::Event;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::{BufReader, Read};

pub const APP_TYPES: [&str; 3] = ["desktop-application", "desktop", "console-application"];

pub fn read_gz(path: &str) -> Option<Vec<u8>> {
    let f = fs::File::open(path).ok()?;
    let mut d = flate2::read::MultiGzDecoder::new(BufReader::new(f));
    let mut out = Vec::new();
    d.read_to_end(&mut out).ok()?;
    Some(out)
}

pub fn loc(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Object(o)) => {
            for k in ["C", "en", "en_US", "en-US", "en_GB"] {
                if let Some(x) = o.get(k) {
                    if truthy(x) {
                        return x.clone();
                    }
                }
            }
            for x in o.values() {
                if truthy(x) {
                    return x.clone();
                }
            }
            Value::String(String::new())
        }
        Some(x) if truthy(x) => x.clone(),
        _ => Value::String(String::new()),
    }
}

pub fn loc_s(v: Option<&Value>) -> String {
    match loc(v) {
        Value::String(s) => s,
        other => py_str(&other),
    }
}

pub fn pick_thumb<'a>(thumbs: &'a [Obj], want: i64) -> Option<&'a Obj> {
    let mut best: Option<(&Obj, i64)> = None;
    for t in thumbs {
        let w = match t.get("width") {
            Some(x) if truthy(x) => py_int(Some(x)).unwrap_or(0),
            _ => 0,
        };
        let d = if w != 0 { (w - want).abs() } else { 10000 };
        if best.map(|b| d < b.1).unwrap_or(true) {
            best = Some((t, d));
        }
    }
    best.map(|b| b.0)
}

fn width_of(x: &Value) -> i64 {
    match x.as_object() {
        Some(o) => match o.get("width") {
            Some(w) if truthy(w) => py_int(Some(w)).unwrap_or(0),
            _ => 0,
        },
        None => 0,
    }
}

fn strip_percent_header(text: &str) -> &str {
    let mut rest = text;
    while rest.starts_with('%') {
        match rest.find('\n') {
            Some(i) => rest = &rest[i + 1..],
            None => break,
        }
    }
    rest
}

fn type_line(head: &str) -> Option<&str> {
    for l in head.split('\n') {
        if let Some(r) = l.strip_prefix("Type: ") {
            let v: &str = match r.find(is_space) {
                Some(i) => &r[..i],
                None => r,
            };
            if !v.is_empty() {
                return Some(v);
            }
        }
    }
    None
}

fn fix_url(u: &str, media: &str) -> String {
    if u.starts_with("http") {
        u.to_string()
    } else {
        format!("{}/{}", media.trim_end_matches('/'), u)
    }
}

pub fn dep11_entries(path: &str, local_icons: &[String]) -> Vec<Obj> {
    let raw = match read_gz(path) {
        Some(b) => b,
        None => return Vec::new(),
    };
    let full = String::from_utf8_lossy(&raw);
    let text = strip_percent_header(&full);
    let mut media = String::new();
    let mut origin = String::new();
    let mut res = Vec::new();
    for (k, doc) in text.split("\n---\n").enumerate() {
        if k == 0 {
            for l in splitlines(doc) {
                if l.starts_with("MediaBaseUrl:") {
                    media = strip(l.split_once(':').map(|x| x.1).unwrap_or("")).to_string();
                } else if l.starts_with("Origin:") {
                    origin = strip(l.split_once(':').map(|x| x.1).unwrap_or("")).to_string();
                }
            }
            continue;
        }
        let head = chars_prefix(doc, 400);
        match type_line(head) {
            Some(t) if APP_TYPES.contains(&t) => {}
            _ => continue,
        }
        let d = match yaml::parse(doc) {
            Some(Value::Object(o)) => o,
            _ => continue,
        };
        let id = match d.get("ID") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            _ => continue,
        };
        let pkg = match d.get("Package") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            _ => continue,
        };
        let mut icon = String::new();
        let ic = d.get("Icon").cloned().unwrap_or(Value::Null);
        if let Value::Object(ic) = &ic {
            let mut cached: Vec<Value> = match ic.get("cached") {
                Some(Value::Array(a)) => a.clone(),
                _ => Vec::new(),
            };
            cached.sort_by_key(|x| -width_of(x));
            'outer: for c in &cached {
                let co = c.as_object().cloned().unwrap_or_default();
                for base in local_icons {
                    let wh = format!("{}x{}", co.get("width").map(py_str).unwrap_or_else(|| "None".into()), co.get("height").map(py_str).unwrap_or_else(|| "None".into()));
                    let p = join(&join(base, &wh), &or_str(co.get("name")));
                    if is_file(&p) {
                        icon = format!("file://{}", p);
                        break 'outer;
                    }
                }
            }
            if icon.is_empty() {
                let mut rem: Vec<Value> = match ic.get("remote") {
                    Some(Value::Array(a)) => a.clone(),
                    _ => Vec::new(),
                };
                rem.sort_by_key(|x| -width_of(x));
                if let Some(first) = rem.first() {
                    let u = first.as_object().and_then(|o| o.get("url")).cloned().unwrap_or(Value::Null);
                    if !media.is_empty() && truthy(&u) {
                        let u = py_str(&u);
                        icon = fix_url(&u, &media);
                    }
                }
            }
            if icon.is_empty() {
                if let Some(st) = ic.get("stock") {
                    if truthy(st) {
                        icon = format!("theme:{}", py_str(st));
                    }
                }
            }
        }
        let mut shots: Vec<Obj> = Vec::new();
        if let Some(Value::Array(ss)) = d.get("Screenshots") {
            for s in ss {
                let s = match s.as_object() {
                    Some(o) => o,
                    None => continue,
                };
                let src = match s.get("source-image") {
                    Some(Value::Object(o)) => o.clone(),
                    _ => Obj::new(),
                };
                let thumbs: Vec<Obj> = match s.get("thumbnails") {
                    Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_object().cloned()).collect(),
                    _ => Vec::new(),
                };
                let th = pick_thumb(&thumbs, 752).cloned().unwrap_or_else(|| src.clone());
                let su = or_str(src.get("url"));
                let tu = or_str(th.get("url"));
                if su.is_empty() && tu.is_empty() {
                    continue;
                }
                let full = if !su.is_empty() { su.clone() } else { tu.clone() };
                let thumb = if !tu.is_empty() { tu.clone() } else { full.clone() };
                let def = s.get("default").map(py_str).unwrap_or_else(|| "None".into()) == "true";
                let mut o = Obj::new();
                o.insert("thumb".into(), json!(fix_url(&thumb, &media)));
                o.insert("full".into(), json!(fix_url(&full, &media)));
                o.insert("caption".into(), json!(strip_tags(&loc_s(s.get("caption")))));
                o.insert("default".into(), json!(def));
                shots.push(o);
            }
        }
        shots.sort_by_key(|x| x.get("default") != Some(&Value::Bool(true)));
        let rel = match d.get("Releases") {
            Some(Value::Array(a)) if !a.is_empty() => a[0].as_object().cloned().unwrap_or_default(),
            _ => Obj::new(),
        };
        let devname = match d.get("Developer") {
            Some(Value::Object(dev)) => loc_s(dev.get("name")),
            _ => loc_s(d.get("DeveloperName")),
        };
        let kw = match d.get("Keywords") {
            Some(Value::Object(_)) => loc(d.get("Keywords")),
            Some(x) => x.clone(),
            None => Value::Null,
        };
        let kw_s = match &kw {
            Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "),
            Value::String(s) => s.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" "),
            Value::Object(o) => o.keys().cloned().collect::<Vec<_>>().join(" "),
            _ => String::new(),
        };
        let home = match d.get("Url") {
            Some(Value::Object(u)) => u.get("homepage").cloned().unwrap_or(json!("")),
            _ => json!(""),
        };
        let lau: Vec<Value> = match d.get("Launchable") {
            Some(Value::Object(l)) => match l.get("desktop-id") {
                Some(Value::Array(a)) => a.iter().filter(|x| x.is_string()).cloned().collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let ts = or_str(rel.get("unix-timestamp"));
        let ts = if ts.is_empty() { "0".to_string() } else { ts };
        let date = if is_digits(&ts) { ts.parse::<i64>().unwrap_or(0) } else { 0 };
        let name = strip_tags(&loc_s(d.get("Name")));
        let cats: Vec<Value> = match d.get("Categories") {
            Some(Value::Array(a)) => a.iter().filter(|x| x.is_string()).cloned().collect(),
            _ => Vec::new(),
        };
        let mut o = Obj::new();
        o.insert("key".into(), json!(format!("apt:{}", id)));
        o.insert("src".into(), json!("apt"));
        o.insert("id".into(), json!(id));
        o.insert("pkg".into(), json!(pkg));
        o.insert("name".into(), json!(if name.is_empty() { pkg.clone() } else { name }));
        o.insert("summary".into(), json!(strip_tags(&loc_s(d.get("Summary")))));
        o.insert("desc".into(), loc(d.get("Description")));
        o.insert("icon".into(), json!(icon));
        o.insert("cats".into(), Value::Array(cats));
        o.insert("dev".into(), json!(strip_tags(&devname)));
        o.insert("license".into(), or_val(d.get("ProjectLicense"), json!("")));
        o.insert("kw".into(), json!(kw_s));
        shots.truncate(8);
        o.insert("shots".into(), Value::Array(shots.into_iter().map(Value::Object).collect()));
        o.insert("ver".into(), json!(or_str(rel.get("version"))));
        o.insert("date".into(), json!(date));
        o.insert("notes".into(), loc(rel.get("description")));
        o.insert("home".into(), home);
        o.insert("desktop".into(), Value::Array(lau));
        o.insert("origin".into(), json!(origin));
        res.push(o);
    }
    res
}

#[derive(Default, Clone, Debug)]
pub struct El {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub tail: String,
    pub children: Vec<El>,
}

impl El {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
    pub fn lang(&self) -> bool {
        self.get("xml:lang").is_some()
    }
    pub fn find(&self, tag: &str) -> Option<&El> {
        self.children.iter().find(|c| c.tag == tag)
    }
    pub fn findall<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.children.iter().filter(move |c| c.tag == tag)
    }
    pub fn findall2<'a>(&'a self, a: &'a str, b: &'a str) -> Vec<&'a El> {
        self.findall(a).flat_map(|x| x.findall(b)).collect()
    }
    pub fn itertext(&self) -> String {
        let mut s = String::new();
        self.collect_text(&mut s);
        s
    }
    fn collect_text(&self, s: &mut String) {
        s.push_str(&self.text);
        for c in &self.children {
            c.collect_text(s);
            s.push_str(&c.tail);
        }
    }
}

pub fn x_text(el: &El, tag: &str) -> String {
    for c in el.findall(tag) {
        if !c.lang() {
            return strip(&c.itertext()).to_string();
        }
    }
    String::new()
}

pub fn x_desc(el: &El) -> String {
    for d in el.findall("description") {
        if d.lang() {
            continue;
        }
        let mut parts = String::new();
        for c in &d.children {
            if c.tag == "p" {
                parts.push_str("<p>");
                parts.push_str(&html_escape(strip(&collapse_ws(&c.itertext()))));
                parts.push_str("</p>");
            } else if c.tag == "ul" || c.tag == "ol" {
                let mut items = String::new();
                for li in &c.children {
                    if li.tag == "li" && !li.lang() {
                        items.push_str("<li>");
                        items.push_str(&html_escape(strip(&collapse_ws(&li.itertext()))));
                        items.push_str("</li>");
                    }
                }
                parts.push_str(&format!("<{}>{}</{}>", c.tag, items, c.tag));
            }
        }
        return parts;
    }
    String::new()
}

fn norm_newlines(s: &str) -> String {
    if !s.contains('\r') {
        return s.to_string();
    }
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn unescape_attr(raw: &str) -> Option<String> {
    let raw: String = raw.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect();
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find(';')?;
        out.push_str(&resolve_ref(&after[..end])?);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn resolve_ref(name: &str) -> Option<String> {
    match name {
        "amp" => Some("&".into()),
        "lt" => Some("<".into()),
        "gt" => Some(">".into()),
        "quot" => Some("\"".into()),
        "apos" => Some("'".into()),
        _ => {
            let n = if let Some(h) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                u32::from_str_radix(h, 16).ok()?
            } else if let Some(d) = name.strip_prefix('#') {
                d.parse::<u32>().ok()?
            } else {
                return None;
            };
            char::from_u32(n).filter(|c| *c != '\0').map(|c| c.to_string())
        }
    }
}

fn mktime_date(date: &str) -> Option<i64> {
    let parts: Vec<&str> = date.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let ok = |s: &str, lo: usize, hi: usize| s.len() >= lo && s.len() <= hi && s.bytes().all(|b| b.is_ascii_digit());
    if !ok(parts[0], 4, 4) || !ok(parts[1], 1, 2) || !ok(parts[2], 1, 2) {
        return None;
    }
    let y: i32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let d: u32 = parts[2].parse().ok()?;
    if !(1..=12).contains(&m) || d < 1 {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(m - 1) as usize];
    if d > dim {
        return None;
    }
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tm.tm_year = y - 1900;
        tm.tm_mon = m as i32 - 1;
        tm.tm_mday = d as i32;
        tm.tm_isdst = -1;
        let t = libc::mktime(&mut tm);
        if t == -1 {
            return None;
        }
        Some(t as i64)
    }
}

fn component_entry(el: &El, remote: &str, iconbase: &str) -> Option<Obj> {
    if !APP_TYPES.contains(&el.get("type").unwrap_or("")) {
        return None;
    }
    let cid = x_text(el, "id");
    let bundle = el.find("bundle");
    let r#ref = bundle.map(|b| strip(&b.text).to_string()).unwrap_or_default();
    if cid.is_empty() || !r#ref.starts_with("app/") {
        return None;
    }
    let appid = r#ref.split('/').nth(1).unwrap_or("").to_string();
    let mut icon = String::new();
    let mut icons: Vec<&El> = el.findall("icon").collect();
    let num = |x: &El| -> i64 {
        let v = x.get("height").filter(|s| !s.is_empty()).or_else(|| x.get("width").filter(|s| !s.is_empty()));
        v.and_then(|s| strip(s).parse::<i64>().ok()).unwrap_or(0)
    };
    icons.sort_by_key(|x| -num(x));
    for ic in icons {
        let t = strip(&ic.text).to_string();
        match ic.get("type") {
            Some("cached") => {
                let h = ic.get("height").filter(|s| !s.is_empty()).unwrap_or("128");
                let w = ic.get("width").filter(|s| !s.is_empty()).unwrap_or(h);
                let p = join(&join(iconbase, &format!("{}x{}", w, h)), &t);
                if is_file(&p) {
                    icon = format!("file://{}", p);
                    break;
                }
            }
            Some("remote") if t.starts_with("http") && icon.is_empty() => icon = t,
            _ => {}
        }
    }
    if icon.is_empty() {
        for sz in ["128x128", "64x64"] {
            let p = join(&join(iconbase, sz), &format!("{}.png", appid));
            if is_file(&p) {
                icon = format!("file://{}", p);
                break;
            }
        }
    }
    let mut shots: Vec<Obj> = Vec::new();
    if let Some(ss) = el.find("screenshots") {
        for s in ss.findall("screenshot") {
            let imgs: Vec<&El> = s.findall("image").filter(|i| !i.lang()).collect();
            let src = imgs.iter().find(|i| i.get("type") == Some("source"));
            let thumbs: Vec<Obj> = imgs
                .iter()
                .filter(|i| i.get("type") == Some("thumbnail"))
                .map(|i| {
                    let mut o = Obj::new();
                    o.insert("width".into(), i.get("width").map(|w| json!(w)).unwrap_or(Value::Null));
                    o.insert("url".into(), json!(strip(&i.text)));
                    o
                })
                .collect();
            let th = pick_thumb(&thumbs, 752);
            let th_url = th.map(|t| get_str(t, "url").to_string()).unwrap_or_default();
            let full = match src {
                Some(s) => strip(&s.text).to_string(),
                None => th_url.clone(),
            };
            let thumb = if !th_url.is_empty() { th_url } else { full.clone() };
            if !full.is_empty() {
                let mut o = Obj::new();
                o.insert("thumb".into(), json!(thumb));
                o.insert("full".into(), json!(full));
                o.insert("caption".into(), json!(x_text(s, "caption")));
                o.insert("default".into(), json!(s.get("type") == Some("default")));
                shots.push(o);
            }
        }
    }
    shots.sort_by_key(|x| x.get("default") != Some(&Value::Bool(true)));
    let rel = el.find("releases").and_then(|rs| rs.find("release"));
    let notes = rel.map(x_desc).unwrap_or_default();
    let devname = match el.find("developer") {
        Some(dev) => x_text(dev, "name"),
        None => x_text(el, "developer_name"),
    };
    let cats: Vec<Value> = el.findall2("categories", "category").iter().filter(|c| !c.text.is_empty()).map(|c| json!(strip(&c.text))).collect();
    let mut kws: Vec<String> = Vec::new();
    for ks in el.findall("keywords") {
        if ks.lang() {
            continue;
        }
        for k in ks.findall("keyword") {
            if !k.text.is_empty() && !k.lang() {
                kws.push(strip(&k.text).to_string());
            }
        }
    }
    let mut verified = false;
    for v in el.findall2("custom", "value") {
        if v.get("key") == Some("flathub::verification::verified") && strip(&v.text) == "true" {
            verified = true;
        }
    }
    let mut brand = Obj::new();
    for c in el.findall2("branding", "color") {
        if c.get("type") == Some("primary") && !c.text.is_empty() {
            let k = c.get("scheme_preference").filter(|s| !s.is_empty()).unwrap_or("light");
            brand.insert(k.to_string(), json!(strip(&c.text)));
        }
    }
    let mut home = String::new();
    for u in el.findall("url") {
        if u.get("type") == Some("homepage") && !u.text.is_empty() {
            home = strip(&u.text).to_string();
        }
    }
    let mut date: i64 = 0;
    if let Some(rel) = rel {
        let ts = rel.get("timestamp").unwrap_or("");
        if is_digits(ts) {
            date = ts.parse().unwrap_or(0);
        } else if let Some(dt) = rel.get("date").filter(|s| !s.is_empty()) {
            date = mktime_date(chars_prefix(dt, 10)).unwrap_or(0);
        }
    }
    let lau: Vec<Value> = el.findall("launchable").filter(|l| l.get("type") == Some("desktop-id") && !l.text.is_empty()).map(|l| json!(strip(&l.text))).collect();
    let mut oars = Obj::new();
    if let Some(rating) = el.find("content_rating") {
        for a in rating.findall("content_attribute") {
            let t = strip(&a.text);
            if !a.text.is_empty() && t != "none" && !t.is_empty() {
                oars.insert(a.get("id").unwrap_or("null").to_string(), json!(t));
            }
        }
    }
    let name = x_text(el, "name");
    let mut o = Obj::new();
    o.insert("key".into(), json!(if remote == "flathub" { format!("flathub:{}", appid) } else { format!("{}:{}", remote, appid) }));
    o.insert("src".into(), json!("flathub"));
    o.insert("remote".into(), json!(remote));
    o.insert("id".into(), json!(appid));
    o.insert("cid".into(), json!(cid));
    o.insert("ref".into(), json!(r#ref));
    o.insert("runtime".into(), json!(bundle.and_then(|b| b.get("runtime")).unwrap_or("")));
    o.insert("name".into(), json!(if name.is_empty() { appid.clone() } else { name }));
    o.insert("summary".into(), json!(x_text(el, "summary")));
    o.insert("desc".into(), json!(x_desc(el)));
    o.insert("icon".into(), json!(icon));
    o.insert("cats".into(), Value::Array(cats));
    o.insert("dev".into(), json!(devname));
    o.insert("license".into(), json!(x_text(el, "project_license")));
    o.insert("kw".into(), json!(kws.join(" ")));
    shots.truncate(8);
    o.insert("shots".into(), Value::Array(shots.into_iter().map(Value::Object).collect()));
    o.insert("ver".into(), json!(rel.and_then(|r| r.get("version")).unwrap_or("")));
    o.insert("date".into(), json!(date));
    o.insert("notes".into(), json!(notes));
    o.insert("home".into(), json!(home));
    o.insert("verified".into(), json!(verified));
    o.insert("brand".into(), Value::Object(brand));
    o.insert("desktop".into(), Value::Array(lau));
    o.insert("oars".into(), Value::Object(oars));
    Some(o)
}

fn qname(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn read_attrs(e: &quick_xml::events::BytesStart) -> Option<Vec<(String, String)>> {
    let mut attrs = Vec::new();
    for a in e.attributes() {
        let a = a.ok()?;
        attrs.push((qname(a.key.as_ref()), unescape_attr(&String::from_utf8_lossy(&a.value))?));
    }
    Some(attrs)
}

fn push_text(stack: &mut [El], t: &str) {
    if let Some(top) = stack.last_mut() {
        if let Some(last) = top.children.last_mut() {
            last.tail.push_str(t);
        } else {
            top.text.push_str(t);
        }
    }
}

fn close(stack: &mut [El], el: El, res: &mut Vec<Obj>, remote: &str, iconbase: &str) {
    if el.tag == "component" {
        if let Some(o) = component_entry(&el, remote, iconbase) {
            res.push(o);
        }
    } else if let Some(top) = stack.last_mut() {
        top.children.push(el);
    }
}

pub fn flatpak_entries_from<R: std::io::BufRead>(r: R, remote: &str, iconbase: &str) -> Vec<Obj> {
    let mut res = Vec::new();
    let mut reader = quick_xml::Reader::from_reader(r);
    reader.config_mut().check_end_names = true;
    let mut buf = Vec::new();
    let mut stack: Vec<El> = Vec::new();
    loop {
        let ev = match reader.read_event_into(&mut buf) {
            Ok(e) => e,
            Err(_) => break,
        };
        match ev {
            Event::Start(e) => {
                let attrs = match read_attrs(&e) {
                    Some(a) => a,
                    None => break,
                };
                stack.push(El { tag: qname(e.name().as_ref()), attrs, ..Default::default() });
            }
            Event::Empty(e) => {
                let attrs = match read_attrs(&e) {
                    Some(a) => a,
                    None => break,
                };
                let el = El { tag: qname(e.name().as_ref()), attrs, ..Default::default() };
                close(&mut stack, el, &mut res, remote, iconbase);
            }
            Event::End(_) => {
                let el = match stack.pop() {
                    Some(e) => e,
                    None => break,
                };
                close(&mut stack, el, &mut res, remote, iconbase);
            }
            Event::Text(t) => push_text(&mut stack, &norm_newlines(&String::from_utf8_lossy(&t))),
            Event::CData(t) => push_text(&mut stack, &norm_newlines(&String::from_utf8_lossy(&t))),
            Event::GeneralRef(r) => match resolve_ref(&String::from_utf8_lossy(&r)) {
                Some(s) => push_text(&mut stack, &s),
                None => break,
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    res
}

pub fn flatpak_entries(path: &str, remote: &str, iconbase: &str) -> Vec<Obj> {
    let f = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    if path.ends_with(".gz") {
        let d = flate2::read::MultiGzDecoder::new(BufReader::new(f));
        flatpak_entries_from(BufReader::with_capacity(1 << 16, d), remote, iconbase)
    } else {
        flatpak_entries_from(BufReader::with_capacity(1 << 16, f), remote, iconbase)
    }
}

pub fn flatpak_sources() -> Vec<(String, String, String)> {
    let a = fp_arch();
    let mut found = Vec::new();
    for base in ["/var/lib/flatpak/appstream".to_string(), join(&cfg().home, ".local/share/flatpak/appstream")] {
        let mut dirs: Vec<String> = Vec::new();
        for d in glob_in(&base, "", "") {
            let cand = join(&join(&d, &a), "active");
            if lexists(&cand) {
                dirs.push(cand);
            }
        }
        dirs.sort();
        for d in dirs {
            let parts: Vec<&str> = d.split('/').collect();
            let remote = if parts.len() >= 3 { parts[parts.len() - 3].to_string() } else { String::new() };
            for name in ["appstream.xml.gz", "appstream.xml"] {
                let p = join(&d, name);
                if is_file(&p) {
                    found.push((p, remote.clone(), join(&d, "icons")));
                    break;
                }
            }
        }
    }
    let mut seen = HashSet::new();
    let mut res = Vec::new();
    for (p, r, i) in found {
        if seen.contains(&r) {
            continue;
        }
        seen.insert(r.clone());
        res.push((p, r, i));
    }
    res
}

pub fn dep11_sources() -> (Vec<String>, Vec<String>, &'static str) {
    let mut files = Vec::new();
    for d in ["/var/lib/swcatalog/yaml", "/var/lib/app-info/yaml"] {
        files.extend(sorted(glob_in(d, "", ".yml.gz")));
    }
    let mut icons = Vec::new();
    for d in ["/var/lib/swcatalog/icons", "/var/lib/app-info/icons"] {
        icons.extend(sorted(glob_in(d, "", "")));
    }
    if !files.is_empty() {
        return (files, icons, "system");
    }
    (sorted(glob_in(&join(&cfg().cache, "dep11"), "", ".yml.gz")), Vec::new(), "store")
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flathub">
<component type="desktop-application"><id>org.gnome.Calculator</id><name>Calculator</name><name xml:lang="de">Rechner</name><summary>Perform &amp; calculate</summary><description><p>Calculator   solves
 maths.</p><ul><li>One</li><li xml:lang="de">Eins</li></ul></description>
<categories><category>Utility</category></categories><keywords><keyword>maths</keyword></keywords>
<bundle type="flatpak" runtime="org.gnome.Platform/x86_64/49">app/org.gnome.Calculator/x86_64/stable</bundle><launchable type="desktop-id">org.gnome.Calculator.desktop</launchable>
<releases><release version="49.1" timestamp="1700000000"><description><p>Fixes</p></description></release></releases>
<screenshots><screenshot type="default"><image type="source">https://e/a.png</image><image type="thumbnail" width="624">https://e/t1.png</image><image type="thumbnail" width="752">https://e/t2.png</image></screenshot><screenshot><image type="source">https://e/b.png</image></screenshot></screenshots>
<custom><value key="flathub::verification::verified">true</value></custom><branding><color type="primary" scheme_preference="dark">#111</color><color type="primary">#eee</color></branding>
<content_rating type="oars-1.1"><content_attribute id="violence-cartoon">mild</content_attribute><content_attribute id="x">none</content_attribute></content_rating>
<url type="homepage">https://calc</url></component>
<component type="runtime"><id>org.x</id><bundle>runtime/org.x</bundle></component>
<component type="desktop-application"><id>a.b</id><bundle>app/a.b/x/stable</bundle><releases><release version="1" date="2024-02-30"/></releases></component>
<component type="desktop-application"><id>c.d</id><bundle>app/c.d/x/stable</bundle><name>Broken &undefined; entity</name></component>
<component type="desktop-application"><id>e.f</id><bundle>app/e.f/x/stable</bundle></component>
</components>"#;

    #[test]
    fn flatpak_xml() {
        let r = flatpak_entries_from(XML.as_bytes(), "flathub", "/nonexistent");
        assert_eq!(r.len(), 2);
        let c = &r[0];
        assert_eq!(c["key"], json!("flathub:org.gnome.Calculator"));
        assert_eq!(c["name"], json!("Calculator"));
        assert_eq!(c["summary"], json!("Perform & calculate"));
        assert_eq!(c["desc"], json!("<p>Calculator solves maths.</p><ul><li>One</li></ul>"));
        assert_eq!(c["notes"], json!("<p>Fixes</p>"));
        assert_eq!(c["shots"][0]["thumb"], json!("https://e/t2.png"));
        assert_eq!(c["shots"][1]["thumb"], json!("https://e/b.png"));
        assert_eq!(c["verified"], json!(true));
        assert_eq!(c["brand"], json!({"dark": "#111", "light": "#eee"}));
        assert_eq!(c["oars"], json!({"violence-cartoon": "mild"}));
        assert_eq!(c["date"], json!(1700000000));
        assert_eq!(c["runtime"], json!("org.gnome.Platform/x86_64/49"));
        assert_eq!(r[1]["id"], json!("a.b"));
        assert_eq!(r[1]["date"], json!(0));
        assert_eq!(r[1]["name"], json!("a.b"));
    }

    #[test]
    fn unescape_and_tags() {
        assert_eq!(strip_tags("<p>A &amp; B</p>\n<b>x</b>"), "A & B x");
        assert_eq!(html_unescape("&lt;&#39;&#x41;&ampx&nbsp;"), "<'A&x\u{a0}");
        assert_eq!(html_escape("<a href='x'>&\"</a>"), "&lt;a href=&#x27;x&#x27;&gt;&amp;&quot;&lt;/a&gt;");
    }
}
