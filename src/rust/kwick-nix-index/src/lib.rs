pub mod fetch;
pub mod py;

use py::{get_str, is_file, join, load_obj, mtime, now, py_str, truthy, Obj};
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{BufRead, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::sync::{Arc, Mutex};

pub const FIELDS: [&str; 8] = ["attr", "pname", "version", "description", "homepage", "license", "flags", "main"];
pub const STALE: i64 = 86400;

pub fn pins() -> String {
    py::env_or("KWICK_NIX_PINS", "/usr/lib/kwick/nix/nix.env")
}

pub fn conf() -> String {
    py::env_or("KWICK_NIX_CONF", "/etc/kwick/nix.conf")
}

pub fn sys_cache() -> String {
    py::env_or("KWICK_NIX_CACHE", "/var/cache/kwick/nix")
}

pub fn channels() -> String {
    py::env_or("KWICK_NIX_CHANNELS", "https://channels.nixos.org")
}

pub fn home() -> String {
    py::home()
}

pub fn user_cache() -> String {
    let base = py::env_nonempty_or("XDG_CACHE_HOME", &join(&home(), ".cache"));
    join(&join(&base, "kwick"), "nix")
}

pub fn attr_ok(s: &str) -> bool {
    let s = py::dollar(s);
    let parts: Vec<&str> = s.split('.').collect();
    if parts.is_empty() || parts.len() > 5 {
        return false;
    }
    parts.iter().all(|p| {
        let mut it = p.chars();
        match it.next() {
            Some(c) if c.is_ascii_alphabetic() || c == '_' => it.all(|c| c.is_ascii_alphanumeric() || "_'+-".contains(c)),
            _ => false,
        }
    })
}

pub fn read_env(path: &str) -> Vec<(String, String)> {
    let mut res = Vec::new();
    let text = match py::read_text(path) {
        Ok(t) => t,
        Err(_) => return res,
    };
    for l in text.lines() {
        let l = py::strip(l);
        if l.is_empty() || l.starts_with('#') || !l.contains('=') {
            continue;
        }
        let (k, v) = l.split_once('=').unwrap_or((l, ""));
        res.push((py::strip(k).to_string(), py::strip(v).trim_matches(|c| c == '"' || c == '\'').to_string()));
    }
    res
}

static SETTINGS: Mutex<Option<((String, String), HashMap<String, String>)>> = Mutex::new(None);

fn branch_ok(s: &str) -> bool {
    let s = py::dollar(s);
    !s.is_empty() && s.chars().count() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub fn settings() -> HashMap<String, String> {
    let key = (pins(), conf());
    let mut g = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, v)) = g.as_ref() {
        if *k == key {
            return v.clone();
        }
    }
    let mut s = HashMap::new();
    s.insert("NIXPKGS_BRANCH".to_string(), "nixos-26.05".to_string());
    for (k, v) in read_env(&key.0) {
        s.insert(k, v);
    }
    for (k, v) in read_env(&key.1) {
        if k == "NIXPKGS_BRANCH" || k == "GC_OLDER_THAN" {
            s.insert(k, v);
        }
    }
    if !branch_ok(&s["NIXPKGS_BRANCH"]) {
        s.insert("NIXPKGS_BRANCH".to_string(), "nixos-26.05".to_string());
    }
    *g = Some((key, s.clone()));
    s
}

pub fn branch() -> String {
    settings().get("NIXPKGS_BRANCH").cloned().unwrap_or_default()
}

pub fn nix_system() -> String {
    let m = match std::env::var("KWICK_NIX_MACHINE") {
        Ok(v) if !v.is_empty() => v,
        _ => py::machine(),
    };
    match m.as_str() {
        "x86_64" | "amd64" => "x86_64-linux".into(),
        "aarch64" | "arm64" => "aarch64-linux".into(),
        "riscv64" => "riscv64-linux".into(),
        _ => format!("{}-linux", m),
    }
}

pub fn index_name(branch: &str, system: &str) -> String {
    format!("index-{}-{}", branch, system)
}

pub fn index_path(prefer_user: bool) -> Option<String> {
    let name = index_name(&branch(), &nix_system());
    let sysp = join(&sys_cache(), &format!("{}.tsv", name));
    let usrp = join(&user_cache(), &format!("{}.tsv", name));
    let cands = if prefer_user { [usrp, sysp] } else { [sysp, usrp] };
    let mut best: Option<(String, f64)> = None;
    for p in cands {
        if !is_file(&p) {
            continue;
        }
        let m = mtime(&p).unwrap_or(0.0);
        if best.as_ref().map(|b| m > b.1).unwrap_or(true) {
            best = Some((p, m));
        }
    }
    best.map(|b| b.0)
}

pub fn meta_path(tsv: &str) -> String {
    let cut = tsv.char_indices().rev().nth(3).map(|(i, _)| i).unwrap_or(0);
    format!("{}.meta", &tsv[..cut])
}

pub fn load_meta(tsv: &str) -> Obj {
    load_obj(&meta_path(tsv))
}

pub fn writable_cache() -> Option<String> {
    for d in [sys_cache(), user_cache()] {
        if fs::create_dir_all(&d).is_ok() && py::access(&d, libc::W_OK) {
            return Some(d);
        }
    }
    None
}

pub fn channel(branch: &str) -> Result<(String, String), String> {
    let (body, fin) = fetch::get(&format!("{}/{}/git-revision", channels().trim_end_matches('/'), branch), 60)?;
    let rev = py::strip(&String::from_utf8_lossy(&body)).to_string();
    let r = py::dollar(&rev);
    if !(r.len() == 40 && r.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))) {
        return Err("ValueError: unexpected git revision from the channel".into());
    }
    let base = match fin.rfind('/') {
        Some(i) => fin[..i].to_string(),
        None => fin.clone(),
    };
    Ok((rev, base))
}

pub fn clean(v: &Value, n: usize) -> String {
    let s = if truthy(v) { py_str(v) } else { String::new() };
    clean_str(&s, n)
}

pub fn clean_str(s: &str, n: usize) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = false;
    for c in s.chars() {
        if c == '\t' || c == '\r' || c == '\n' {
            if !run {
                out.push(' ');
            }
            run = true;
        } else {
            out.push(c);
            run = false;
        }
    }
    py::chars_prefix(py::strip(&out), n).to_string()
}

pub fn license_name(lic: &Value) -> String {
    match lic {
        Value::Array(a) => a.iter().take(3).map(license_name).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
        Value::Object(o) => {
            for k in ["spdxId", "shortName", "fullName"] {
                if let Some(v) = o.get(k) {
                    if truthy(v) {
                        return py_str(v);
                    }
                }
            }
            String::new()
        }
        v => {
            if truthy(v) {
                py_str(v)
            } else {
                String::new()
            }
        }
    }
}

pub fn is_unfree(lic: &Value) -> bool {
    match lic {
        Value::Array(a) => a.iter().any(is_unfree),
        Value::Object(o) => o.get("free") == Some(&Value::Bool(false)),
        _ => false,
    }
}

pub type Row = [String; 8];

fn contains_str(v: &Value, s: &str) -> bool {
    match v {
        Value::Array(a) => a.iter().any(|x| x.as_str() == Some(s)),
        Value::Object(o) => o.contains_key(s),
        Value::String(t) => t.contains(s),
        _ => false,
    }
}

pub fn row_for(attr: &str, pkg: &Value, system: &str) -> Option<Row> {
    let pkg = pkg.as_object()?;
    if !attr_ok(attr) {
        return None;
    }
    let empty = Obj::new();
    let m = match pkg.get("meta") {
        Some(Value::Object(o)) => o,
        _ => &empty,
    };
    if py::opt_truthy(m.get("broken")) {
        return None;
    }
    if let Some(Value::Array(pl)) = m.get("platforms") {
        if !pl.is_empty() && !pl.iter().any(|x| x.as_str() == Some(system)) {
            return None;
        }
    }
    if let Some(bp) = m.get("badPlatforms") {
        if truthy(bp) && contains_str(bp, system) {
            return None;
        }
    }
    let lic = m.get("license").cloned().unwrap_or(Value::Null);
    let mut flags = String::new();
    if is_unfree(&lic) || py::opt_truthy(m.get("unfree")) {
        flags.push('u');
    }
    if py::opt_truthy(m.get("insecure")) || py::opt_truthy(m.get("knownVulnerabilities")) {
        flags.push('i');
    }
    let home = match m.get("homepage") {
        Some(Value::Array(a)) => a.first().cloned().unwrap_or(Value::String(String::new())),
        Some(v) => v.clone(),
        None => Value::Null,
    };
    let pname = match pkg.get("pname") {
        Some(v) if truthy(v) => v.clone(),
        _ => Value::String(attr.to_string()),
    };
    let null = Value::Null;
    Some([
        attr.to_string(),
        clean(&pname, 120),
        clean(pkg.get("version").unwrap_or(&null), 80),
        clean(m.get("description").unwrap_or(&null), 300),
        clean(&home, 200),
        clean_str(&license_name(&lic), 80),
        flags,
        clean(m.get("mainProgram").unwrap_or(&null), 80),
    ])
}

struct TopSeed<'a, F: FnMut(String, Value)>(&'a mut F);
struct PkgsSeed<'a, F: FnMut(String, Value)>(&'a mut F);

impl<'de, 'a, F: FnMut(String, Value)> DeserializeSeed<'de> for TopSeed<'a, F> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de, 'a, F: FnMut(String, Value)> Visitor<'de> for TopSeed<'a, F> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("bad index: expected '{'")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(k) = map.next_key::<String>()? {
            if k == "packages" {
                map.next_value_seed(PkgsSeed(&mut *self.0))?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

impl<'de, 'a, F: FnMut(String, Value)> DeserializeSeed<'de> for PkgsSeed<'a, F> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_map(self)
    }
}

impl<'de, 'a, F: FnMut(String, Value)> Visitor<'de> for PkgsSeed<'a, F> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("bad index: expected '{'")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(k) = map.next_key::<String>()? {
            let v: Value = map.next_value()?;
            (self.0)(k, v);
        }
        Ok(())
    }
}

pub fn stream_packages<R: Read, F: FnMut(String, Value)>(r: R, mut f: F) -> Result<(), String> {
    let mut de = serde_json::Deserializer::from_reader(std::io::BufReader::with_capacity(1 << 20, r));
    TopSeed(&mut f).deserialize(&mut de).map_err(|e| {
        if e.is_eof() {
            "ValueError: truncated index".to_string()
        } else {
            format!("ValueError: bad index: {}", e)
        }
    })
}

pub fn decompressed(path: &str) -> Result<Box<dyn Read>, String> {
    let f = fs::File::open(path).map_err(|e| format!("FileNotFoundError: {}: '{}'", e, path))?;
    if path.ends_with(".br") {
        Ok(Box::new(brotli_decompressor::Decompressor::new(f, 1 << 20)))
    } else {
        Ok(Box::new(f))
    }
}

pub fn write_json(path: &str, obj: &Value) -> std::io::Result<()> {
    let tmp = format!("{}.new", path);
    py::write_atomic(path, &tmp, py::dumps_ascii(obj).as_bytes())
}

pub fn build(force: bool, if_stale: Option<i64>, source: Option<&str>) -> Result<Value, String> {
    let branch = branch();
    let system = nix_system();
    let d = match writable_cache() {
        Some(d) => d,
        None => return Ok(json!({"ok": false, "error": "no writable cache folder"})),
    };
    let base = join(&d, &index_name(&branch, &system));
    let tsv = format!("{}.tsv", base);
    let metaf = format!("{}.meta", base);
    let mut meta = if is_file(&tsv) { load_meta(&tsv) } else { Obj::new() };
    let built = meta.get("built").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if let Some(st) = if_stale {
        if !meta.is_empty() && now() - built < st as f64 && !force {
            return Ok(json!({"ok": true, "changed": false, "revision": meta.get("revision").cloned().unwrap_or(json!("")), "count": meta.get("count").cloned().unwrap_or(json!(0)), "path": tsv}));
        }
    }
    let rev;
    let src;
    if let Some(s) = source {
        rev = "local".to_string();
        src = s.to_string();
    } else {
        let (r, rel) = channel(&branch)?;
        if meta.get("revision").and_then(|v| v.as_str()) == Some(r.as_str()) && !force {
            meta.insert("built".into(), json!(now() as i64));
            write_json(&metaf, &Value::Object(meta.clone())).map_err(|e| format!("OSError: {}", e))?;
            return Ok(json!({"ok": true, "changed": false, "revision": r, "count": meta.get("count").cloned().unwrap_or(json!(0)), "path": tsv}));
        }
        rev = r;
        src = join(&d, "packages.json.br");
        fetch::download(&format!("{}/packages.json.br", rel), &src, 900)?;
    }
    let mut rows: Vec<Row> = Vec::new();
    let res = decompressed(&src).and_then(|r| {
        stream_packages(r, |attr, pkg| {
            if let Some(r) = row_for(&attr, &pkg, &system) {
                rows.push(r);
            }
        })
    });
    if source.is_none() {
        let _ = fs::remove_file(&src);
    }
    res?;
    if rows.is_empty() {
        return Ok(json!({"ok": false, "error": "the nixpkgs index looks empty"}));
    }
    rows.sort_by_cached_key(|r| r[0].to_lowercase());
    let mut buf = Vec::with_capacity(rows.len() * 160);
    for r in &rows {
        buf.extend_from_slice(r.join("\t").as_bytes());
        buf.push(b'\n');
    }
    py::write_atomic(&tsv, &format!("{}.tsv.new", base), &buf).map_err(|e| format!("OSError: {}", e))?;
    let meta = json!({"branch": branch, "system": system, "revision": rev, "built": now() as i64, "count": rows.len()});
    write_json(&metaf, &meta).map_err(|e| format!("OSError: {}", e))?;
    for p in [&tsv, &metaf] {
        let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o644));
    }
    Ok(json!({"ok": true, "changed": true, "revision": rev, "count": rows.len(), "path": tsv}))
}

pub fn parse(line: &[u8]) -> Option<Obj> {
    let s = String::from_utf8_lossy(line);
    let p: Vec<&str> = s.split('\t').collect();
    if p.len() < FIELDS.len() {
        return None;
    }
    let mut o = Obj::new();
    for (k, v) in FIELDS.iter().zip(p.iter()) {
        o.insert((*k).to_string(), Value::String((*v).to_string()));
    }
    Some(o)
}

pub fn rows(path: Option<&str>) -> Vec<Obj> {
    let path = match path.map(|s| s.to_string()).or_else(|| index_path(false)) {
        Some(p) => p,
        None => return Vec::new(),
    };
    let mut res = Vec::new();
    if let Ok(f) = fs::File::open(&path) {
        for l in std::io::BufReader::new(f).split(b'\n').map_while(Result::ok) {
            if let Some(o) = parse(&l) {
                res.push(o);
            }
        }
    }
    res
}

pub struct Raw {
    pub data: Vec<u8>,
    pub low: Vec<u8>,
}

static RAW: Mutex<Option<((String, i64, i64, u64), Arc<Raw>)>> = Mutex::new(None);

pub fn raw(path: &str) -> Arc<Raw> {
    let st = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return Arc::new(Raw { data: Vec::new(), low: Vec::new() }),
    };
    let key = (path.to_string(), st.mtime(), st.mtime_nsec(), st.size());
    let mut g = RAW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, r)) = g.as_ref() {
        if *k == key {
            return r.clone();
        }
    }
    let mut data = Vec::with_capacity(st.size() as usize + 1);
    data.push(b'\n');
    if let Ok(mut f) = fs::File::open(path) {
        let _ = f.read_to_end(&mut data);
    }
    let low = data.to_ascii_lowercase();
    let r = Arc::new(Raw { data, low });
    *g = Some((key, r.clone()));
    r
}

fn line_at(data: &[u8], start: usize) -> &[u8] {
    let e = memchr::memchr(b'\n', &data[start..]).map(|x| start + x).unwrap_or(data.len());
    &data[start..e]
}

pub fn lookup(attrs: &[String], path: Option<&str>) -> HashMap<String, Obj> {
    let mut res = HashMap::new();
    let want: HashSet<&String> = attrs.iter().filter(|a| !a.is_empty()).collect();
    let path = match path.map(|s| s.to_string()).or_else(|| index_path(false)) {
        Some(p) => p,
        None => return res,
    };
    if want.is_empty() {
        return res;
    }
    let r = raw(&path);
    for a in want {
        let mut needle = Vec::with_capacity(a.len() + 2);
        needle.push(b'\n');
        needle.extend_from_slice(a.as_bytes());
        needle.push(b'\t');
        if let Some(i) = memchr::memmem::find(&r.data, &needle) {
            if let Some(o) = parse(line_at(&r.data, i + 1)) {
                res.insert(get_str(&o, "attr").to_string(), o);
            }
        }
    }
    res
}

pub fn match_ranges(r: &Raw, words: &[String], cap: usize) -> Vec<(usize, usize)> {
    let keys: Vec<Vec<u8>> = words.iter().map(|w| w.as_bytes().to_vec()).collect();
    let key = py::first_longest(&keys).to_vec();
    let low = &r.low;
    let mut out = Vec::new();
    let mut exn = Vec::with_capacity(key.len() + 2);
    exn.push(b'\n');
    exn.extend_from_slice(&key);
    exn.push(b'\t');
    let exact = memchr::memmem::find(low, &exn);
    if let Some(x) = exact {
        let e = memchr::memchr(b'\n', &low[x + 1..]).map(|y| x + 1 + y).unwrap_or(low.len());
        out.push((x + 1, e));
    }
    let finder = memchr::memmem::Finder::new(&key);
    let others: Vec<memchr::memmem::Finder> = keys.iter().filter(|k| **k != key).map(|k| memchr::memmem::Finder::new(k)).collect();
    let mut pos = 0usize;
    while out.len() < cap {
        if pos > low.len() {
            break;
        }
        let i = match finder.find(&low[pos..]) {
            Some(i) => pos + i,
            None => break,
        };
        let s = memchr::memrchr(b'\n', &low[..i]).map(|x| x + 1).unwrap_or(0);
        let e = memchr::memchr(b'\n', &low[i..]).map(|x| i + x).unwrap_or(low.len());
        pos = e + 1;
        if Some(s) == exact.map(|x| x + 1) {
            continue;
        }
        let line = &low[s..e];
        if others.iter().all(|f| f.find(line).is_some()) {
            out.push((s, e));
        }
    }
    out
}

pub fn match_lines<'a>(r: &'a Raw, words: &[String], cap: usize) -> Vec<&'a [u8]> {
    match_ranges(r, words, cap).into_iter().map(|(s, e)| &r.data[s..e]).collect()
}

fn fields(line: &str) -> Option<[&str; 8]> {
    let mut it = line.split('\t');
    let mut f = [""; 8];
    for x in f.iter_mut() {
        *x = it.next()?;
    }
    Some(f)
}

pub fn search(q: &str, limit: usize, path: Option<&str>) -> Vec<Obj> {
    let q = py::strip(q).to_lowercase();
    let words: Vec<String> = py::split_ws(&q).into_iter().map(|s| s.to_string()).collect();
    let path = match path.map(|s| s.to_string()).or_else(|| index_path(false)) {
        Some(p) => p,
        None => return Vec::new(),
    };
    if words.is_empty() {
        return Vec::new();
    }
    let r = raw(&path);
    let wf: Vec<memchr::memmem::Finder> = words.iter().map(|w| memchr::memmem::Finder::new(w.as_bytes())).collect();
    let mut found: Vec<(u8, usize, usize, String, usize, usize)> = Vec::new();
    for (s, e) in match_ranges(&r, &words, 4000) {
        let raw_line = &r.data[s..e];
        let ascii = raw_line.is_ascii();
        let owned;
        let lowered: [String; 4];
        let (name, pname, desc, main): (&str, &str, &str, &str) = if ascii {
            let l = match std::str::from_utf8(&r.low[s..e]).ok().and_then(fields) {
                Some(f) => f,
                None => continue,
            };
            (l[0], l[1], l[3], l[7])
        } else {
            owned = String::from_utf8_lossy(raw_line).into_owned();
            let f = match fields(&owned) {
                Some(f) => f,
                None => continue,
            };
            lowered = [f[0].to_lowercase(), f[1].to_lowercase(), f[3].to_lowercase(), f[7].to_lowercase()];
            (lowered[0].as_str(), lowered[1].as_str(), lowered[2].as_str(), lowered[3].as_str())
        };
        if !wf.iter().all(|f| [name, pname, desc, main].iter().any(|h| f.find(h.as_bytes()).is_some())) {
            continue;
        }
        let rank = if q == name || q == pname {
            0
        } else if pname.starts_with(&q) || name.starts_with(&q) {
            1
        } else if name.contains(q.as_str()) || pname.contains(q.as_str()) {
            2
        } else {
            3
        };
        let attr_raw = &raw_line[..memchr::memchr(b'\t', raw_line).unwrap_or(raw_line.len())];
        let attr = String::from_utf8_lossy(attr_raw);
        found.push((rank, attr.matches('.').count(), attr.chars().count(), name.to_string(), s, e));
    }
    found.sort_by(|a, b| (a.0, a.1, a.2, &a.3).cmp(&(b.0, b.1, b.2, &b.3)));
    found.into_iter().take(limit).filter_map(|x| parse(&r.data[x.4..x.5])).collect()
}

pub fn manifest_path(home_dir: Option<&str>, user: Option<&str>) -> Option<String> {
    let h = home();
    let home_dir = home_dir.map(|s| s.to_string()).unwrap_or_else(|| h.clone());
    let state = if home_dir == h {
        join(&py::env_nonempty_or("XDG_STATE_HOME", &join(&home_dir, ".local/state")), "nix/profile")
    } else {
        join(&home_dir, ".local/state/nix/profile")
    };
    let mut cands = vec![join(&home_dir, ".nix-profile"), state];
    if let Some(u) = user {
        cands.push(format!("/nix/var/nix/profiles/per-user/{}/profile", u));
    }
    for c in cands {
        let p = join(&c, "manifest.json");
        if is_file(&p) {
            return Some(p);
        }
    }
    None
}

pub fn attr_of(path: &Value) -> String {
    let p = if truthy(path) { py_str(path) } else { String::new() };
    for pre in ["legacyPackages.", "packages."] {
        if let Some(rest) = p.strip_prefix(pre) {
            return match rest.split_once('.') {
                Some((_, b)) => b.to_string(),
                None => rest.to_string(),
            };
        }
    }
    p
}

pub fn from_nixpkgs(el: &Obj) -> bool {
    let u = el.get("originalUrl").map(|v| if truthy(v) { py_str(v) } else { String::new() }).unwrap_or_default();
    u == "flake:nixpkgs" || u == "nixpkgs" || u.contains("NixOS/nixpkgs") || u.contains("nixos.org") || u.starts_with("flake:nixpkgs/")
}

fn nix32(c: u8) -> bool {
    c.is_ascii_digit() || (b'a'..=b'd').contains(&c) || (b'f'..=b'n').contains(&c) || (b'p'..=b's').contains(&c) || (b'v'..=b'z').contains(&c)
}

pub fn store_name(sp: &str) -> String {
    let b = py::basename(sp);
    let bb = b.as_bytes();
    if bb.len() > 32 && bb[..32].iter().all(|c| nix32(*c)) && bb[32] == b'-' {
        return b[33..].to_string();
    }
    b.to_string()
}

pub fn version_from(name: &str, pname: &str) -> String {
    if !pname.is_empty() {
        if let Some(rest) = name.strip_prefix(&format!("{}-", pname)) {
            return rest.to_string();
        }
    }
    let b = name.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'-' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
            let rest = &name[i + 1..];
            if rest.split('-').all(|s| !s.is_empty()) {
                return rest.to_string();
            }
        }
    }
    String::new()
}

pub fn elements(mpath: &str) -> Vec<Obj> {
    let m = match py::load_json(mpath) {
        Some(Value::Object(o)) => o,
        _ => return Vec::new(),
    };
    let empty = Obj::new();
    let items: Vec<(String, Value)> = match m.get("elements") {
        Some(Value::Object(o)) => o.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Some(Value::Array(a)) => a
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let ap = e.as_object().unwrap_or(&empty).get("attrPath").cloned().unwrap_or(Value::Null);
                let a = attr_of(&ap);
                let last = a.rsplit('.').next().unwrap_or("").to_string();
                (if last.is_empty() { i.to_string() } else { last }, e.clone())
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut res = Vec::new();
    for (name, e) in items {
        let e = match e.as_object() {
            Some(o) => o,
            None => continue,
        };
        if e.get("active") == Some(&Value::Bool(false)) {
            continue;
        }
        let first = match e.get("storePaths") {
            Some(Value::Array(a)) if !a.is_empty() => a[0].clone(),
            Some(Value::Object(o)) if !o.is_empty() => Value::String(o.keys().next().cloned().unwrap_or_default()),
            Some(Value::String(s)) if !s.is_empty() => Value::String(s.chars().next().map(|c| c.to_string()).unwrap_or_default()),
            _ => Value::String(String::new()),
        };
        let store_s = if truthy(&first) { py_str(&first) } else { String::new() };
        let mut o = Obj::new();
        o.insert("name".into(), json!(name));
        o.insert("attr".into(), json!(attr_of(e.get("attrPath").unwrap_or(&Value::Null))));
        o.insert("nixpkgs".into(), json!(from_nixpkgs(e)));
        o.insert("url".into(), json!(e.get("originalUrl").map(|v| if truthy(v) { py_str(v) } else { String::new() }).unwrap_or_default()));
        o.insert("store".into(), first);
        o.insert("storeName".into(), json!(store_name(&store_s)));
        res.push(o);
    }
    res
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
enum VPart {
    Num(usize, String),
    Alpha(String),
}

fn vparts(v: &str) -> Vec<VPart> {
    let b = v.as_bytes();
    let mut res = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let t = v[s..i].trim_start_matches('0');
            res.push(VPart::Num(t.len(), t.to_string()));
        } else if b[i].is_ascii_alphabetic() {
            let s = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            res.push(VPart::Alpha(v[s..i].to_string()));
        } else {
            i += 1;
        }
    }
    res
}

pub fn newer(a: &str, b: &str) -> bool {
    vparts(a) > vparts(b)
}

pub fn profile(mpath: Option<&str>, path: Option<&str>) -> Vec<Obj> {
    let mpath = mpath.map(|s| s.to_string()).or_else(|| manifest_path(None, None));
    let els = match &mpath {
        Some(m) => elements(m),
        None => Vec::new(),
    };
    let want: Vec<String> = els.iter().filter(|e| e.get("nixpkgs") == Some(&Value::Bool(true))).map(|e| get_str(e, "attr").to_string()).collect();
    let idx = lookup(&want, path);
    let mut res = Vec::new();
    for e in els {
        let r = if e.get("nixpkgs") == Some(&Value::Bool(true)) { idx.get(get_str(&e, "attr")) } else { None };
        let ver = version_from(get_str(&e, "storeName"), r.map(|r| get_str(r, "pname")).unwrap_or(""));
        let mut o = Obj::new();
        o.insert("name".into(), e.get("name").cloned().unwrap_or(Value::Null));
        o.insert("attr".into(), e.get("attr").cloned().unwrap_or(Value::Null));
        o.insert("url".into(), e.get("url").cloned().unwrap_or(Value::Null));
        o.insert("version".into(), json!(ver));
        o.insert("store".into(), e.get("store").cloned().unwrap_or(Value::Null));
        if let Some(r) = r {
            o.insert("pname".into(), json!(get_str(r, "pname")));
            o.insert("description".into(), json!(get_str(r, "description")));
            o.insert("latest".into(), json!(get_str(r, "version")));
            o.insert("homepage".into(), json!(get_str(r, "homepage")));
            o.insert("license".into(), json!(get_str(r, "license")));
            o.insert("unfree".into(), json!(get_str(r, "flags").contains('u')));
            o.insert("insecure".into(), json!(get_str(r, "flags").contains('i')));
            o.insert("main".into(), json!(get_str(r, "main")));
            let rv = get_str(r, "version");
            if !rv.is_empty() && !ver.is_empty() && rv != ver && newer(rv, &ver) {
                o.insert("update".into(), json!(rv));
            }
        }
        res.push(o);
    }
    res
}

pub fn home_users() -> Vec<(String, String)> {
    let path = py::env_nonempty_or("KWICK_NIX_PASSWD", "/etc/passwd");
    let mut seen = HashSet::new();
    let mut res = Vec::new();
    let text = py::read_text(&path).unwrap_or_default();
    for l in text.lines() {
        let p: Vec<&str> = l.split(':').collect();
        if p.len() < 7 {
            continue;
        }
        let uid: i64 = match p[2].parse() {
            Ok(u) => u,
            Err(_) => continue,
        };
        if uid != 0 && (uid < 1000 || uid >= 60000) {
            continue;
        }
        let dir = p[5].to_string();
        if seen.contains(&dir) || !py::is_dir(&dir) {
            continue;
        }
        seen.insert(dir.clone());
        res.push((p[0].to_string(), dir));
    }
    res
}

pub fn tsv_all(path: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    for (user, h) in home_users() {
        let mp = match manifest_path(Some(&h), Some(&user)) {
            Some(m) => m,
            None => continue,
        };
        for o in profile(Some(&mp), path) {
            if let Some(u) = o.get("update").filter(|v| truthy(v)) {
                let ver = get_str(&o, "version");
                let desc = match o.get("description") {
                    Some(v) if truthy(v) => py_str(v),
                    _ => get_str(&o, "attr").to_string(),
                };
                out.push(
                    [
                        "nix".to_string(),
                        get_str(&o, "attr").to_string(),
                        if ver.is_empty() { "-".to_string() } else { ver.to_string() },
                        py_str(u),
                        "0".to_string(),
                        clean_str(&format!("{} ({})", desc, user), 200),
                        if py::opt_truthy(o.get("insecure")) { "1".into() } else { "0".into() },
                    ]
                    .join("\t"),
                );
            }
        }
    }
    out
}

pub fn element_for(attr: &str, mpath: Option<&str>) -> String {
    let mpath = mpath.map(|s| s.to_string()).or_else(|| manifest_path(None, None));
    if let Some(m) = mpath {
        for e in elements(&m) {
            if get_str(&e, "attr") == attr || get_str(&e, "name") == attr {
                return get_str(&e, "name").to_string();
            }
        }
    }
    String::new()
}

pub fn strip_ansi(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == '\x1b' && i + 1 < b.len() && b[i + 1] == '[' {
            let mut j = i + 2;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == ';') {
                j += 1;
            }
            if j < b.len() && b[j] == 'm' {
                i = j + 1;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

pub fn progress<R: BufRead, W: Write>(input: R, mut output: W) {
    let mut acts: HashMap<String, Value> = HashMap::new();
    let mut last: i64 = -1;
    let mut totals: Vec<(String, (f64, f64))> = Vec::new();
    for raw in input.split(b'\n') {
        let raw = match raw {
            Ok(r) => r,
            Err(_) => break,
        };
        let whole = String::from_utf8_lossy(&raw).into_owned();
        for line in whole.split('\r') {
            progress_line(line, &mut acts, &mut last, &mut totals, &mut output);
        }
    }
}

fn progress_line<W: Write>(line: &str, acts: &mut HashMap<String, Value>, last: &mut i64, totals: &mut Vec<(String, (f64, f64))>, output: &mut W) {
    {
        let rest = match line.strip_prefix("@nix ") {
            Some(r) => r,
            None => {
                if !py::strip(line).is_empty() {
                    let _ = writeln!(output, "{}", line);
                    let _ = output.flush();
                }
                return;
            }
        };
        let ev = match serde_json::from_str::<Value>(rest) {
            Ok(Value::Object(o)) => o,
            _ => return,
        };
        let id = ev.get("id").map(py::dumps).unwrap_or_else(|| "null".into());
        let typ = ev.get("type").cloned().unwrap_or(Value::Null);
        let tnum = typ.as_i64();
        let a = ev.get("action").and_then(|v| v.as_str()).unwrap_or("");
        let mut msg = String::new();
        if a == "start" {
            acts.insert(id.clone(), typ.clone());
            let t = ev.get("text").and_then(|v| v.as_str()).unwrap_or("");
            if !t.is_empty() && matches!(tnum, Some(100) | Some(101) | Some(105) | Some(108)) {
                msg = t.to_string();
            }
        } else if a == "result" && tnum == Some(105) {
            if let Some(Value::Array(f)) = ev.get("fields") {
                let at = acts.get(&id).and_then(|v| v.as_i64());
                if f.len() >= 2 && matches!(at, Some(100) | Some(101) | Some(103) | Some(104) | Some(108)) {
                    let d = f[0].as_f64().unwrap_or(0.0);
                    let x = f[1].as_f64().unwrap_or(0.0);
                    match totals.iter_mut().find(|t| t.0 == id) {
                        Some(t) => t.1 = (d, x),
                        None => totals.push((id.clone(), (d, x))),
                    }
                }
            }
        } else if a == "msg" && ev.get("level").and_then(|v| v.as_f64()).unwrap_or(9.0) <= 0.0 {
            let m = ev.get("msg").and_then(|v| v.as_str()).unwrap_or("");
            if !m.is_empty() {
                let _ = writeln!(output, "{}", strip_ansi(m));
                let _ = output.flush();
            }
            return;
        }
        let done: f64 = totals.iter().map(|t| t.1 .0).sum();
        let exp: f64 = totals.iter().map(|t| t.1 .1).sum();
        let pct: i64 = if exp != 0.0 { (100.0 * done / exp) as i64 } else { -1 };
        if !msg.is_empty() || (pct >= 0 && pct != *last) {
            if pct >= 0 {
                *last = pct;
            }
            let m = strip_ansi(&msg);
            let _ = writeln!(output, "[{}%] {}", pct.max(0), if m.is_empty() { "Downloading\u{2026}" } else { &m });
            let _ = output.flush();
        }
    }
}
