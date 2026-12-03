use crate::appstream::{dep11_entries, dep11_sources, flatpak_entries, flatpak_sources};
use crate::state::{cfg, serving, warm};
use crate::util::*;
use kwick_nix_index as nix;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static NIXMOD: OnceLock<bool> = OnceLock::new();

pub fn nixmod() -> bool {
    *NIXMOD.get_or_init(|| is_file(&cfg().nix_index_bin))
}

pub fn which(name: &str) -> Option<String> {
    crate::util::which(name, &cfg().search_path)
}

pub fn nix_exe() -> Option<String> {
    which("kwick-nix")
}

pub fn nix_on() -> bool {
    nix_exe().is_some() && exists(&cfg().nix_bin) && nixmod()
}

pub fn nix_index() -> Option<String> {
    if nixmod() && nix_on() {
        nix::index_path(false)
    } else {
        None
    }
}

pub fn nix_manifest() -> Option<String> {
    if nixmod() && nix_on() {
        nix::manifest_path(None, None)
    } else {
        None
    }
}

pub fn nix_elements() -> Vec<Obj> {
    if !nixmod() || !nix_on() {
        return Vec::new();
    }
    match nix::manifest_path(None, None) {
        Some(mp) => nix::elements(&mp),
        None => Vec::new(),
    }
}

pub fn nix_profile() -> Vec<Obj> {
    if !nixmod() || !nix_on() {
        return Vec::new();
    }
    match nix::manifest_path(None, None) {
        Some(mp) => nix::profile(Some(&mp), None),
        None => Vec::new(),
    }
}

pub fn nix_status() -> Option<Obj> {
    let exe = nix_exe()?;
    let r = run(&[&exe, "status", "--json"], 20, None);
    match serde_json::from_str::<Value>(&r.out) {
        Ok(Value::Object(o)) => Some(o),
        _ => Some(Obj::new()),
    }
}

const TWIN_DROP: [&str; 7] = ["key", "src", "pkg", "ver", "date", "notes", "origin"];

pub fn nix_twins(entries: &[Obj]) -> Vec<Obj> {
    let path = match nix_index() {
        Some(p) => p,
        None => return Vec::new(),
    };
    nix_twins_at(entries, &path)
}

pub fn nix_twins_at(entries: &[Obj], path: &str) -> Vec<Obj> {
    let mut want: BTreeMap<String, Vec<&Obj>> = BTreeMap::new();
    for e in entries {
        if as_str(e.get("src")) == "apt" {
            if let Some(p) = e.get("pkg").filter(|v| truthy(v)) {
                want.entry(py_str(p)).or_default().push(e);
            }
        }
    }
    if want.is_empty() {
        return Vec::new();
    }
    let mut by_attr: HashMap<String, Vec<String>> = HashMap::new();
    let mut by_pname: HashMap<String, Vec<String>> = HashMap::new();
    let f = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    for l in std::io::BufReader::new(f).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&l);
        let p: Vec<String> = line.split('\t').map(|s| s.to_string()).collect();
        if p.len() < 8 {
            continue;
        }
        if want.contains_key(&p[0]) {
            by_attr.insert(p[0].clone(), p.clone());
        }
        if want.contains_key(&p[1]) {
            let better = match by_pname.get(&p[1]) {
                None => true,
                Some(cur) => (p[0].matches('.').count(), p[0].chars().count()) < (cur[0].matches('.').count(), cur[0].chars().count()),
            };
            if better {
                by_pname.insert(p[1].clone(), p);
            }
        }
    }
    let mut res = Vec::new();
    let mut seen = HashSet::new();
    for (pkg, es) in &want {
        let r = match by_attr.get(pkg).or_else(|| by_pname.get(pkg)) {
            Some(r) => r,
            None => continue,
        };
        if seen.contains(&r[0]) {
            continue;
        }
        seen.insert(r[0].clone());
        let e = es[0];
        let mut n = Obj::new();
        for (k, v) in e {
            if !TWIN_DROP.contains(&k.as_str()) {
                n.insert(k.clone(), v.clone());
            }
        }
        n.insert("key".into(), json!(format!("nix:{}", r[0])));
        n.insert("src".into(), json!("nix"));
        n.insert("pkg".into(), json!(r[0]));
        n.insert("ver".into(), json!(r[2]));
        n.insert("home".into(), if r[4].is_empty() { get_or(e, "home", json!("")) } else { json!(r[4]) });
        n.insert("license".into(), if r[5].is_empty() { get_or(e, "license", json!("")) } else { json!(r[5]) });
        if r[6].contains('u') {
            n.insert("unfree".into(), json!(true));
        }
        if r[6].contains('i') {
            n.insert("insecure".into(), json!(true));
        }
        res.push(n);
    }
    res
}

pub fn nix_plain(r: &Obj, installed: &HashSet<String>) -> Obj {
    let attr = get_str(r, "attr");
    let mut o = Obj::new();
    o.insert("key".into(), json!(format!("nix:{}", attr)));
    o.insert("src".into(), json!("nix"));
    o.insert("id".into(), json!(attr));
    o.insert("pkg".into(), json!(attr));
    o.insert("name".into(), json!(attr));
    o.insert("summary".into(), json!(get_str(r, "description")));
    o.insert("icon".into(), json!("theme:package-x-generic"));
    o.insert("ver".into(), json!(get_str(r, "version")));
    o.insert("installed".into(), json!(installed.contains(attr)));
    o.insert("plain".into(), json!(true));
    if get_str(r, "flags").contains('u') {
        o.insert("unfree".into(), json!(true));
    }
    o
}

pub fn vendor_tsv(dir: &str, name: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let raw = match fs::read(join(dir, name)) {
        Ok(b) => b,
        Err(_) => return rows,
    };
    let text = match String::from_utf8(raw) {
        Ok(t) => t,
        Err(_) => return rows,
    };
    for l in text.split_inclusive('\n') {
        let l = l.trim_end_matches(['\r', '\n']);
        if !strip(l).is_empty() && !l.starts_with('#') {
            rows.push(l.split('\t').map(|s| s.to_string()).collect());
        }
    }
    rows
}

pub fn vendor_list(v: &str) -> Vec<String> {
    if v.is_empty() || v == "-" {
        Vec::new()
    } else {
        v.split(',').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect()
    }
}

#[derive(Clone, Debug)]
pub struct Repo {
    pub repo: String,
    pub vendor: String,
    pub uri: String,
    pub suite: String,
    pub components: Vec<String>,
    pub fingerprints: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct VApp {
    pub app: String,
    pub repo: String,
    pub packages: Vec<String>,
    pub arches: Vec<String>,
    pub flathub: String,
    pub desktop: Vec<String>,
    pub prefer: bool,
    pub name: String,
    pub summary: String,
    pub cats: Vec<String>,
    pub services: Vec<String>,
    pub home: String,
    pub note: String,
    pub vendor: String,
}

pub fn vendor_catalog() -> (Vec<Repo>, Vec<VApp>) {
    vendor_catalog_in(&cfg().vendor_dir)
}

pub fn vendor_catalog_in(dir: &str) -> (Vec<Repo>, Vec<VApp>) {
    let mut repos: Vec<Repo> = Vec::new();
    for r in vendor_tsv(dir, "repos.tsv") {
        if r.len() >= 10 {
            let rep = Repo { repo: r[0].clone(), vendor: r[1].clone(), uri: r[2].clone(), suite: r[3].clone(), components: vendor_list(&r[4]), fingerprints: vendor_list(&r[8]) };
            match repos.iter_mut().find(|x| x.repo == rep.repo) {
                Some(x) => *x = rep,
                None => repos.push(rep),
            }
        }
    }
    let mut apps = Vec::new();
    for a in vendor_tsv(dir, "apps.tsv") {
        if a.len() < 13 {
            continue;
        }
        let repo = match repos.iter().find(|r| r.repo == a[1]) {
            Some(r) => r,
            None => continue,
        };
        let packages = vendor_list(&a[2]);
        if packages.is_empty() {
            continue;
        }
        let dash = |s: &str| if s == "-" { String::new() } else { s.to_string() };
        apps.push(VApp {
            app: a[0].clone(),
            repo: a[1].clone(),
            packages,
            arches: vendor_list(&a[3]),
            flathub: dash(&a[4]),
            desktop: vendor_list(&a[5]),
            prefer: a[6] == "yes",
            name: a[7].clone(),
            summary: a[8].clone(),
            cats: vendor_list(&a[9]),
            services: vendor_list(&a[10]),
            home: dash(&a[11]),
            note: dash(&a[12]),
            vendor: repo.vendor.clone(),
        });
    }
    (repos, apps)
}

pub fn vendor_source_file(repo: &str) -> String {
    join(&cfg().vendor_sources, &format!("kwick-vendor-{}.sources", repo))
}

pub fn vendor_repo_on(repo: &str) -> bool {
    is_file(&vendor_source_file(repo))
}

const VENDOR_KEEP: [&str; 9] = ["icon", "shots", "desc", "cats", "kw", "cid", "notes", "brand", "license"];

pub fn vendor_entries(entries: &[Obj]) -> Vec<Obj> {
    let (_, apps) = vendor_catalog();
    vendor_entries_for(entries, &apps, &deb_arch())
}

pub fn vendor_entries_for(entries: &[Obj], apps: &[VApp], arch: &str) -> Vec<Obj> {
    if apps.is_empty() {
        return Vec::new();
    }
    let arch = arch.to_string();
    let mut fp: HashMap<String, &Obj> = HashMap::new();
    for e in entries {
        if as_str(e.get("src")) == "flathub" {
            fp.entry(norm_id_v(e.get("id"))).or_insert(e);
        }
    }
    let mut res = Vec::new();
    for a in apps {
        if !a.arches.contains(&arch) {
            continue;
        }
        let twin = if !a.flathub.is_empty() { fp.get(&norm_id(&a.flathub)).copied() } else { None };
        let mut n = Obj::new();
        if let Some(t) = twin {
            for (k, v) in t {
                if VENDOR_KEEP.contains(&k.as_str()) {
                    n.insert(k.clone(), v.clone());
                }
            }
        }
        let icon = match n.get("icon") {
            Some(v) if truthy(v) => v.clone(),
            _ => json!(format!("theme:{}", if !a.desktop.is_empty() { norm_id(&a.desktop[0]) } else { a.app.clone() })),
        };
        let mut kwp: Vec<String> = vec![or_str(n.get("kw")), a.vendor.clone(), a.app.clone()];
        kwp.extend(a.packages.iter().cloned());
        let kw = kwp.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
        let cats = match n.get("cats") {
            Some(v) if truthy(v) => v.clone(),
            _ => json!(a.cats),
        };
        n.insert("key".into(), json!(format!("vendor:{}", a.app)));
        n.insert("src".into(), json!("vendor"));
        n.insert("id".into(), json!(if a.flathub.is_empty() { a.app.clone() } else { a.flathub.clone() }));
        n.insert("pkg".into(), json!(a.packages[0]));
        n.insert("name".into(), json!(a.name));
        n.insert("summary".into(), json!(a.summary));
        n.insert("icon".into(), icon);
        n.insert("cats".into(), cats);
        n.insert("dev".into(), json!(a.vendor));
        n.insert("vendor".into(), json!(a.vendor));
        n.insert("repo".into(), json!(a.repo));
        n.insert("home".into(), json!(a.home));
        n.insert("desktop".into(), json!(a.desktop));
        n.insert("kw".into(), json!(kw));
        if a.prefer {
            n.insert("prefer".into(), json!(true));
        }
        if a.desktop.is_empty() {
            n.insert("system_only".into(), json!(true));
        }
        res.push(n);
    }
    res
}

pub fn vendor_source() -> Value {
    let (repos, apps) = vendor_catalog();
    let arch = deb_arch();
    let mine: Vec<&VApp> = apps.iter().filter(|a| a.arches.contains(&arch)).collect();
    let mut vendors: Vec<String> = mine.iter().map(|a| a.vendor.clone()).collect::<HashSet<_>>().into_iter().collect();
    vendors.sort();
    let mut on: Vec<String> = repos.iter().filter(|r| vendor_repo_on(&r.repo)).map(|r| r.repo.clone()).collect();
    on.sort();
    json!({"installed": !mine.is_empty() && which("kwick-vendor").is_some(), "apps": mine.len(), "vendors": vendors, "on": on})
}

pub fn input_state() -> Obj {
    let mut st = Obj::new();
    if let Some(ni) = nix_index() {
        if let Some(m) = mtime_py(&ni) {
            st.insert(ni, json!(m));
        }
    }
    for (p, _, _) in flatpak_sources() {
        if let Some(m) = mtime_py(&p) {
            st.insert(p, json!(m));
        }
    }
    let (files, _, _) = dep11_sources();
    for p in files {
        if let Some(m) = mtime_py(&p) {
            st.insert(p, json!(m));
        }
    }
    for name in ["repos.tsv", "apps.tsv"] {
        let vp = join(&cfg().vendor_dir, name);
        if is_file(&vp) {
            if let Some(m) = mtime_py(&vp) {
                st.insert(vp, json!(m));
            }
        }
    }
    st.insert("format".into(), json!(6));
    st
}

pub fn build_index() -> Vec<Obj> {
    let mut entries = Vec::new();
    for (p, remote, icons) in flatpak_sources() {
        entries.extend(flatpak_entries(&p, &remote, &icons));
    }
    let (files, icons, _) = dep11_sources();
    let mut seen = HashSet::new();
    for p in files {
        for e in dep11_entries(&p, &icons) {
            let k = get_str(&e, "key").to_string();
            if seen.contains(&k) {
                continue;
            }
            seen.insert(k);
            entries.push(e);
        }
    }
    let tw = nix_twins(&entries);
    entries.extend(tw);
    let vd = vendor_entries(&entries);
    entries.extend(vd);
    entries
}

pub const SLIM: [&str; 22] = ["key", "src", "remote", "id", "cid", "pkg", "name", "summary", "icon", "cats", "dev", "kw", "verified", "date", "desktop", "ver", "brand", "unfree", "vendor", "repo", "prefer", "system_only"];

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static TID: u64 = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
}

pub fn write_json(path: &str, obj: &Value) -> std::io::Result<()> {
    let tid = TID.with(|t| *t);
    let tmp = format!("{}.{}.{}.new", path, std::process::id(), tid);
    write_atomic(path, &tmp, dumps(obj).as_bytes())
}

fn empty_like(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

pub fn index_fresh(want: &Obj) -> bool {
    let idx = &cfg().index;
    match load_json(&format!("{}.meta", idx)) {
        Some(Value::Object(meta)) if !meta.is_empty() => meta.get("inputs") == Some(&Value::Object(want.clone())) && is_file(idx) && is_file(&format!("{}.full", idx)),
        _ => false,
    }
}

pub fn load_index() -> Vec<Obj> {
    let raw = match fs::read(&cfg().index) {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };
    match serde_json::from_slice::<Vec<Value>>(&raw) {
        Ok(a) => a.into_iter().filter_map(|v| match v {
            Value::Object(o) => Some(o),
            _ => None,
        }).collect(),
        Err(_) => Vec::new(),
    }
}

pub fn index(rebuild: bool, check_only: bool, stale_ok: bool) -> Result<Option<Vec<Obj>>, String> {
    let c = cfg();
    makedirs(&c.cache).map_err(|e| format!("OSError: {}", os_error_text(&e, &c.cache)))?;
    let want = input_state();
    let full = format!("{}.full", c.index);
    if !rebuild && index_fresh(&want) {
        return Ok(if check_only { None } else { Some(load_index()) });
    }
    if !rebuild && stale_ok && !check_only && is_file(&c.index) && is_file(&full) {
        return Ok(Some(load_index()));
    }
    if serving() {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "/usr/lib/kwick/store/backend".into());
        let mut cmd: Vec<&str> = vec![&exe, "index"];
        if rebuild {
            cmd.push("--rebuild");
        }
        run(&cmd, 900, None);
        return Ok(if check_only { None } else { Some(load_index()) });
    }
    let lockp = join(&c.cache, ".lock");
    let lock = fs::File::create(&lockp).map_err(|e| format!("OSError: {}", os_error_text(&e, &lockp)))?;
    let _ = lock.lock();
    let r = (|| {
        if !rebuild && index_fresh(&want) {
            return Ok(if check_only { None } else { Some(load_index()) });
        }
        let apps = build_index();
        let mut slim = Vec::with_capacity(apps.len());
        let mut fullm: BTreeMap<String, Obj> = BTreeMap::new();
        for e in &apps {
            let mut s = Obj::new();
            for k in SLIM {
                if let Some(v) = e.get(k) {
                    if !empty_like(v) {
                        s.insert(k.to_string(), v.clone());
                    }
                }
            }
            let shots = match e.get("shots") {
                Some(Value::Array(a)) => a.iter().take(1).cloned().collect(),
                _ => Vec::new(),
            };
            s.insert("shots".into(), Value::Array(shots));
            slim.push(s);
            let mut f = Obj::new();
            for (k, v) in e {
                if !SLIM.contains(&k.as_str()) {
                    f.insert(k.clone(), v.clone());
                }
            }
            fullm.insert(py_str(e.get("key").unwrap_or(&Value::Null)), f);
        }
        let err = |e: std::io::Error| format!("OSError: {}", e);
        write_json(&c.index, &Value::Array(slim.iter().cloned().map(Value::Object).collect())).map_err(err)?;
        write_full(&full, &fullm).map_err(err)?;
        write_json(&format!("{}.meta", c.index), &json!({"inputs": Value::Object(want.clone()), "built": now() as i64, "count": slim.len()})).map_err(err)?;
        for old in glob_in(&c.cache, "index-", "") {
            if !old.starts_with(&c.index) {
                let _ = fs::remove_file(&old);
            }
        }
        Ok(Some(slim))
    })();
    let _ = lock.unlock();
    r
}

pub fn write_full(path: &str, full: &BTreeMap<String, Obj>) -> std::io::Result<()> {
    let mut buf = String::new();
    for (k, v) in full {
        buf.push_str(&k.replace('\t', " ").replace('\n', " "));
        buf.push('\t');
        buf.push_str(&dumps(&Value::Object(v.clone())));
        buf.push('\n');
    }
    write_atomic(path, &format!("{}.new", path), buf.as_bytes())
}

pub fn full_offsets(path: &str) -> HashMap<String, (u64, usize)> {
    let mut res = HashMap::new();
    let data = match fs::read(path) {
        Ok(d) => d,
        Err(_) => return res,
    };
    let mut pos = 0usize;
    while pos < data.len() {
        let end = memchr::memchr(b'\n', &data[pos..]).map(|x| pos + x + 1).unwrap_or(data.len());
        let line = &data[pos..end];
        if let Some(t) = memchr::memchr(b'\t', line) {
            if t > 0 {
                res.insert(String::from_utf8_lossy(&line[..t]).into_owned(), ((pos + t + 1) as u64, line.len() - t - 1));
            }
        }
        pos = end;
    }
    res
}

static FULL_CACHE: Mutex<Option<std::sync::Arc<Vec<u8>>>> = Mutex::new(None);

pub fn full_record(key: &str) -> Obj {
    let path = format!("{}.full", cfg().index);
    if serving() {
        let p2 = path.clone();
        let offs = warm("fulloffs", || stamp_key(&stamp(&[Some(&p2)])), None, || full_offsets(&p2));
        let (off, len) = match offs.get(key) {
            Some(o) => *o,
            None => return Obj::new(),
        };
        let mut f = match fs::File::open(&path) {
            Ok(f) => f,
            Err(_) => return Obj::new(),
        };
        if f.seek(SeekFrom::Start(off)).is_err() {
            return Obj::new();
        }
        let mut buf = vec![0u8; len];
        let mut got = 0;
        while got < len {
            match f.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(_) => return Obj::new(),
            }
        }
        buf.truncate(got);
        return match serde_json::from_str::<Value>(&String::from_utf8_lossy(&buf)) {
            Ok(Value::Object(o)) => o,
            _ => Obj::new(),
        };
    }
    let data = {
        let mut g = FULL_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            let mut d = vec![b'\n'];
            if let Ok(b) = fs::read(&path) {
                d.extend_from_slice(&b);
            } else {
                d.clear();
            }
            *g = Some(std::sync::Arc::new(d));
        }
        g.clone().unwrap_or_default()
    };
    let mut needle = vec![b'\n'];
    needle.extend_from_slice(key.as_bytes());
    needle.push(b'\t');
    let i = match memchr::memmem::find(&data, &needle) {
        Some(i) => i,
        None => return Obj::new(),
    };
    let st = i + 2 + key.len();
    let e = memchr::memchr(b'\n', &data[i + 1..]).map(|x| i + 1 + x).unwrap_or(data.len());
    if st > e {
        return Obj::new();
    }
    match serde_json::from_str::<Value>(&String::from_utf8_lossy(&data[st..e])) {
        Ok(Value::Object(o)) => o,
        _ => Obj::new(),
    }
}

pub fn full_entry(e: Option<&Obj>) -> Option<Obj> {
    let e = e?;
    let mut o = e.clone();
    for (k, v) in full_record(&py_str(e.get("key").unwrap_or(&Value::Null))) {
        o.insert(k, v);
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twins_match_attr_and_pname() {
        let dir = std::env::temp_dir().join(format!("kwick-twins-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("idx.tsv");
        fs::write(&p, "gimp\tgimp\t3.0.6\tGNU Image\thttps://gimp\tGPL\t\tgimp\nkdePackages.kate\tkate\t26.04.3\tEditor\t\t\t\tkate\nplasma5Packages.kate\tkate\t1\tOld\t\t\tu\tkate\n").unwrap();
        let apt = vec![
            json!({"key": "apt:org.gimp.GIMP", "src": "apt", "id": "org.gimp.GIMP", "pkg": "gimp", "name": "GIMP", "icon": "theme:gimp", "ver": "2", "home": "h"}),
            json!({"key": "apt:org.kde.kate", "src": "apt", "id": "org.kde.kate", "pkg": "kate", "name": "Kate"}),
            json!({"key": "apt:none", "src": "apt", "id": "none", "pkg": "nothing"}),
        ];
        let apt: Vec<Obj> = apt.into_iter().map(|v| v.as_object().unwrap().clone()).collect();
        let tw = nix_twins_at(&apt, p.to_str().unwrap());
        let keys: Vec<&str> = tw.iter().map(|t| get_str(t, "key")).collect();
        assert_eq!(keys, vec!["nix:gimp", "nix:kdePackages.kate"]);
        assert_eq!(tw[0]["id"], json!("org.gimp.GIMP"));
        assert_eq!(tw[0]["ver"], json!("3.0.6"));
        assert_eq!(tw[0]["icon"], json!("theme:gimp"));
        assert_eq!(tw[0]["home"], json!("https://gimp"));
        assert_eq!(tw[1]["pkg"], json!("kdePackages.kate"));
        assert!(tw[1].get("unfree").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vendor_entries_follow_the_architecture() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../config/vendor");
        let (repos, apps) = vendor_catalog_in(dir);
        assert!(repos.iter().any(|r| r.repo == "chrome"));
        let fp = vec![json!({"key": "flathub:com.google.Chrome", "src": "flathub", "id": "com.google.Chrome", "icon": "https://x/chrome.png", "shots": [{"thumb": "t", "full": "f"}], "name": "Chrome"}).as_object().unwrap().clone()];
        let rv: Vec<String> = vendor_entries_for(&[], &apps, "riscv64").iter().map(|e| get_str(e, "key").to_string()).collect();
        assert_eq!(rv, vec!["vendor:tailscale"]);
        let amd = vendor_entries_for(&fp, &apps, "amd64");
        let chrome = amd.iter().find(|e| get_str(e, "key") == "vendor:chrome").unwrap();
        assert_eq!(chrome["icon"], json!("https://x/chrome.png"));
        assert_eq!(chrome["shots"][0]["full"], json!("f"));
        assert_eq!(chrome["prefer"], json!(true));
        assert!(chrome.get("system_only").is_none());
        let docker = amd.iter().find(|e| get_str(e, "key") == "vendor:docker").unwrap();
        assert_eq!((docker["icon"].clone(), docker["system_only"].clone()), (json!("theme:docker"), json!(true)));
        for k in ["vendor", "repo", "prefer"] {
            assert!(SLIM.contains(&k));
        }
    }

    #[test]
    fn mtimes_survive_the_meta_file() {
        let mut want = Obj::new();
        for i in 0..5000u64 {
            let f = 1796260473.0 + ((i * 7_919_993) % 1_000_000_000) as f64 * 1e-9;
            want.insert(format!("/p/{}", i), json!(f));
        }
        let text = dumps(&json!({"inputs": Value::Object(want.clone())}));
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back["inputs"], Value::Object(want));
    }

    #[test]
    fn full_offsets_point_at_records() {
        let dir = std::env::temp_dir().join(format!("kwick-full-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("x.full");
        let mut m = BTreeMap::new();
        m.insert("flathub:a.b.C".to_string(), json!({"desc": "<p>one\ttab</p>"}).as_object().unwrap().clone());
        m.insert("apt:x\ny".to_string(), json!({"desc": "two"}).as_object().unwrap().clone());
        m.insert("nix:hello".to_string(), json!({"license": "GPL"}).as_object().unwrap().clone());
        write_full(p.to_str().unwrap(), &m).unwrap();
        let offs = full_offsets(p.to_str().unwrap());
        let data = fs::read(&p).unwrap();
        let (o, l) = offs["nix:hello"];
        let v: Value = serde_json::from_slice(&data[o as usize..o as usize + l]).unwrap();
        assert_eq!(v, json!({"license": "GPL"}));
        assert!(offs.contains_key("apt:x y"));
        let _ = fs::remove_dir_all(&dir);
    }
}
