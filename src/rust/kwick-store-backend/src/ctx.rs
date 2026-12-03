use crate::ext;
use crate::index::{self, which};
use crate::state::{cfg, warm};
use crate::util::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Dpkg {
    pub ver: String,
    pub size: i64,
    pub depends: String,
}

pub fn dpkg_status() -> HashMap<String, Dpkg> {
    let mut pk = HashMap::new();
    let text = match read_text(&join(&cfg().dpkg, "status")) {
        Ok(t) => t,
        Err(_) => return pk,
    };
    for stanza in text.split("\n\n") {
        let mut f: HashMap<&str, &str> = HashMap::new();
        for l in stanza.split('\n') {
            if l.starts_with(' ') || l.starts_with('\t') {
                continue;
            }
            if let Some((k, v)) = l.split_once(':') {
                f.insert(k, v);
            }
        }
        let name = match f.get("Package") {
            Some(n) => strip(n).to_string(),
            None => continue,
        };
        if name.is_empty() || !strip(f.get("Status").copied().unwrap_or("")).ends_with(" installed") {
            continue;
        }
        let g = |k: &str| strip(f.get(k).copied().unwrap_or("")).to_string();
        let isz = g("Installed-Size");
        let size = if isz.is_empty() { 0 } else { isz.parse::<i64>().unwrap_or(0) * 1024 };
        pk.insert(name, Dpkg { ver: g("Version"), size, depends: format!("{}, {}", g("Depends"), g("Pre-Depends")) });
    }
    pk
}

pub fn auto_installed() -> HashSet<String> {
    let mut res = HashSet::new();
    let text = match read_text("/var/lib/apt/extended_states") {
        Ok(t) => t,
        Err(_) => return res,
    };
    for st in text.split("\n\n") {
        let mut pkg: Option<String> = None;
        let mut auto = false;
        for l in st.split('\n') {
            if pkg.is_none() {
                if let Some(r) = l.strip_prefix("Package:") {
                    if let Some(n) = split_ws(r).first() {
                        pkg = Some(n.to_string());
                    }
                }
            }
            if let Some(r) = l.strip_prefix("Auto-Installed:") {
                if r.trim_start_matches(is_space).starts_with('1') {
                    auto = true;
                }
            }
        }
        if let (Some(p), true) = (pkg, auto) {
            res.insert(p);
        }
    }
    res
}

pub const SYSTEM_META: [&str; 7] = ["kwick-desktop", "kwick-essentials", "kwick-base", "kwick-gpu", "kwick-gaming", "kwick-update", "kwick-hyprland"];

pub fn system_set(status: &HashMap<String, Dpkg>) -> HashSet<String> {
    let mut res = auto_installed();
    for meta in SYSTEM_META {
        if let Some(m) = status.get(meta) {
            res.insert(meta.to_string());
            for alt in m.depends.split(',') {
                for p in alt.split('|') {
                    let p = strip(p).split(' ').next().unwrap_or("").split(':').next().unwrap_or("");
                    if !p.is_empty() {
                        res.insert(p.to_string());
                    }
                }
            }
        }
    }
    res
}

pub fn desktop_files_by_pkg() -> HashMap<String, Vec<String>> {
    let mut res: HashMap<String, Vec<String>> = HashMap::new();
    for lst in glob_in(&join(&cfg().dpkg, "info"), "", ".list") {
        let b = basename(&lst);
        let name = b[..b.len() - 5].split(':').next().unwrap_or("").to_string();
        let text = match read_text(&lst) {
            Ok(t) => t,
            Err(_) => continue,
        };
        for l in splitlines(&text) {
            let r = l.trim_end_matches(is_space);
            if l.starts_with("/usr/share/applications/") && r.ends_with(".desktop") {
                res.entry(name.clone()).or_default().push(r.to_string());
            }
        }
    }
    res
}

pub fn desktop_files_now() -> Arc<HashMap<String, Vec<String>>> {
    let a = join(&cfg().dpkg, "info");
    let b = join(&cfg().dpkg, "status");
    warm("dfiles", || stamp_key(&stamp(&[Some(&a), Some(&b)])), None, desktop_files_by_pkg)
}

pub fn read_desktop(path: &str) -> Option<HashMap<String, String>> {
    let text = read_text(path).ok()?;
    let mut f = HashMap::new();
    let mut sec: Option<String> = None;
    for l in splitlines_keepends(&text) {
        let l = l.trim_end_matches('\n');
        if l.starts_with('[') {
            sec = Some(l.to_string());
            continue;
        }
        if sec.as_deref() != Some("[Desktop Entry]") || !l.contains('=') {
            continue;
        }
        let (k, v) = l.split_once('=').unwrap_or((l, ""));
        f.entry(k.to_string()).or_insert_with(|| v.to_string());
    }
    Some(f)
}

#[derive(Clone, Debug)]
pub struct FpInst {
    pub ver: String,
    pub inst: String,
    pub size: String,
}

pub fn fp_env() -> Vec<(String, String)> {
    let mut e: Vec<(String, String)> = std::env::vars_os().map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned())).filter(|(k, _)| k != "LANGUAGE" && k != "LC_ALL").collect();
    e.push(("LC_ALL".into(), "C.UTF-8".into()));
    e
}

pub fn nbsp(v: &str) -> String {
    strip(&v.replace(['\u{a0}', '\u{202f}'], " ")).to_string()
}

pub fn flatpak_installed() -> HashMap<String, FpInst> {
    let mut res = HashMap::new();
    if which("flatpak").is_none() {
        return res;
    }
    let env = fp_env();
    for inst in ["--system", "--user"] {
        let r = run(&["flatpak", "list", "--app", inst, "--columns=application,version,branch,origin,size"], 30, Some(&env));
        if r.rc != 0 {
            continue;
        }
        for l in splitlines(&r.out) {
            let p: Vec<&str> = l.split('\t').collect();
            if p.len() >= 4 && !p[0].is_empty() {
                res.insert(
                    p[0].to_string(),
                    FpInst { ver: if p[1].is_empty() { p[2].to_string() } else { p[1].to_string() }, inst: inst[2..].to_string(), size: if p.len() > 4 { nbsp(p[4]) } else { String::new() } },
                );
            }
        }
    }
    res
}

pub struct Catalog {
    pub apps: Vec<Obj>,
    pub by_key: FMap<String, usize>,
    pub by_id: FMap<String, Vec<usize>>,
    pub by_pkg: FMap<String, usize>,
    pub by_nix: FMap<String, usize>,
    pub by_vpkg: FMap<String, usize>,
    pub blobs: std::sync::OnceLock<SearchCache>,
    pub have: std::sync::OnceLock<HashSet<String>>,
    pub meta_cell: std::sync::OnceLock<Vec<Meta>>,
}

pub struct Meta {
    pub key: String,
    pub src: String,
    pub pkg: Option<String>,
    pub id: String,
    pub nid: String,
    pub gkeys: Vec<String>,
    pub cats: Vec<String>,
    pub name_low: String,
    pub date: i64,
    pub verified: bool,
    pub shots: bool,
    pub installed: bool,
    pub prefer: bool,
    pub remote_flathub: bool,
}

impl Meta {
    fn new(a: &Obj) -> Meta {
        let mut gkeys = vec![norm_id_v(a.get("id")), norm_id_v(a.get("cid"))];
        if let Some(Value::Array(d)) = a.get("desktop") {
            gkeys.extend(d.iter().map(|x| norm_id_v(Some(x))));
        }
        Meta {
            key: py_str(a.get("key").unwrap_or(&Value::Null)),
            src: as_str(a.get("src")).to_string(),
            pkg: a.get("pkg").map(py_str),
            id: py_str(a.get("id").unwrap_or(&Value::Null)),
            nid: norm_id_v(a.get("id")),
            gkeys,
            cats: match a.get("cats") {
                Some(Value::Array(c)) => c.iter().map(py_str).collect(),
                _ => Vec::new(),
            },
            name_low: as_str(a.get("name")).to_lowercase(),
            date: int_or0(a.get("date")),
            verified: opt_truthy(a.get("verified")),
            shots: opt_truthy(a.get("shots")),
            installed: opt_truthy(a.get("installed")),
            prefer: opt_truthy(a.get("prefer")),
            remote_flathub: a.get("remote").map(|r| r.as_str() == Some("flathub")).unwrap_or(true),
        }
    }
}

pub struct SearchCache {
    pub blob: Vec<String>,
    pub tok: Vec<String>,
    pub name: Vec<String>,
    pub kw: Vec<String>,
    pub summary: Vec<String>,
    pub id: Vec<String>,
}

impl SearchCache {
    fn new(apps: &[Obj]) -> SearchCache {
        let low = |k: &str| apps.iter().map(|a| as_str(a.get(k)).to_lowercase()).collect::<Vec<_>>();
        SearchCache { blob: apps.iter().map(blob_line).collect(), tok: apps.iter().map(token_line).collect(), name: low("name"), kw: low("kw"), summary: low("summary"), id: low("id") }
    }
}

impl Catalog {
    pub fn meta(&self) -> &[Meta] {
        self.meta_cell.get_or_init(|| self.apps.iter().map(Meta::new).collect())
    }
    pub fn search(&self) -> &SearchCache {
        self.blobs.get_or_init(|| SearchCache::new(&self.apps))
    }
    pub fn get(&self, i: usize) -> &Obj {
        &self.apps[i]
    }
    pub fn key(&self, k: &str) -> Option<&Obj> {
        self.by_key.get(k).map(|i| &self.apps[*i])
    }
    pub fn pkg(&self, k: &str) -> Option<&Obj> {
        self.by_pkg.get(k).map(|i| &self.apps[*i])
    }
    pub fn nix(&self, k: &str) -> Option<&Obj> {
        self.by_nix.get(k).map(|i| &self.apps[*i])
    }
    pub fn vpkg(&self, k: &str) -> Option<&Obj> {
        self.by_vpkg.get(k).map(|i| &self.apps[*i])
    }
}

pub fn catalog_maps(apps: Vec<Obj>) -> Catalog {
    let mut by_key: FMap<String, usize> = FMap::default();
    let mut by_id: FMap<String, Vec<usize>> = FMap::default();
    let mut by_pkg: FMap<String, usize> = FMap::default();
    let mut by_nix: FMap<String, usize> = FMap::default();
    let mut by_vpkg: FMap<String, usize> = FMap::default();
    by_key.reserve(apps.len());
    by_id.reserve(apps.len() * 2);
    for (i, a) in apps.iter().enumerate() {
        by_key.insert(py_str(a.get("key").unwrap_or(&Value::Null)), i);
        by_id.entry(norm_id_v(a.get("id"))).or_default().push(i);
        if let Some(c) = a.get("cid").filter(|v| truthy(v)) {
            by_id.entry(norm_id_v(Some(c))).or_default().push(i);
        }
        if let Some(Value::Array(d)) = a.get("desktop") {
            for dsk in d {
                by_id.entry(norm_id_v(Some(dsk))).or_default().push(i);
            }
        }
        let m = match as_str(a.get("src")) {
            "apt" => Some(&mut by_pkg),
            "nix" => Some(&mut by_nix),
            "vendor" => Some(&mut by_vpkg),
            _ => None,
        };
        if let Some(m) = m {
            m.entry(py_str(a.get("pkg").unwrap_or(&Value::Null))).or_insert(i);
        }
    }
    Catalog { apps, by_key, by_id, by_pkg, by_nix, by_vpkg, blobs: std::sync::OnceLock::new(), have: std::sync::OnceLock::new(), meta_cell: std::sync::OnceLock::new() }
}

pub fn catalog() -> Result<Arc<Catalog>, String> {
    let idx = cfg().index.clone();
    let full = format!("{}.full", idx);
    let mut err = None;
    let c = warm(
        "catalog",
        || format!("{}{}", dumps(&Value::Object(index::input_state())), stamp_key(&stamp(&[Some(&idx), Some(&full)]))),
        None,
        || match index::index(false, false, true) {
            Ok(v) => catalog_maps(v.unwrap_or_default()),
            Err(e) => {
                err = Some(e);
                catalog_maps(Vec::new())
            }
        },
    );
    if let Some(e) = err {
        crate::state::forget(&["catalog".to_string()]);
        return Err(e);
    }
    Ok(c)
}

pub fn status_now() -> Arc<HashMap<String, Dpkg>> {
    let p = join(&cfg().dpkg, "status");
    warm("dpkg", || stamp_key(&stamp(&[Some(&p)])), None, dpkg_status)
}

pub fn fp_stamp() -> Vec<Stamp1> {
    let h = &cfg().home;
    let a = join(h, ".local/share/flatpak/.changed");
    let b = join(h, ".local/share/flatpak/app");
    stamp(&[Some("/var/lib/flatpak/.changed"), Some("/var/lib/flatpak/app"), Some(&a), Some(&b)])
}

pub fn flatpaks_now() -> Arc<HashMap<String, FpInst>> {
    warm("flatpaks", || stamp_key(&fp_stamp()), Some(120.0), flatpak_installed)
}

pub fn nix_els_now() -> Arc<Vec<Obj>> {
    warm("nixels", || stamp_key(&stamp(&[index::nix_manifest().as_deref()])), None, index::nix_elements)
}

pub fn nix_profile_now() -> Arc<Vec<Obj>> {
    warm(
        "nixprof",
        || {
            let m = index::nix_manifest();
            let i = index::nix_index();
            format!("{}{}", stamp_key(&stamp(&[m.as_deref()])), stamp_key(&stamp(&[i.as_deref()])))
        },
        None,
        index::nix_profile,
    )
}

pub const TTL: f64 = 20.0;

pub fn agents_now() -> Arc<Option<Vec<Obj>>> {
    warm("agents", String::new, Some(TTL), ext::agents_list)
}

pub fn models_now() -> Arc<Vec<Obj>> {
    warm("models", String::new, Some(TTL), ext::local_models_list)
}

pub fn arch_now() -> Arc<Option<Obj>> {
    warm("arch", String::new, Some(TTL), ext::arch_status)
}

pub fn nix_status_now() -> Arc<Option<Obj>> {
    warm("nixstatus", String::new, Some(TTL), index::nix_status)
}

const COMPACT: [&str; 21] = ["key", "src", "id", "pkg", "name", "summary", "icon", "dev", "verified", "cats", "installed", "available", "note", "kind", "ver", "repo", "risk", "cve", "votes", "popularity", "unfree"];
const COMPACT2: [&str; 2] = ["vendor", "system_only"];

pub fn compact(e: &Obj, extra: Option<Obj>) -> Obj {
    let mut o = Obj::new();
    for k in COMPACT.iter().chain(COMPACT2.iter()) {
        if let Some(v) = e.get(*k) {
            let skip = match v {
                Value::Null => true,
                Value::String(s) => s.is_empty(),
                Value::Array(a) => a.is_empty(),
                _ => false,
            };
            if !skip {
                o.insert(k.to_string(), v.clone());
            }
        }
    }
    if let Some(Value::Array(sh)) = e.get("shots") {
        if let Some(first) = sh.first() {
            o.insert("shot".into(), first.get("thumb").cloned().unwrap_or(Value::Null));
        }
    }
    if let Some(x) = extra {
        for (k, v) in x {
            o.insert(k, v);
        }
    }
    o
}

pub fn blob_line(a: &Obj) -> String {
    let cats = match a.get("cats") {
        Some(Value::Array(c)) => c.iter().map(|x| or_str(Some(x))).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    };
    [or_str(a.get("name")), or_str(a.get("summary")), or_str(a.get("kw")), or_str(a.get("id")), or_str(a.get("pkg")), cats].join(" ").to_lowercase()
}

pub fn token_line(a: &Obj) -> String {
    let cats = match a.get("cats") {
        Some(Value::Array(c)) => c.iter().map(|x| or_str(Some(x))).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    };
    let joined = [or_str(a.get("summary")), or_str(a.get("kw")), or_str(a.get("id")), or_str(a.get("pkg")), cats].join(" ").to_lowercase();
    let mut out = String::with_capacity(joined.len() + 1);
    out.push(' ');
    let mut run = false;
    for c in joined.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '+' {
            out.push(c);
            run = false;
        } else {
            if !run {
                out.push(' ');
            }
            run = true;
        }
    }
    out
}

pub type FpFn = Box<dyn FnOnce() -> Arc<HashMap<String, FpInst>>>;

pub struct Ctx {
    pub cat: Arc<Catalog>,
    pub status: Arc<HashMap<String, Dpkg>>,
    pub fp: Arc<HashMap<String, FpInst>>,
    pub nixattrs: HashSet<String>,
}

const ORDER: [&str; 7] = ["flathub", "vendor", "apt", "nix", "arch", "aur", "agent"];

impl Ctx {
    pub fn new(live: bool, fp: Option<FpFn>) -> Result<Ctx, String> {
        let cat = catalog()?;
        if !live {
            return Ok(Ctx { cat, status: Arc::new(HashMap::new()), fp: Arc::new(HashMap::new()), nixattrs: HashSet::new() });
        }
        let status = status_now();
        let fp = match fp {
            Some(f) => f(),
            None => flatpaks_now(),
        };
        let nixattrs = nix_els_now().iter().map(|e| or_str(e.get("attr"))).collect();
        Ok(Ctx { cat, status, fp, nixattrs })
    }

    pub fn apps(&self) -> &[Obj] {
        &self.cat.apps
    }

    pub fn installed(&self, a: &Obj) -> bool {
        let pkg = || a.get("pkg").map(py_str).unwrap_or_default();
        match as_str(a.get("src")) {
            "apt" | "vendor" => a.get("pkg").is_some() && self.status.contains_key(&pkg()),
            "flathub" => self.fp.contains_key(&py_str(a.get("id").unwrap_or(&Value::Null))),
            "nix" => a.get("pkg").is_some() && self.nixattrs.contains(&pkg()),
            _ => opt_truthy(a.get("installed")),
        }
    }

    pub fn group<'a>(&'a self, a: &'a Obj) -> Vec<&'a Obj> {
        let mut res: Vec<&Obj> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut ks: Vec<Option<&Value>> = vec![a.get("id"), a.get("cid")];
        if let Some(Value::Array(d)) = a.get("desktop") {
            ks.extend(d.iter().map(Some));
        }
        for k in ks {
            if let Some(list) = self.cat.by_id.get(&norm_id_v(k)) {
                for i in list {
                    let b = &self.cat.apps[*i];
                    let bk = py_str(b.get("key").unwrap_or(&Value::Null));
                    if !seen.contains(&bk) {
                        seen.insert(bk);
                        res.push(b);
                    }
                }
            }
        }
        if !seen.contains(&py_str(a.get("key").unwrap_or(&Value::Null))) {
            res.insert(0, a);
        }
        res
    }

    pub fn installed_i(&self, i: usize) -> bool {
        let m = &self.cat.meta()[i];
        match m.src.as_str() {
            "apt" | "vendor" => m.pkg.as_ref().map(|p| self.status.contains_key(p)).unwrap_or(false),
            "flathub" => self.fp.contains_key(&m.id),
            "nix" => m.pkg.as_ref().map(|p| self.nixattrs.contains(p)).unwrap_or(false),
            _ => m.installed,
        }
    }

    pub fn group_i(&self, i: usize) -> Vec<usize> {
        let mut res: Vec<usize> = Vec::new();
        let meta = self.cat.meta();
        for k in &meta[i].gkeys {
            if let Some(list) = self.cat.by_id.get(k) {
                for j in list {
                    if !res.iter().any(|x| meta[*x].key == meta[*j].key) {
                        res.push(*j);
                    }
                }
            }
        }
        if !res.iter().any(|x| meta[*x].key == meta[i].key) {
            res.insert(0, i);
        }
        res
    }

    fn rank_i(&self, i: usize) -> (u8, u8, u8, u8) {
        let m = &self.cat.meta()[i];
        (
            if self.installed_i(i) { 0 } else { 1 },
            if m.src == "vendor" && m.prefer { 0 } else { 1 },
            if m.src == "flathub" { 0 } else { 1 },
            if m.remote_flathub { 0 } else { 1 },
        )
    }

    pub fn obj_i(&self, i: usize) -> Obj {
        let grp = self.group_i(i);
        let meta = self.cat.meta();
        let mut b = grp[0];
        let mut br = self.rank_i(b);
        for g in &grp[1..] {
            let r = self.rank_i(*g);
            if r < br {
                b = *g;
                br = r;
            }
        }
        let mut ex = Obj::new();
        ex.insert("installed".into(), json!(self.installed_i(b)));
        let mut o = compact(&self.cat.apps[b], Some(ex));
        let mut srcs: Vec<&str> = Vec::new();
        for x in &grp {
            let s = meta[*x].src.as_str();
            if !srcs.contains(&s) {
                srcs.push(s);
            }
        }
        srcs.sort_by_key(|s| ORDER.iter().position(|x| x == s).unwrap_or(9));
        o.insert("srcs".into(), json!(srcs));
        let bsrc = meta[b].src.as_str();
        let mut alt = Obj::new();
        for x in &grp {
            let xs = meta[*x].src.as_str();
            if xs != bsrc && !alt.contains_key(xs) {
                let xa = &self.cat.apps[*x];
                let mut m = Obj::new();
                for k in ["key", "src", "id", "pkg", "remote", "unfree", "vendor"] {
                    if let Some(v) = xa.get(k) {
                        if truthy(v) {
                            m.insert(k.to_string(), v.clone());
                        }
                    }
                }
                m.insert("installed".into(), json!(self.installed_i(*x)));
                alt.insert(xs.to_string(), Value::Object(m));
            }
        }
        if !alt.is_empty() {
            o.insert("alt".into(), Value::Object(alt));
        }
        if !opt_truthy(o.get("icon")) {
            for x in &grp {
                if let Some(ic) = self.cat.apps[*x].get("icon").filter(|v| truthy(v)) {
                    o.insert("icon".into(), ic.clone());
                    break;
                }
            }
        }
        if grp.iter().any(|x| self.installed_i(*x)) {
            o.insert("installed".into(), json!(true));
        }
        o
    }

    pub fn lookup_i(&self, ident: &str) -> Option<usize> {
        if let Some(list) = self.cat.by_id.get(&norm_id(ident)) {
            if let Some(i) = list.first() {
                return Some(*i);
            }
        }
        self.cat.by_key.get(ident).copied()
    }

    pub fn lookup(&self, ident: &str) -> Option<&Obj> {
        if let Some(list) = self.cat.by_id.get(&norm_id(ident)) {
            if let Some(i) = list.first() {
                return Some(&self.cat.apps[*i]);
            }
        }
        self.cat.key(ident)
    }
}

pub fn dedupe_i(ctx: &Ctx, apps: &[usize], limit: usize) -> Vec<usize> {
    let mut res = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let meta = ctx.cat.meta();
    for a in apps {
        if limit > 0 && res.len() >= limit {
            break;
        }
        let k = ctx.group_i(*a).iter().map(|x| meta[*x].key.as_str()).min().unwrap_or("");
        if seen.contains(k) {
            continue;
        }
        seen.insert(k);
        res.push(*a);
    }
    res
}

