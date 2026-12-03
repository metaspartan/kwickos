use crate::json::{self, Json};
use crate::md;
use crate::time;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const TRASH: &str = ".trash";
pub const ATTACH: &str = ".attachments";
pub const RETENTION_DAYS: f64 = 30.0;
const INDEX_VERSION: f64 = 5.0;
const IMAGE_EXT: [&str; 11] = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg", ".tif", ".tiff", ".avif", ".heic"];

pub type Res = Result<Json, String>;

fn err<T>(msg: &str) -> Result<T, String> {
    Err(msg.to_string())
}

pub fn io_msg(e: std::io::Error) -> String {
    let s = e.to_string();
    let s = match s.find(" (os error") {
        Some(k) => s[..k].to_string(),
        None => s,
    };
    format!("{}.", s.trim_end_matches('.'))
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

pub fn config_file() -> PathBuf {
    config_dir().join("kwick").join("notes.json")
}

pub fn read_config() -> Json {
    match fs::read_to_string(config_file()).ok().and_then(|t| json::parse(&t).ok()) {
        Some(v @ Json::Obj(_)) => v,
        _ => Json::obj(),
    }
}

pub fn write_config(cfg: &Json) -> Result<(), String> {
    write_atomic(&config_file(), &(cfg.pretty() + "\n")).map_err(io_msg)
}

pub fn expand(p: &str) -> PathBuf {
    if p == "~" {
        return home();
    }
    if let Some(r) = p.strip_prefix("~/") {
        return home().join(r);
    }
    let path = PathBuf::from(p);
    if path.is_absolute() {
        normalize(&path)
    } else {
        normalize(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")).join(path))
    }
}

pub fn notes_dir() -> PathBuf {
    if let Some(v) = std::env::var_os("KWICK_NOTES_DIR") {
        if !v.is_empty() {
            return expand(&v.to_string_lossy());
        }
    }
    if let Some(d) = read_config().str_of("dir") {
        if !d.trim().is_empty() {
            return expand(d.trim());
        }
    }
    home().join("Notes")
}

pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".kwick-notes-{}-{}.tmp", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    let res = (|| {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_data().ok();
        if let Ok(m) = fs::metadata(path) {
            fs::set_permissions(&tmp, m.permissions()).ok();
        }
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        fs::remove_file(&tmp).ok();
    }
    res
}

pub fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Item {
    pub key: Option<String>,
    pub raw: Option<String>,
    pub line: String,
}

pub fn yaml_value(raw: &str) -> Json {
    let v = raw.trim();
    if v.len() >= 2 && (v.starts_with('"') && v.ends_with('"') || v.starts_with('\'') && v.ends_with('\'')) {
        if v.starts_with('"') {
            return json::parse(v).unwrap_or_else(|_| Json::Str(v[1..v.len() - 1].to_string()));
        }
        return Json::Str(v[1..v.len() - 1].replace("''", "'"));
    }
    match v.to_lowercase().as_str() {
        "true" | "yes" | "on" => Json::Bool(true),
        "false" | "no" | "off" => Json::Bool(false),
        "" | "null" | "~" => Json::Null,
        _ => Json::Str(v.to_string()),
    }
}

pub fn yaml_dump(v: &Json) -> String {
    match v {
        Json::Bool(true) => "true".into(),
        Json::Bool(false) => "false".into(),
        Json::Null => "null".into(),
        Json::Str(s) => {
            let first = s.chars().next();
            let special = first.map(|c| c.is_whitespace() || "-?:,[]{}#&*!|>'\"%@`".contains(c)).unwrap_or(true)
                || s.contains(": ")
                || s.contains("# ")
                || s.contains(":\t")
                || s.contains("#\t")
                || s.ends_with(char::is_whitespace)
                || s.contains('\n')
                || matches!(s.to_lowercase().as_str(), "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~");
            if special {
                Json::Str(s.clone()).dump()
            } else {
                s.clone()
            }
        }
        other => other.dump(),
    }
}

pub fn split_front(text: &str) -> (Vec<Item>, String) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if !text.starts_with("---\n") {
        return (Vec::new(), text);
    }
    let rest = &text[4..];
    let mut pos = 0;
    let mut end = None;
    for line in rest.split_inclusive('\n') {
        let t = line.trim_end_matches('\n').trim_end_matches([' ', '\t']);
        if t == "---" || t == "..." {
            end = Some((pos, pos + line.len()));
            break;
        }
        pos += line.len();
    }
    let (hs, he) = match end {
        Some(e) => e,
        None => return (Vec::new(), text),
    };
    let head = rest[..hs].trim_end_matches('\n');
    let mut body = &rest[he..];
    if !rest[..he].ends_with('\n') && body.is_empty() {
        body = "";
    }
    let body = body.strip_prefix('\n').unwrap_or(body);
    let mut items: Vec<Item> = Vec::new();
    if !head.is_empty() || hs > 0 {
        for line in head.split('\n') {
            let key_end = line.find(':');
            let is_key = match key_end {
                Some(k) => {
                    let key = line[..k].trim_end();
                    !key.is_empty() && key.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false) && key.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') && key == &line[..key.len()]
                }
                None => false,
            };
            if is_key {
                let k = key_end.unwrap();
                items.push(Item { key: Some(line[..k].trim_end().to_string()), raw: Some(line[k + 1..].trim().to_string()), line: line.to_string() });
            } else if !items.is_empty() && (line.starts_with(' ') || line.starts_with('\t') || line.starts_with('-')) {
                let last = items.last_mut().unwrap();
                last.line.push('\n');
                last.line.push_str(line);
                last.raw = None;
            } else if !line.trim().is_empty() {
                items.push(Item { key: None, raw: None, line: line.to_string() });
            }
        }
    }
    (items, body.to_string())
}

pub fn front_get(items: &[Item], key: &str) -> Json {
    for it in items {
        if it.key.as_deref() == Some(key) {
            return match &it.raw {
                Some(r) => yaml_value(r),
                None => Json::Null,
            };
        }
    }
    Json::Null
}

pub fn front_set(items: &mut Vec<Item>, key: &str, value: Option<Json>) {
    if let Some(pos) = items.iter().position(|i| i.key.as_deref() == Some(key)) {
        match value {
            None => {
                items.remove(pos);
            }
            Some(v) => {
                let raw = yaml_dump(&v);
                items[pos].line = format!("{}: {}", key, raw);
                items[pos].raw = Some(raw);
            }
        }
        return;
    }
    if let Some(v) = value {
        let raw = yaml_dump(&v);
        items.push(Item { key: Some(key.to_string()), line: format!("{}: {}", key, raw), raw: Some(raw) });
    }
}

pub fn join_front(items: &[Item], body: &str) -> String {
    let body = body.trim_end_matches('\n');
    let mut out = String::from("---\n");
    for it in items {
        out.push_str(&it.line);
        out.push('\n');
    }
    out.push_str("---\n");
    if !body.is_empty() {
        out.push('\n');
        out.push_str(body);
        out.push('\n');
    }
    out
}

fn time_of(items: &[Item], key: &str) -> Option<f64> {
    front_get(items, key).as_str().and_then(time::parse)
}

fn count_checks(body: &str, done_only: bool) -> usize {
    body.split('\n')
        .filter(|l| {
            let t = l.trim_start();
            let mut cs = t.chars();
            if !matches!(cs.next(), Some('-') | Some('*') | Some('+')) {
                return false;
            }
            let r = t[1..].trim_start();
            if r.len() == t.len() - 1 {
                return false;
            }
            let done = r.starts_with("[x]") || r.starts_with("[X]");
            (done || (!done_only && r.starts_with("[ ]"))) && r[3..].starts_with(char::is_whitespace)
        })
        .count()
}

fn read_text(p: &Path) -> std::io::Result<String> {
    let b = fs::read(p)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}

fn stem_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn unique_path(folder: &Path, stem: &str, ext: &str, ignore: Option<&Path>) -> PathBuf {
    let mut cand = folder.join(format!("{}{}", stem, ext));
    let mut n = 2;
    while fs::symlink_metadata(&cand).is_ok() && ignore.map(|i| i != cand.as_path()).unwrap_or(true) {
        cand = folder.join(format!("{} {}{}", stem, n, ext));
        n += 1;
    }
    cand
}

fn matches_stem(stem: &str, cur: &str) -> bool {
    if cur == stem {
        return true;
    }
    match cur.strip_prefix(stem).and_then(|r| r.strip_prefix(' ')) {
        Some(r) => !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

pub struct Found {
    pub mtime_ns: i128,
    pub size: u64,
    pub mtime: f64,
    pub ctime: f64,
}

pub struct Notes {
    pub root: PathBuf,
    pub index_path: PathBuf,
    pub entries: BTreeMap<String, Json>,
    loaded: bool,
    dirty: bool,
}

impl Notes {
    pub fn new(root: PathBuf, cache: Option<PathBuf>) -> Notes {
        let root = normalize(&root);
        let key = format!("{:016x}", fnv(root.to_string_lossy().as_bytes()));
        let cache = cache.unwrap_or_else(|| xdg("XDG_CACHE_HOME", ".cache").join("kwick").join("notes"));
        Notes { index_path: cache.join(format!("index-{}.json", &key[..12])), root, entries: BTreeMap::new(), loaded: false, dirty: false }
    }

    pub fn open() -> Notes {
        Notes::new(notes_dir(), None)
    }

    pub fn ensure(&self) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(io_msg)
    }

    fn trash(&self) -> PathBuf {
        self.root.join(TRASH)
    }

    pub fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default()
    }

    pub fn abs(&self, id: Option<&str>) -> Result<PathBuf, String> {
        let id = match id {
            Some(i) if !i.is_empty() && !i.starts_with('/') && !i.contains('\0') => i,
            _ => return err("unknown note"),
        };
        let p = normalize(&self.root.join(id));
        if !p.starts_with(&self.root) || p == self.root || !id.ends_with(".md") || !p.to_string_lossy().ends_with(".md") {
            return err("unknown note");
        }
        Ok(p)
    }

    pub fn folder_abs(&self, fid: &str) -> Result<PathBuf, String> {
        let fid = fid.trim_matches('/');
        if fid.is_empty() || fid == "." {
            return Ok(self.root.clone());
        }
        if fid == TRASH {
            return Ok(self.trash());
        }
        let p = normalize(&self.root.join(fid));
        if !p.starts_with(&self.root) || p == self.root || fid.split('/').any(|part| part.starts_with('.')) {
            return err("unknown folder");
        }
        Ok(p)
    }

    fn load_index(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if let Some(data) = fs::read_to_string(&self.index_path).ok().and_then(|t| json::parse(&t).ok()) {
            if data.get("version").and_then(Json::as_f64) == Some(INDEX_VERSION) && data.str_of("root") == Some(&*self.root.to_string_lossy()) {
                if let Some(Json::Obj(es)) = data.get("entries") {
                    for (k, v) in es {
                        if let Json::Obj(_) = v {
                            self.entries.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
        }
    }

    pub fn save_index(&mut self) {
        if !self.dirty {
            return;
        }
        let entries = Json::Obj(self.entries.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        let data = Json::obj().with("version", INDEX_VERSION).with("root", self.root.to_string_lossy().into_owned()).with("entries", entries);
        if write_atomic(&self.index_path, &data.dump()).is_ok() {
            self.dirty = false;
        }
    }

    pub fn walk(&self) -> (BTreeMap<String, Found>, Vec<String>) {
        let mut found = BTreeMap::new();
        let mut folders = Vec::new();
        if !self.root.is_dir() {
            return (found, folders);
        }
        let trash = self.trash();
        let mut stack = vec![(self.root.clone(), 0)];
        while let Some((d, depth)) = stack.pop() {
            let rd = match fs::read_dir(&d) {
                Ok(r) => r,
                Err(_) => continue,
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let ft = match e.file_type() {
                    Ok(t) => t,
                    Err(_) => continue,
                };
                let path = e.path();
                if ft.is_dir() {
                    if name == TRASH && d == self.root {
                        stack.push((path, depth + 1));
                    } else if !name.starts_with('.') && depth < 8 && d != trash {
                        folders.push(self.rel(&path));
                        stack.push((path, depth + 1));
                    }
                } else if name.ends_with(".md") && !name.starts_with('.') && ft.is_file() {
                    if let Ok(m) = e.metadata() {
                        let mtime = m.mtime() as f64 + m.mtime_nsec() as f64 / 1e9;
                        let ctime = m.created().ok().and_then(|c| c.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(m.ctime() as f64);
                        found.insert(self.rel(&path), Found { mtime_ns: m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128, size: m.len(), mtime, ctime });
                    }
                }
            }
        }
        folders.sort_by_key(|f| md::fold(f));
        (found, folders)
    }

    fn thumb(&self, rel: &str, body: &str) -> String {
        let dir = Path::new(rel).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let mut hit = String::new();
        for line in body.split('\n') {
            if !hit.is_empty() {
                break;
            }
            md::replace_links(line, &|bang, _, content| {
                if bang {
                    let t = md::link_target(content);
                    let t = percent_decode(t);
                    if !t.contains("://") || t.starts_with("file://") {
                        let t = t.strip_prefix("file://").unwrap_or(&t).to_string();
                        let p = normalize(&self.root.join(&dir).join(&t));
                        let low = p.to_string_lossy().to_lowercase();
                        if IMAGE_EXT.iter().any(|e| low.ends_with(e)) && p.starts_with(&self.root) {
                            return format!("\u{0}{}\u{0}", p.to_string_lossy());
                        }
                    }
                }
                String::new()
            })
            .split('\u{0}')
            .nth(1)
            .map(|s| hit = s.to_string());
        }
        hit
    }

    pub fn entry_for(&self, rel: &str, text: &str, mtime: f64, ctime: f64) -> Json {
        let (items, body) = split_front(text);
        let title = md::title_of(&body);
        let folder = Path::new(rel).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let deleted = folder == TRASH;
        let modified = time_of(&items, "modified").unwrap_or(mtime);
        let created = time_of(&items, "created").unwrap_or_else(|| ctime.min(mtime));
        let mut e = Json::obj()
            .with("id", rel)
            .with("folder", if deleted { TRASH.to_string() } else { folder })
            .with("title", if title.is_empty() { md::DEFAULT_TITLE.to_string() } else { title.clone() })
            .with("empty", title.is_empty())
            .with("snippet", md::snippet_of(&body, &title))
            .with("modified", modified)
            .with("created", created)
            .with("pinned", front_get(&items, "pinned") == Json::Bool(true))
            .with("images", body.contains("!["))
            .with("thumb", self.thumb(rel, &body))
            .with("checks", count_checks(&body, false))
            .with("done", count_checks(&body, true))
            .with("text", md::fold(&md::plain_of(&body)));
        if deleted {
            e.set("deleted", Json::Num(time_of(&items, "deleted").unwrap_or(mtime)));
            e.set("from", Json::Str(front_get(&items, "folder").as_str().unwrap_or("").to_string()));
        }
        e
    }

    pub fn scan(&mut self) -> Vec<String> {
        self.load_index();
        let (found, folders) = self.walk();
        let gone: Vec<String> = self.entries.keys().filter(|k| !found.contains_key(*k)).cloned().collect();
        for k in gone {
            self.entries.remove(&k);
            self.dirty = true;
        }
        for (rel, f) in &found {
            if let Some(cur) = self.entries.get(rel) {
                if cur.str_of("_m") == Some(&*f.mtime_ns.to_string()) && cur.get("_s").and_then(Json::as_f64) == Some(f.size as f64) {
                    continue;
                }
            }
            let text = match read_text(&self.root.join(rel)) {
                Ok(t) => t,
                Err(_) => continue,
            };
            let mut e = self.entry_for(rel, &text, f.mtime, f.ctime);
            e.set("_m", Json::Str(f.mtime_ns.to_string()));
            e.set("_s", Json::Num(f.size as f64));
            self.entries.insert(rel.clone(), e);
            self.dirty = true;
        }
        self.save_index();
        folders
    }

    pub fn stamp(&self) -> String {
        let (found, folders) = self.walk();
        let mut data = String::new();
        for (rel, f) in &found {
            data.push_str(&format!("{}\0{}\0{}\n", rel, f.mtime_ns, f.size));
        }
        for f in folders {
            data.push_str(&format!("d\0{}\n", f));
        }
        format!("{:016x}", fnv(data.as_bytes()))
    }

    pub fn public(e: &Json) -> Json {
        let mut out = match e {
            Json::Obj(v) => Json::Obj(v.iter().filter(|(k, _)| !k.starts_with('_') && k != "text").cloned().collect()),
            other => other.clone(),
        };
        out.set("mtime", Json::Str(e.str_of("_m").unwrap_or("0").to_string()));
        out
    }

    pub fn listing(&mut self) -> Json {
        let folders = self.scan();
        let notes: Vec<Json> = self.entries.values().map(Notes::public).collect();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for n in &notes {
            *counts.entry(n.str_of("folder").unwrap_or("").to_string()).or_default() += 1;
        }
        let fl: Vec<Json> = folders
            .iter()
            .map(|f| {
                Json::obj()
                    .with("id", f.as_str())
                    .with("name", f.rsplit('/').next().unwrap_or(f))
                    .with("depth", f.matches('/').count())
                    .with("count", *counts.get(f).unwrap_or(&0))
            })
            .collect();
        Json::obj()
            .with("dir", self.root.to_string_lossy().into_owned())
            .with("attachments", self.root.join(ATTACH).to_string_lossy().into_owned())
            .with("folders", fl)
            .with("notes", notes)
            .with("counts", Json::Obj(counts.into_iter().map(|(k, v)| (k, Json::from(v))).collect()))
            .with("stamp", self.stamp())
            .with("retention", RETENTION_DAYS)
    }

    pub fn summary(&mut self, rel: &str) -> Res {
        let p = self.root.join(rel);
        let m = fs::metadata(&p).map_err(io_msg)?;
        let text = read_text(&p).map_err(io_msg)?;
        let mtime = m.mtime() as f64 + m.mtime_nsec() as f64 / 1e9;
        let ctime = m.created().ok().and_then(|c| c.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(m.ctime() as f64);
        let mut e = self.entry_for(rel, &text, mtime, ctime);
        e.set("_m", Json::Str((m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128).to_string()));
        e.set("_s", Json::Num(m.len() as f64));
        self.load_index();
        let out = Notes::public(&e);
        self.entries.insert(rel.to_string(), e);
        self.dirty = true;
        Ok(out)
    }

    fn forget(&mut self, rel: &str) {
        if self.entries.remove(rel).is_some() {
            self.dirty = true;
        }
    }

    pub fn read(&mut self, id: Option<&str>) -> Res {
        let p = self.abs(id)?;
        let text = read_text(&p).map_err(|_| "The note no longer exists.".to_string())?;
        let m = fs::metadata(&p).map_err(io_msg)?;
        let mtime = m.mtime() as f64 + m.mtime_nsec() as f64 / 1e9;
        let (items, body) = split_front(&text);
        Ok(Json::obj()
            .with("id", id.unwrap_or(""))
            .with("body", md::for_editor(&body))
            .with("rich", md::rich_ok(&body))
            .with("source", body.as_str())
            .with("path", p.to_string_lossy().into_owned())
            .with("base", p.parent().unwrap_or(&self.root).to_string_lossy().into_owned())
            .with("mtime", (m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128).to_string())
            .with("pinned", front_get(&items, "pinned") == Json::Bool(true))
            .with("created", time_of(&items, "created").unwrap_or(mtime))
            .with("modified", time_of(&items, "modified").unwrap_or(mtime)))
    }

    pub fn create(&mut self, folder: &str, body: &str, quick: bool) -> Res {
        self.ensure()?;
        let mut d = self.folder_abs(folder)?;
        if d == self.trash() {
            d = self.root.clone();
        }
        fs::create_dir_all(&d).map_err(io_msg)?;
        let stamp = time::now_iso();
        let mut items = Vec::new();
        front_set(&mut items, "created", Some(Json::from(stamp.as_str())));
        front_set(&mut items, "modified", Some(Json::from(stamp.as_str())));
        let body = if body.trim().is_empty() { String::new() } else { md::from_editor(body) };
        let title = md::title_of(&body);
        let name = if !title.is_empty() {
            md::file_name(&title)
        } else if quick {
            let l = time::local(time::now());
            format!("Quick Note {:04}-{:02}-{:02} {:02}.{:02}", l.year, l.month, l.day, l.hour, l.minute)
        } else {
            md::DEFAULT_TITLE.to_string()
        };
        let path = unique_path(&d, &name, ".md", None);
        write_atomic(&path, &join_front(&items, &body)).map_err(io_msg)?;
        let rel = self.rel(&path);
        self.summary(&rel)
    }

    pub fn save(&mut self, id: Option<&str>, markdown: &str, raw: bool, base_mtime: Option<&str>) -> Res {
        let p = self.abs(id)?;
        let id = id.unwrap();
        let text = read_text(&p).ok();
        let (mut items, old_body) = match &text {
            Some(t) => {
                let (i, b) = split_front(t);
                (i, Some(b))
            }
            None => {
                let mut i = Vec::new();
                front_set(&mut i, "created", Some(Json::from(time::now_iso())));
                (i, None)
            }
        };
        let mut body = if raw { markdown.replace("\r\n", "\n") } else { md::from_editor(markdown) };
        if raw && !body.trim().is_empty() {
            body = body.trim_end_matches('\n').to_string() + "\n";
        }
        let mut conflict = false;
        if let (Some(base), Some(_)) = (base_mtime, &text) {
            if let Ok(m) = fs::metadata(&p) {
                let now_ns = (m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128).to_string();
                conflict = !base.is_empty() && base != "0" && now_ns != base && old_body.as_deref() != Some(body.as_str());
            }
        }
        if let Some(ob) = &old_body {
            if ob.trim() == body.trim() {
                let mut s = self.summary(id)?;
                s.set("unchanged", Json::Bool(true));
                return Ok(s);
            }
        }
        if conflict {
            let keep = unique_path(p.parent().unwrap(), &format!("{} (conflict)", stem_of(&p)), ".md", None);
            fs::copy(&p, &keep).map_err(io_msg)?;
        }
        front_set(&mut items, "modified", Some(Json::from(time::now_iso())));
        if front_get(&items, "created") == Json::Null {
            front_set(&mut items, "created", Some(Json::from(time::now_iso())));
        }
        let folder = p.parent().unwrap().to_path_buf();
        let stem = md::file_name(&md::title_of(&body));
        let mut target = p.clone();
        if folder != self.trash() && !matches_stem(&stem, &stem_of(&p)) {
            target = unique_path(&folder, &stem, ".md", Some(&p));
        }
        write_atomic(&p, &join_front(&items, &body)).map_err(io_msg)?;
        if target != p {
            fs::rename(&p, &target).map_err(io_msg)?;
            self.forget(id);
        }
        let rel = self.rel(&target);
        let mut s = self.summary(&rel)?;
        if conflict {
            s.set("conflict", Json::Bool(true));
        }
        Ok(s)
    }

    fn update_front(&mut self, id: &str, values: Vec<(&str, Option<Json>)>) -> Res {
        let p = self.abs(Some(id))?;
        let (mut items, body) = split_front(&read_text(&p).map_err(io_msg)?);
        for (k, v) in values {
            front_set(&mut items, k, v);
        }
        write_atomic(&p, &join_front(&items, &body)).map_err(io_msg)?;
        self.summary(id)
    }

    pub fn pin(&mut self, id: Option<&str>, on: bool) -> Res {
        let id = id.ok_or("unknown note")?.to_string();
        self.update_front(&id, vec![("pinned", if on { Some(Json::Bool(true)) } else { None })])
    }

    pub fn relink(&self, body: &str, new_dir: &Path) -> String {
        let depth = new_dir.strip_prefix(&self.root).map(|r| r.components().count()).unwrap_or(0);
        let prefix = "../".repeat(depth);
        let marker = format!("{}/", ATTACH);
        let mut out = String::new();
        let mut rest = body;
        while let Some(k) = rest.find("](") {
            out.push_str(&rest[..k + 2]);
            let mut after = &rest[k + 2..];
            let mut skipped = after;
            while let Some(r) = skipped.strip_prefix("../") {
                skipped = r;
            }
            if skipped.starts_with(&marker) {
                out.push_str(&prefix);
                after = skipped;
            }
            rest = after;
        }
        out.push_str(rest);
        out
    }

    pub fn move_note(&mut self, id: Option<&str>, folder: &str) -> Res {
        let p = self.abs(id)?;
        let id = id.unwrap();
        let d = self.folder_abs(folder)?;
        if d == self.trash() {
            return self.delete(Some(id));
        }
        if !d.is_dir() {
            return err("The folder no longer exists.");
        }
        if p.parent() == Some(d.as_path()) {
            return self.summary(id);
        }
        let (mut items, body) = split_front(&read_text(&p).map_err(io_msg)?);
        if p.parent() == Some(self.trash().as_path()) {
            front_set(&mut items, "deleted", None);
            front_set(&mut items, "folder", None);
        }
        let target = unique_path(&d, &stem_of(&p), ".md", None);
        write_atomic(&target, &join_front(&items, &self.relink(&body, &d))).map_err(io_msg)?;
        fs::remove_file(&p).map_err(io_msg)?;
        self.forget(id);
        let rel = self.rel(&target);
        self.summary(&rel)
    }

    pub fn duplicate(&mut self, id: Option<&str>) -> Res {
        let p = self.abs(id)?;
        let (mut items, body) = split_front(&read_text(&p).map_err(io_msg)?);
        let stamp = time::now_iso();
        front_set(&mut items, "created", Some(Json::from(stamp.as_str())));
        front_set(&mut items, "modified", Some(Json::from(stamp.as_str())));
        front_set(&mut items, "pinned", None);
        let target = unique_path(p.parent().unwrap(), &stem_of(&p), ".md", None);
        write_atomic(&target, &join_front(&items, &body)).map_err(io_msg)?;
        let rel = self.rel(&target);
        self.summary(&rel)
    }

    pub fn delete(&mut self, id: Option<&str>) -> Res {
        let p = self.abs(id)?;
        let id = id.unwrap();
        let trash = self.trash();
        if p.parent() == Some(trash.as_path()) {
            fs::remove_file(&p).map_err(io_msg)?;
            self.forget(id);
            return Ok(Json::obj().with("id", id).with("removed", true));
        }
        let (mut items, body) = split_front(&read_text(&p).map_err(io_msg)?);
        front_set(&mut items, "deleted", Some(Json::from(time::now_iso())));
        let parent = p.parent().unwrap().to_path_buf();
        front_set(&mut items, "folder", Some(Json::from(if parent == self.root { String::new() } else { self.rel(&parent) })));
        fs::create_dir_all(&trash).map_err(io_msg)?;
        let target = unique_path(&trash, &stem_of(&p), ".md", None);
        write_atomic(&target, &join_front(&items, &self.relink(&body, &trash))).map_err(io_msg)?;
        fs::remove_file(&p).map_err(io_msg)?;
        self.forget(id);
        let rel = self.rel(&target);
        self.summary(&rel)
    }

    pub fn discard(&mut self, id: Option<&str>) -> Res {
        let p = self.abs(id)?;
        let id = id.unwrap();
        let body = match read_text(&p) {
            Ok(t) => split_front(&t).1,
            Err(_) => return Ok(Json::obj().with("id", id).with("removed", false)),
        };
        if !body.trim().is_empty() {
            return Ok(Json::obj().with("id", id).with("removed", false));
        }
        fs::remove_file(&p).map_err(io_msg)?;
        self.forget(id);
        Ok(Json::obj().with("id", id).with("removed", true))
    }

    pub fn restore(&mut self, id: Option<&str>) -> Res {
        let p = self.abs(id)?;
        let id = id.unwrap();
        if p.parent() != Some(self.trash().as_path()) {
            return self.summary(id);
        }
        let (items, _) = split_front(&read_text(&p).map_err(io_msg)?);
        let orig = front_get(&items, "folder").as_str().unwrap_or("").to_string();
        let mut d = self.folder_abs(&orig).unwrap_or_else(|_| self.root.clone());
        if d == self.trash() {
            d = self.root.clone();
        }
        if !d.is_dir() && fs::create_dir_all(&d).is_err() {
            d = self.root.clone();
        }
        let f = if d == self.root { String::new() } else { self.rel(&d) };
        self.move_note(Some(id), &f)
    }

    pub fn empty_trash(&mut self) -> Res {
        let mut n = 0;
        if let Ok(rd) = fs::read_dir(self.trash()) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".md") && fs::remove_file(e.path()).is_ok() {
                    self.forget(&format!("{}/{}", TRASH, name));
                    n += 1;
                }
            }
        }
        self.collect(time::now());
        Ok(Json::obj().with("removed", n as usize))
    }

    pub fn purge(&mut self, now: f64) -> Res {
        let mut n = 0usize;
        if let Ok(rd) = fs::read_dir(self.trash()) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".md") {
                    continue;
                }
                let p = e.path();
                let when = match read_text(&p) {
                    Ok(t) => {
                        let (items, _) = split_front(&t);
                        time_of(&items, "deleted").or_else(|| fs::metadata(&p).ok().map(|m| m.mtime() as f64))
                    }
                    Err(_) => None,
                };
                if let Some(w) = when {
                    if now - w >= RETENTION_DAYS * 86400.0 && fs::remove_file(&p).is_ok() {
                        self.forget(&format!("{}/{}", TRASH, name));
                        n += 1;
                    }
                }
            }
        }
        self.collect(now);
        Ok(Json::obj().with("removed", n))
    }

    pub fn collect(&mut self, now: f64) -> usize {
        let adir = self.root.join(ATTACH);
        if !adir.is_dir() {
            return 0;
        }
        let mut used = HashSet::new();
        let marker = format!("{}/", ATTACH);
        let (found, _) = self.walk();
        for rel in found.keys() {
            if let Ok(text) = read_text(&self.root.join(rel)) {
                let mut rest = text.as_str();
                while let Some(k) = rest.find(&marker) {
                    let after = &rest[k + marker.len()..];
                    let end = after.find(|c: char| c == ')' || c.is_whitespace() || c == '"' || c == '\'' || c == '>').unwrap_or(after.len());
                    used.insert(percent_decode(&after[..end]));
                    rest = &after[end..];
                }
            }
        }
        let mut n = 0;
        if let Ok(rd) = fs::read_dir(&adir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let m = match e.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                if used.contains(&name) || !m.is_file() || now - (m.mtime() as f64) < 86400.0 {
                    continue;
                }
                if fs::remove_file(e.path()).is_ok() {
                    n += 1;
                }
            }
        }
        n
    }

    pub fn attachment_ref(&self, note: &Path, dest: &Path) -> Json {
        let dir = note.parent().unwrap_or(&self.root);
        let depth = dir.strip_prefix(&self.root).map(|r| r.components().count()).unwrap_or(0);
        let rel_from_root = dest.strip_prefix(&self.root).map(|r| r.to_string_lossy().into_owned()).unwrap_or_default();
        let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let low = name.to_lowercase();
        Json::obj()
            .with("name", format!("{}{}", "../".repeat(depth), rel_from_root))
            .with("file", dest.to_string_lossy().into_owned())
            .with("title", Path::new(&name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
            .with("image", IMAGE_EXT.iter().any(|e| low.ends_with(e)))
    }

    pub fn attach(&mut self, id: Option<&str>, src: &str) -> Res {
        let p = self.abs(id)?;
        let raw = src.strip_prefix("file://").unwrap_or(src);
        let mut s = expand(raw);
        if !s.exists() {
            s = expand(&percent_decode(raw));
        }
        if !s.is_file() {
            return err("The file can’t be read.");
        }
        let adir = self.root.join(ATTACH);
        fs::create_dir_all(&adir).map_err(io_msg)?;
        let name = md::safe_attachment_name(&s.to_string_lossy());
        let (stem, ext) = match name.rfind('.') {
            Some(k) if k > 0 => (name[..k].to_string(), name[k..].to_string()),
            _ => (name.clone(), String::new()),
        };
        let mut dest = adir.join(&name);
        if dest.exists() && !same_file(&s, &dest) {
            let mut n = 2;
            while dest.exists() {
                dest = adir.join(format!("{}-{}{}", stem, n, ext));
                n += 1;
            }
        }
        if !dest.exists() {
            fs::copy(&s, &dest).map_err(io_msg)?;
        }
        Ok(self.attachment_ref(&p, &dest))
    }

    pub fn folder_create(&mut self, name: &str, parent: &str) -> Res {
        let name = md::file_name(name);
        if name.is_empty() || name.starts_with('.') {
            return err("That name can’t be used.");
        }
        let base = self.folder_abs(parent)?;
        let mut d = base.join(&name);
        if d.exists() {
            let mut n = 2;
            while base.join(format!("{} {}", name, n)).exists() {
                n += 1;
            }
            d = base.join(format!("{} {}", name, n));
        }
        fs::create_dir_all(&d).map_err(io_msg)?;
        Ok(Json::obj().with("id", self.rel(&d)).with("name", d.file_name().unwrap().to_string_lossy().into_owned()))
    }

    pub fn folder_rename(&mut self, fid: &str, name: &str) -> Res {
        let d = self.folder_abs(fid)?;
        if d == self.root || d == self.trash() {
            return err("This folder can’t be renamed.");
        }
        let name = md::file_name(name);
        if name.is_empty() || name.starts_with('.') {
            return err("That name can’t be used.");
        }
        let target = d.parent().unwrap().join(&name);
        if target == d {
            return Ok(Json::obj().with("id", fid).with("name", name));
        }
        if target.exists() && target.to_string_lossy().to_lowercase() != d.to_string_lossy().to_lowercase() {
            return err("A folder with that name already exists.");
        }
        fs::rename(&d, &target).map_err(io_msg)?;
        let prefix = format!("{}/", fid);
        let stale: Vec<String> = self.entries.keys().filter(|k| k.starts_with(&prefix)).cloned().collect();
        for k in stale {
            self.entries.remove(&k);
        }
        self.dirty = true;
        Ok(Json::obj().with("id", self.rel(&target)).with("name", name))
    }

    pub fn folder_delete(&mut self, fid: &str) -> Res {
        let d = self.folder_abs(fid)?;
        if d == self.root || d == self.trash() {
            return err("This folder can’t be deleted.");
        }
        let mut notes = Vec::new();
        let mut dirs = Vec::new();
        let mut stack = vec![d.clone()];
        while let Some(cur) = stack.pop() {
            dirs.push(cur.clone());
            if let Ok(rd) = fs::read_dir(&cur) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let path = e.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if name.ends_with(".md") && !name.starts_with('.') {
                        notes.push(path);
                    }
                }
            }
        }
        let mut moved = 0usize;
        for n in notes {
            let rel = self.rel(&n);
            if self.delete(Some(&rel)).is_ok() {
                moved += 1;
            }
        }
        let mut kept = false;
        dirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
        for dir in dirs {
            let left = fs::read_dir(&dir).map(|rd| rd.flatten().any(|e| !e.file_name().to_string_lossy().starts_with(".kwick-notes-"))).unwrap_or(false);
            if left || fs::remove_dir(&dir).is_err() {
                kept = true;
            }
        }
        Ok(Json::obj().with("moved", moved).with("kept", kept))
    }

    pub fn search(&mut self, query: &str, scope: Option<&str>, limit: usize) -> Res {
        let terms: Vec<String> = query.split_whitespace().map(md::fold).filter(|t| !t.is_empty()).collect();
        if terms.is_empty() {
            return Ok(Json::obj().with("query", query).with("results", Vec::<Json>::new()));
        }
        self.scan();
        let mut out: Vec<(f64, f64, Json)> = Vec::new();
        for e in self.entries.values() {
            let folder = e.str_of("folder").unwrap_or("");
            match scope {
                None if folder == TRASH => continue,
                Some(s) if s != "*" && s != folder => continue,
                _ => {}
            }
            let title = md::fold(e.str_of("title").unwrap_or(""));
            let text = e.str_of("text").unwrap_or("");
            if !terms.iter().all(|t| title.contains(t.as_str()) || text.contains(t.as_str())) {
                continue;
            }
            let score = terms.iter().map(|t| if title.contains(t.as_str()) { 3.0 } else { 1.0 }).sum::<f64>() + if title.starts_with(terms[0].as_str()) { 0.5 } else { 0.0 };
            let modified = e.get("modified").and_then(Json::as_f64).unwrap_or(0.0);
            out.push((score, modified, Json::obj().with("id", e.str_of("id").unwrap_or("")).with("score", score).with("match", match_snippet(e, &terms))));
        }
        out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap().then(b.1.partial_cmp(&a.1).unwrap()));
        let results: Vec<Json> = out.into_iter().take(limit).map(|r| r.2).collect();
        Ok(Json::obj().with("query", query).with("results", results))
    }

    pub fn export(&mut self, id: Option<&str>, fmt: &str, dest: &str) -> Res {
        let p = self.abs(id)?;
        let (_, body) = split_front(&read_text(&p).map_err(io_msg)?);
        let dest = expand(dest.strip_prefix("file://").unwrap_or(dest));
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(io_msg)?;
        }
        if fmt == "txt" {
            write_atomic(&dest, &md::to_text(&body)).map_err(io_msg)?;
            return Ok(Json::obj().with("path", dest.to_string_lossy().into_owned()));
        }
        if fmt != "md" {
            return err("unknown format");
        }
        let files_dir = PathBuf::from(format!("{} files", dest.with_extension("").to_string_lossy()));
        let files_name = files_dir.file_name().unwrap().to_string_lossy().into_owned();
        let note_dir = p.parent().unwrap().to_path_buf();
        let copied = std::cell::RefCell::new(BTreeMap::<PathBuf, String>::new());
        let root = self.root.clone();
        let out = md::each_line(&body, |line| {
            md::replace_links(line, &|bang, label, content| {
                let target = md::link_target(content);
                let original = format!("{}[{}]({})", if bang { "!" } else { "" }, label, content);
                let local = percent_decode(target);
                let is_url = local.split_once(':').map(|(s, _)| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) && s.chars().next().unwrap().is_ascii_alphabetic()).unwrap_or(false);
                if is_url && !local.starts_with("file:") {
                    return original;
                }
                let src = normalize(&note_dir.join(local.strip_prefix("file://").unwrap_or(&local)));
                if !src.is_file() || !src.starts_with(&root) {
                    return original;
                }
                let mut c = copied.borrow_mut();
                if !c.contains_key(&src) {
                    let name = src.file_name().unwrap().to_string_lossy().into_owned();
                    if fs::create_dir_all(&files_dir).is_err() || fs::copy(&src, files_dir.join(&name)).is_err() {
                        return original;
                    }
                    c.insert(src.clone(), format!("{}/{}", files_name, name));
                }
                format!("{}[{}]({})", if bang { "!" } else { "" }, label, percent_encode(&c[&src]))
            })
        });
        let out = if out.ends_with('\n') { out } else { out + "\n" };
        write_atomic(&dest, &out).map_err(io_msg)?;
        let n = copied.borrow().len();
        Ok(Json::obj().with("path", dest.to_string_lossy().into_owned()).with("files", n))
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::read(a), fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn match_snippet(e: &Json, terms: &[String]) -> String {
    let mut text = e.str_of("text").unwrap_or("");
    if let Some((head, rest)) = text.split_once('\n') {
        if head == md::fold(e.str_of("title").unwrap_or("")) && terms.iter().any(|t| rest.contains(t.as_str())) {
            text = rest;
        }
    }
    let first = terms.iter().filter_map(|t| text.find(t.as_str())).min();
    let first = match first {
        Some(f) => f,
        None => return e.str_of("snippet").unwrap_or("").to_string(),
    };
    let start = text[..first].rfind('\n').map(|k| k + 1).unwrap_or(0);
    let end = text[first..].find('\n').map(|k| k + first).unwrap_or(text.len());
    let line = &text[start..end];
    let off = text[start..first].chars().count();
    let chars: Vec<char> = line.chars().collect();
    let shown: String = if off > 60 {
        let from = off - 40;
        let cut = chars[..from].iter().rposition(|c| *c == ' ').map(|k| k + 1).unwrap_or(from);
        std::iter::once('\u{2026}').chain(chars[cut..].iter().cloned()).collect()
    } else {
        line.to_string()
    };
    shown.chars().take(md::SNIPPET_MAX).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);

    impl Drop for Tmp {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn setup() -> (Tmp, Notes) {
        let d = std::env::temp_dir().join(format!("kwick-notes-test-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&d).unwrap();
        let n = Notes::new(d.join("Notes"), Some(d.join("cache")));
        n.ensure().unwrap();
        (Tmp(d), n)
    }

    fn write(p: &Path, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    fn id(j: &Json) -> String {
        j.str_of("id").unwrap().to_string()
    }

    fn ids(n: &mut Notes, folder: Option<&str>) -> Vec<String> {
        let l = n.listing();
        let mut v: Vec<String> = match l.get("notes") {
            Some(Json::Arr(a)) => a.iter().filter(|x| folder.map(|f| x.str_of("folder") == Some(f)).unwrap_or(true)).map(id).collect(),
            _ => vec![],
        };
        v.sort();
        v
    }

    #[test]
    fn front_matter_round_trip() {
        let text = "---\nid: abc\ntags:\n  - a\n  - b\nmodified: 2026-01-02T03:04:05+00:00\n---\n\n# Hi\n\nbody\n";
        let (mut items, body) = split_front(text);
        assert_eq!(body, "# Hi\n\nbody\n");
        assert_eq!(front_get(&items, "id"), Json::from("abc"));
        front_set(&mut items, "pinned", Some(Json::Bool(true)));
        let out = join_front(&items, &body);
        assert!(out.contains("tags:\n  - a\n  - b\n"));
        assert!(out.contains("pinned: true\n"));
        let (items2, body2) = split_front(&out);
        assert_eq!(body2.trim(), body.trim());
        assert_eq!(front_get(&items2, "pinned"), Json::Bool(true));
        assert_eq!(split_front("just text\n---\nmore").1, "just text\n---\nmore");
        let (i3, b3) = split_front("\u{feff}---\r\npinned: true\r\n---\r\nhello\r\n");
        assert_eq!(front_get(&i3, "pinned"), Json::Bool(true));
        assert_eq!(b3, "hello\n");
        assert_eq!(yaml_dump(&Json::from("a: b")), "\"a: b\"");
        assert_eq!(yaml_dump(&Json::from("yes")), "\"yes\"");
        assert_eq!(yaml_value("'it''s'"), Json::from("it's"));
    }

    #[test]
    fn create_save_rename() {
        let (_t, mut n) = setup();
        let s = n.create("", "", false).unwrap();
        assert_eq!(id(&s), "New Note.md");
        let s = n.save(Some("New Note.md"), "# Shopping\n\nmilk\n", false, None).unwrap();
        assert_eq!(id(&s), "Shopping.md");
        assert_eq!(s.str_of("snippet"), Some("milk"));
        let text = fs::read_to_string(n.root.join("Shopping.md")).unwrap();
        assert!(text.starts_with("---\ncreated: "));
        assert!(text.ends_with("---\n\n# Shopping\n\nmilk\n"));
        assert!(!n.root.join("New Note.md").exists());
        let a = n.create("", "", false).unwrap();
        let b = n.save(Some(&id(&a)), "Shopping\n", false, None).unwrap();
        assert_eq!(id(&b), "Shopping 2.md");
        let b2 = n.save(Some("Shopping 2.md"), "Shopping\n\nmore\n", false, None).unwrap();
        assert_eq!(id(&b2), "Shopping 2.md");
        let u = n.save(Some("Shopping 2.md"), "Shopping\n\nmore\n", false, None).unwrap();
        assert_eq!(u.get("unchanged"), Some(&Json::Bool(true)));
    }

    #[test]
    fn conflict_copy() {
        let (_t, mut n) = setup();
        let s = n.create("", "Doc\n\none\n", false).unwrap();
        let base = n.read(Some(&id(&s))).unwrap().str_of("mtime").unwrap().to_string();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let p = n.root.join(id(&s));
        let (items, _) = split_front(&fs::read_to_string(&p).unwrap());
        fs::write(&p, join_front(&items, "Doc\n\nfrom another computer\n")).unwrap();
        let r = n.save(Some(&id(&s)), "Doc\n\nmine\n", false, Some(&base)).unwrap();
        assert_eq!(r.get("conflict"), Some(&Json::Bool(true)));
        assert!(fs::read_to_string(n.root.join("Doc (conflict).md")).unwrap().contains("from another computer"));
    }

    #[test]
    fn listing_hidden_and_external() {
        let (_t, mut n) = setup();
        write(&n.root.join("plain.md"), "From grep land\n\nwith text");
        write(&n.root.join("Work/plan.md"), "---\npinned: yes\n---\nPlan\n");
        write(&n.root.join(".git/x.md"), "nope");
        write(&n.root.join("Work/readme.txt"), "nope");
        assert_eq!(ids(&mut n, None), vec!["Work/plan.md", "plain.md"]);
        let l = n.listing();
        let f = l.get("folders").unwrap();
        assert_eq!(f, &Json::Arr(vec![Json::obj().with("id", "Work").with("name", "Work").with("depth", 0usize).with("count", 1usize)]));
        assert!(n.index_path.is_file());
        let mut fresh = Notes::new(n.root.clone(), n.index_path.parent().map(Path::to_path_buf));
        fresh.load_index();
        assert!(fresh.entries.contains_key("plain.md"));
    }

    #[test]
    fn trash_cycle() {
        let (_t, mut n) = setup();
        fs::create_dir_all(n.root.join("Work")).unwrap();
        let s = n.create("Work", "Report\n", false).unwrap();
        let t = n.delete(Some(&id(&s))).unwrap();
        assert_eq!(t.str_of("folder"), Some(TRASH));
        assert_eq!(t.str_of("from"), Some("Work"));
        let r = n.restore(Some(&id(&t))).unwrap();
        assert_eq!(id(&r), "Work/Report.md");
        let text = fs::read_to_string(n.root.join("Work/Report.md")).unwrap();
        assert!(!text.contains("deleted:") && !text.contains("folder:"));
        let t = n.delete(Some("Work/Report.md")).unwrap();
        assert_eq!(n.delete(Some(&id(&t))).unwrap().get("removed"), Some(&Json::Bool(true)));
        let o = id(&n.create("", "Old\n", false).unwrap());
        let old = n.delete(Some(&o)).unwrap();
        let p = n.root.join(id(&old));
        let (mut items, body) = split_front(&fs::read_to_string(&p).unwrap());
        front_set(&mut items, "deleted", Some(Json::from(time::iso(time::now() - 31.0 * 86400.0))));
        fs::write(&p, join_front(&items, &body)).unwrap();
        let w = id(&n.create("", "New\n", false).unwrap());
        let newer = n.delete(Some(&w)).unwrap();
        assert_eq!(n.purge(time::now()).unwrap().get("removed"), Some(&Json::Num(1.0)));
        assert_eq!(ids(&mut n, None), vec![id(&newer)]);
        assert_eq!(n.search("new", None, 50).unwrap().get("results"), Some(&Json::Arr(vec![])));
        assert_eq!(n.empty_trash().unwrap().get("removed"), Some(&Json::Num(1.0)));
    }

    #[test]
    fn attachments() {
        let (t, mut n) = setup();
        fs::create_dir_all(n.root.join("Trips")).unwrap();
        let s = n.create("Trips", "Trip\n", false).unwrap();
        let src = t.0.join("My Photo.PNG");
        fs::write(&src, "png").unwrap();
        let a = n.attach(Some(&id(&s)), &src.to_string_lossy()).unwrap();
        assert_eq!(a.str_of("name"), Some("../.attachments/My-Photo.png"));
        assert_eq!(a.get("image"), Some(&Json::Bool(true)));
        let b = n.attach(Some(&id(&s)), &format!("file://{}", src.to_string_lossy())).unwrap();
        assert_eq!(a.str_of("name"), b.str_of("name"));
        let other = t.0.join("x/My Photo.png");
        write(&other, "different");
        let c = n.attach(Some(&id(&s)), &other.to_string_lossy()).unwrap();
        assert_eq!(c.str_of("name"), Some("../.attachments/My-Photo-2.png"));
        let moved = n.save(Some(&id(&s)), "Trip\n\n![p](../.attachments/My-Photo.png)\n", false, None).unwrap();
        let m = n.move_note(Some(&id(&moved)), "").unwrap();
        assert!(fs::read_to_string(n.root.join(id(&m))).unwrap().contains("](.attachments/My-Photo.png)"));
        assert_eq!(n.entries.get(&id(&m)).unwrap().str_of("thumb").map(|s| s.ends_with("My-Photo.png")), Some(true));
        let tr = n.delete(Some(&id(&m))).unwrap();
        assert!(fs::read_to_string(n.root.join(id(&tr))).unwrap().contains("](../.attachments/My-Photo.png)"));
        let out = t.0.join("out/Pic.md");
        let s2 = n.create("", "Pic\n\n![pic](.attachments/My-Photo.png) [web](https://kwickos.org)\n", false).unwrap();
        let r = n.export(Some(&id(&s2)), "md", &out.to_string_lossy()).unwrap();
        assert_eq!(r.get("files"), Some(&Json::Num(1.0)));
        let text = fs::read_to_string(&out).unwrap();
        assert!(text.contains("![pic](Pic%20files/My-Photo.png)"));
        assert!(text.contains("[web](https://kwickos.org)"));
        assert!(t.0.join("out/Pic files/My-Photo.png").is_file());
    }

    #[test]
    fn folders() {
        let (_t, mut n) = setup();
        assert_eq!(id(&n.folder_create("Recipes", "").unwrap()), "Recipes");
        assert_eq!(id(&n.folder_create("Recipes", "").unwrap()), "Recipes 2");
        assert_eq!(id(&n.folder_create("Soups", "Recipes").unwrap()), "Recipes/Soups");
        n.create("Recipes/Soups", "Tomato\n", false).unwrap();
        assert_eq!(id(&n.folder_rename("Recipes", "Cooking").unwrap()), "Cooking");
        assert_eq!(ids(&mut n, None), vec!["Cooking/Soups/Tomato.md"]);
        let d = n.folder_delete("Cooking").unwrap();
        assert_eq!(d.get("moved"), Some(&Json::Num(1.0)));
        assert!(!n.root.join("Cooking").exists());
        assert!(n.folder_rename("", "x").is_err());
        assert!(n.folder_delete(TRASH).is_err());
        assert!(n.abs(Some("../x.md")).is_err());
        assert!(n.abs(Some("/etc/passwd")).is_err());
        assert!(n.folder_abs(".attachments").is_err());
    }

    #[test]
    fn search_words() {
        let (_t, mut n) = setup();
        n.create("", "Café plans\n\nMeet at noon\n", false).unwrap();
        n.create("", "Other\n\ncafe is closed\n", false).unwrap();
        let r = n.search("cafe", None, 50).unwrap();
        let res = match r.get("results") {
            Some(Json::Arr(a)) => a.clone(),
            _ => vec![],
        };
        assert_eq!(res.len(), 2);
        assert_eq!(id(&res[0]), "Café plans.md");
        let r = n.search("CAFÉ noon", None, 50).unwrap();
        let res = match r.get("results") {
            Some(Json::Arr(a)) => a.clone(),
            _ => vec![],
        };
        assert_eq!(res.len(), 1);
        assert!(res[0].str_of("match").unwrap().contains("noon"));
    }

    #[test]
    fn search_speed() {
        let (_t, mut n) = setup();
        for i in 0..1000 {
            write(&n.root.join(format!("n{:04}.md", i)), &format!("Note {}\n\n{}\n", i, "lorem ipsum dolor ".repeat(40)));
        }
        n.listing();
        let t = std::time::Instant::now();
        for q in ["lorem", "note 39", "nothing"] {
            n.search(q, None, 500).unwrap();
        }
        assert!(t.elapsed().as_millis() < 1500);
    }

    #[test]
    fn discard_and_pin() {
        let (_t, mut n) = setup();
        let e = n.create("", "", false).unwrap();
        assert_eq!(n.discard(Some(&id(&e))).unwrap().get("removed"), Some(&Json::Bool(true)));
        let s = n.create("", "Keep\n", false).unwrap();
        assert_eq!(n.discard(Some(&id(&s))).unwrap().get("removed"), Some(&Json::Bool(false)));
        assert_eq!(n.pin(Some(&id(&s)), true).unwrap().get("pinned"), Some(&Json::Bool(true)));
        let d = n.duplicate(Some(&id(&s))).unwrap();
        assert_eq!(id(&d), "Keep 2.md");
        assert_eq!(d.get("pinned"), Some(&Json::Bool(false)));
        assert!(id(&n.create("", "", true).unwrap()).starts_with("Quick Note "));
    }
}
