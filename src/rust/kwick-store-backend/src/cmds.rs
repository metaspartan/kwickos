use crate::appstream::{dep11_sources, flatpak_sources};
use crate::ctx::*;
use crate::ext::*;
use crate::index::{self, full_entry, nix_exe, nix_on, nix_plain, nixmod, vendor_catalog, vendor_repo_on, vendor_source, vendor_source_file, which};
use crate::pkgs::{self, apt_available, apt_cache_search, pkg_info, vkey};
use crate::state::{cfg, check, warm, Cancelled};
use crate::util::*;
use kwick_nix_index as nix;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub enum Fail {
    Cancelled,
    Err(String),
}

impl From<String> for Fail {
    fn from(s: String) -> Fail {
        Fail::Err(s)
    }
}

impl From<Cancelled> for Fail {
    fn from(_: Cancelled) -> Fail {
        Fail::Cancelled
    }
}

pub type R = Result<Value, Fail>;

fn err(msg: impl Into<String>) -> Value {
    json!({"error": msg.into()})
}

pub fn curated() -> Arc<Obj> {
    let p = join(&cfg().data, "curated.json");
    warm("curated", || stamp_key(&stamp(&[Some(&p)])), None, || match load_json(&p) {
        Some(Value::Object(o)) => o,
        _ => Obj::new(),
    })
}

fn list_of<'a>(o: &'a Obj, k: &str) -> &'a [Value] {
    match o.get(k) {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

fn popular_rank() -> HashMap<String, i64> {
    let cur = curated();
    list_of(&cur, "popular").iter().enumerate().map(|(i, x)| (norm_id_v(Some(x)), i as i64)).collect()
}

type SortKey = (i64, u8, u8, u8, i64, String);

fn sort_key_i(m: &crate::ctx::Meta, pr: &HashMap<String, i64>) -> SortKey {
    (
        pr.get(&m.nid).copied().unwrap_or(999),
        if m.verified { 0 } else { 1 },
        if m.shots { 0 } else { 1 },
        if m.src == "flathub" { 0 } else { 1 },
        (-m.date).div_euclid(30 * 86400),
        m.name_low.clone(),
    )
}

fn cat_counts(apps: &[Obj], categories: &[Value]) -> Vec<i64> {
    let sets: Vec<HashSet<String>> = categories.iter().map(|c| match c.get("match") {
        Some(Value::Array(m)) => m.iter().map(py_str).collect(),
        _ => HashSet::new(),
    }).collect();
    let mut counts = vec![0i64; sets.len()];
    for a in apps {
        let cs: Vec<String> = match a.get("cats") {
            Some(Value::Array(c)) if !c.is_empty() => c.iter().map(py_str).collect(),
            _ => continue,
        };
        for (i, m) in sets.iter().enumerate() {
            if cs.iter().any(|c| m.contains(c)) {
                counts[i] += 1;
            }
        }
    }
    counts
}

fn agents_vec() -> Vec<Obj> {
    agents_now().as_ref().clone().unwrap_or_default()
}

fn prefetch() {
    if !crate::state::serving() {
        return;
    }
    std::thread::spawn(|| drop(flatpaks_now()));
    std::thread::spawn(|| drop(agents_now()));
    std::thread::spawn(|| drop(models_now()));
    std::thread::spawn(|| drop(arch_now()));
    std::thread::spawn(|| drop(nix_status_now()));
}

pub fn cmd_home(_args: &[String]) -> R {
    prefetch();
    let ctx = Ctx::new(true, None)?;
    let cur = curated();
    let pr = popular_rank();
    let mut feat = Vec::new();
    for f in list_of(&cur, "featured") {
        let f = match f.as_object() {
            Some(o) => o,
            None => continue,
        };
        let fid = f.get("id").map(py_str).ok_or_else(|| "KeyError: 'id'".to_string())?;
        let mut ai = ctx.lookup_i(&fid);
        for alt in list_of(f, "alt") {
            if ai.is_some() {
                break;
            }
            ai = ctx.lookup_i(&py_str(alt));
        }
        let ai = match ai {
            Some(a) => a,
            None => continue,
        };
        let a = ctx.cat.get(ai);
        let mut o = ctx.obj_i(ai);
        let full = ctx.cat.key(as_str(o.get("key"))).unwrap_or(a);
        let shots = match full.get("shots").filter(|v| truthy(v)).or_else(|| a.get("shots").filter(|v| truthy(v))) {
            Some(Value::Array(s)) => s.clone(),
            _ => Vec::new(),
        };
        let name = o.get("name").cloned().unwrap_or(Value::Null);
        let summary = get_or(&o, "summary", json!(""));
        o.insert("eyebrow".into(), get_or(f, "eyebrow", json!("")));
        o.insert("title".into(), or_val(f.get("title"), name));
        o.insert("tagline".into(), or_val(f.get("tagline"), summary));
        o.insert("tint".into(), or_val(f.get("tint"), json!([])));
        o.insert("hero".into(), shots.first().and_then(|s| s.get("full")).cloned().unwrap_or(json!("")));
        o.insert("brand".into(), or_val(full.get("brand"), json!({})));
        feat.push(Value::Object(o));
    }
    let mut sections: Vec<Value> = Vec::new();
    for s in list_of(&cur, "sections") {
        let s = match s.as_object() {
            Some(o) => o,
            None => continue,
        };
        let mut items = Vec::new();
        for ident in list_of(s, "items") {
            if let Some(a) = ctx.lookup_i(&py_str(ident)) {
                items.push(Value::Object(ctx.obj_i(a)));
            }
        }
        if !items.is_empty() {
            sections.push(json!({"id": get_or(s, "id", Value::Null), "title": get_or(s, "title", Value::Null), "subtitle": get_or(s, "subtitle", json!("")), "items": items}));
        }
    }
    let nowt = now();
    let mut used: HashSet<String> = list_of(&cur, "featured").iter().map(|f| norm_id_v(f.get("id"))).collect();
    for s in list_of(&cur, "sections") {
        if let Some(Value::Array(items)) = s.get("items") {
            used.extend(items.iter().map(|x| norm_id_v(Some(x))));
        }
    }
    let meta = ctx.cat.meta();
    let mut fresh: Vec<usize> = (0..meta.len())
        .filter(|i| {
            let m = &meta[*i];
            m.src == "flathub" && m.verified && (m.date as f64) > nowt - 45.0 * 86400.0 && m.shots && !used.contains(&m.nid)
        })
        .collect();
    fresh.sort_by_key(|i| (pr.get(&meta[*i].nid).copied().unwrap_or(999), -meta[*i].date));
    let fresh = dedupe_i(&ctx, &fresh, 12);
    if !fresh.is_empty() {
        let items: Vec<Value> = fresh.iter().map(|a| Value::Object(ctx.obj_i(*a))).collect();
        let at = sections.len().min(1);
        sections.insert(at, json!({"id": "fresh", "title": "New & Updated", "subtitle": "Verified apps with a release in the last weeks", "items": items}));
    }
    let cats_def: Vec<Value> = list_of(&cur, "categories").to_vec();
    let catkey = format!("{:p}{}{}", Arc::as_ptr(&ctx.cat), ctx.apps().len(), dumps(&Value::Array(cats_def.clone())));
    let counts = warm("catcount", || catkey, None, || cat_counts(ctx.apps(), &cats_def));
    let mut cats = Vec::new();
    for (c, n) in cats_def.iter().zip(counts.iter()) {
        let c = c.as_object().cloned().unwrap_or_default();
        cats.push(json!({"id": get_or(&c, "id", Value::Null), "name": get_or(&c, "name", Value::Null), "glyph": get_or(&c, "glyph", json!("")), "tint": get_or(&c, "tint", json!("")), "count": n}));
    }
    let ag = agents_vec();
    if !ag.is_empty() {
        let items: Vec<Value> = ag.iter().filter(|a| as_str(a.get("kind")) != "local-models").map(|a| Value::Object(compact(a, None))).collect();
        sections.push(json!({"id": "agents", "title": "AI Agents", "subtitle": "Assistants and coding agents, set up by KwickOS", "items": items}));
        let loc = local_ai_items(Some(&ag));
        if !loc.is_empty() {
            sections.push(json!({"id": "local-ai", "title": "Local AI", "subtitle": "Run open models on this computer, with no account", "items": loc}));
        }
    }
    Ok(json!({"featured": feat, "sections": sections, "categories": cats, "count": ctx.apps().len(), "sources": sources_obj()}))
}

pub fn sources_obj() -> Value {
    let (files, _, kind) = dep11_sources();
    let fps = flatpak_sources();
    let ar = arch_now();
    let ag = which("kwick-agents").is_some();
    let arch = match ar.as_ref() {
        Some(a) if !a.is_empty() => Value::Object(a.clone()),
        _ => json!({"installed": false, "available": deb_arch() == "amd64" && apt_available("kwick-arch")}),
    };
    json!({
        "apt": {"available": which("apt-get").is_some(), "appstream": !files.is_empty(), "kind": kind},
        "flathub": {"available": which("flatpak").is_some(), "catalog": !fps.is_empty(), "remotes": fps.iter().map(|x| x.1.clone()).collect::<Vec<_>>()},
        "arch": arch,
        "agents": {"installed": ag},
        "nix": nix_source(),
        "vendor": vendor_source(),
    })
}

pub fn nix_source() -> Value {
    let st = match nix_status_now().as_ref() {
        Some(s) => s.clone(),
        None => return json!({"installed": false, "available": false}),
    };
    let idx = match st.get("index") {
        Some(Value::Object(o)) => o.clone(),
        _ => Obj::new(),
    };
    let supported = st.get("supported") != Some(&Value::Bool(false));
    json!({
        "installed": true,
        "supported": supported,
        "reason": get_or(&st, "reason", json!("")),
        "enabled": opt_truthy(st.get("enabled")) && supported,
        "cache": st.get("cache") != Some(&Value::Bool(false)),
        "note": get_or(&st, "note", json!("")),
        "branch": get_or(&st, "branch", json!("")),
        "version": get_or(&st, "version", json!("")),
        "indexed": opt_truthy(idx.get("path")),
        "packages": get_or(&st, "packages", json!(0)),
    })
}

pub fn cmd_sources(_args: &[String]) -> R {
    Ok(sources_obj())
}

pub fn cmd_browse(args: &[String]) -> R {
    let cid = args.first().cloned().unwrap_or_default();
    let ctx = Ctx::new(true, None)?;
    let pr = popular_rank();
    if cid == "agents" {
        let items: Vec<Value> = agents_vec().iter().filter(|a| as_str(a.get("kind")) != "local-models").map(|a| Value::Object(compact(a, None))).collect();
        return Ok(json!({"id": cid, "name": "AI Agents", "items": items}));
    }
    if cid == "local-ai" {
        return Ok(json!({"id": cid, "name": "Local AI", "items": local_ai_items(None)}));
    }
    if cid == "vendor" {
        let meta = ctx.cat.meta();
        let mut vs: Vec<usize> = (0..meta.len()).filter(|i| meta[*i].src == "vendor").collect();
        vs.sort_by_cached_key(|i| sort_key_i(&meta[*i], &pr));
        let mut items = Vec::new();
        for ai in vs {
            let a = ctx.cat.get(ai);
            let mut o = ctx.obj_i(ai);
            let alt_vendor = o.get("alt").and_then(|x| x.get("vendor")).and_then(|x| x.as_object()).cloned();
            if as_str(o.get("src")) != "vendor" {
                if let Some(av) = alt_vendor.filter(|m| !m.is_empty()) {
                    for (k, v) in av {
                        o.insert(k, v);
                    }
                    o.insert("vendor".into(), get_or(a, "vendor", json!("")));
                }
            }
            items.push(Value::Object(o));
        }
        return Ok(json!({"id": cid, "name": "From the Makers", "items": items}));
    }
    let cur = curated();
    let cat = list_of(&cur, "categories").iter().find(|c| c.get("id").map(py_str).as_deref() == Some(cid.as_str())).cloned();
    let cat = match cat.and_then(|c| c.as_object().cloned()) {
        Some(c) => c,
        None => return Ok(json!({"id": cid, "items": []})),
    };
    let m: HashSet<String> = list_of(&cat, "match").iter().map(py_str).collect();
    let meta = ctx.cat.meta();
    let mut apps: Vec<usize> = (0..meta.len()).filter(|i| meta[*i].cats.iter().any(|c| m.contains(c))).collect();
    apps.sort_by_cached_key(|i| sort_key_i(&meta[*i], &pr));
    let apps = dedupe_i(&ctx, &apps, 240);
    let items: Vec<Value> = apps.iter().map(|a| Value::Object(ctx.obj_i(*a))).collect();
    Ok(json!({"id": cid, "name": get_or(&cat, "name", Value::Null), "items": items}))
}

struct Word<'a> {
    w: &'a str,
    f: memchr::memmem::Finder<'a>,
    sp: memchr::memmem::Finder<'static>,
}

fn score(sc: &crate::ctx::SearchCache, i: usize, a: &Obj, q: &str, words: &[Word]) -> f64 {
    let name = sc.name[i].as_str();
    let mut s = 0.0;
    if name == q {
        s += 100.0;
    } else if name.starts_with(q) {
        s += 60.0;
    } else if name.contains(q) {
        s += 40.0;
    }
    let inname: Vec<bool> = words.iter().map(|w| w.f.find(name.as_bytes()).is_some()).collect();
    for (w, n) in words.iter().zip(&inname) {
        if *n {
            continue;
        }
        if w.sp.find(sc.tok[i].as_bytes()).is_none() {
            return 0.0;
        }
    }
    let pkg = as_str(a.get("pkg"));
    for (w, n) in words.iter().zip(&inname) {
        if *n {
            s += 12.0;
        }
        if w.f.find(sc.kw[i].as_bytes()).is_some() {
            s += 6.0;
        }
        if w.f.find(sc.summary[i].as_bytes()).is_some() {
            s += 4.0;
        }
        if w.f.find(sc.id[i].as_bytes()).is_some() || w.w == pkg {
            s += 5.0;
        }
    }
    if opt_truthy(a.get("verified")) {
        s += 6.0;
    }
    if opt_truthy(a.get("shots")) {
        s += 3.0;
    }
    if as_str(a.get("src")) == "flathub" {
        s += 1.0;
    }
    s
}

pub fn cmd_search(args: &[String]) -> R {
    let q = args.iter().filter(|a| !a.starts_with("--")).cloned().collect::<Vec<_>>().join(" ");
    let q = strip(&q).to_lowercase();
    let fp_t = std::thread::spawn(flatpaks_now);
    let ag_t = std::thread::spawn(agents_now);
    let ctx = Ctx::new(true, Some(Box::new(move || fp_t.join().unwrap_or_else(|_| Arc::new(HashMap::new())))))?;
    let words: Vec<&str> = split_ws(&q);
    let mut scored: Vec<(f64, usize)> = Vec::new();
    let sc = ctx.cat.search();
    if !words.is_empty() {
        let ws: Vec<Word> = words.iter().map(|w| Word { w, f: memchr::memmem::Finder::new(w.as_bytes()), sp: memchr::memmem::Finder::new(format!(" {}", w).as_bytes()).into_owned() }).collect();
        for (i, a) in ctx.apps().iter().enumerate() {
            if i & 1023 == 0 {
                check()?;
            }
            let blob = sc.blob[i].as_bytes();
            if !ws.iter().all(|w| w.f.find(blob).is_some()) {
                continue;
            }
            let s = score(sc, i, a, &q, &ws);
            if s > 0.0 {
                scored.push((s, i));
            }
        }
    }
    scored.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| sc.name[x.1].cmp(&sc.name[y.1])));
    check()?;
    let ordered: Vec<usize> = scored.iter().map(|x| x.1).collect();
    let items: Vec<Value> = dedupe_i(&ctx, &ordered, 80).iter().map(|a| Value::Object(ctx.obj_i(*a))).collect();
    check()?;
    let mut pkgs: Vec<Value> = Vec::new();
    let have = ctx.cat.have.get_or_init(|| ctx.apps().iter().filter(|a| matches!(as_str(a.get("src")), "apt" | "vendor")).map(|a| a.get("pkg").map(py_str).unwrap_or_else(|| "None".into())).collect());
    if !words.is_empty() && q.chars().count() >= 2 {
        pkgs = apt_cache_search(&q, &have, &ctx.status, 30).into_iter().map(Value::Object).collect();
        if nixmod() && nix_on() {
            if let Some(ip) = nix::index_path(false) {
                for r in nix::search(&q, 30, Some(&ip)) {
                    if !ctx.cat.by_nix.contains_key(get_str(&r, "attr")) {
                        pkgs.push(Value::Object(nix_plain(&r, &ctx.nixattrs)));
                    }
                }
            }
        }
    }
    let agents = ag_t.join().unwrap_or_else(|_| Arc::new(None));
    let mut ag = Vec::new();
    for a in agents.as_ref().as_deref().unwrap_or(&[]) {
        let hay = format!("{} {} {} agent ai", as_str(a.get("name")), as_str(a.get("id")), as_str(a.get("summary"))).to_lowercase();
        if words.is_empty() || words.iter().all(|w| hay.contains(w)) {
            ag.push(Value::Object(compact(a, None)));
        }
    }
    Ok(json!({"query": q, "items": items, "packages": pkgs, "agents": ag}))
}

fn by_pkg_fn(ctx: &Ctx) -> impl Fn(&str) -> Option<Obj> + '_ {
    move |n: &str| ctx.cat.pkg(n).cloned()
}

pub fn cmd_search_arch(args: &[String]) -> R {
    let aur = args.iter().any(|a| a == "--aur");
    let q = strip(&args.iter().filter(|a| !a.starts_with("--")).cloned().collect::<Vec<_>>().join(" ")).to_string();
    let st = arch_now();
    let enabled = st.as_ref().as_ref().map(|s| opt_truthy(s.get("enabled"))).unwrap_or(false);
    if !enabled {
        return Ok(json!({"query": q, "aur": aur, "items": [], "enabled": false}));
    }
    let ctx = Ctx::new(false, None)?;
    let inst = arch_installed();
    let mut cmd: Vec<&str> = vec!["search", &q];
    if aur {
        cmd.push("--aur");
    }
    cmd.push("--json");
    let d = arch_json(&cmd, 90);
    if let Some(Value::Object(o)) = &d {
        if let Some(e) = o.get("error").filter(|v| truthy(v)) {
            return Ok(json!({"query": q, "aur": aur, "items": [], "error": e, "enabled": true}));
        }
    }
    let bp = by_pkg_fn(&ctx);
    let is_inst = |n: &str| inst.iter().any(|x| x.0 == n);
    let items: Vec<Value> = arch_list(&d).iter().filter_map(|p| p.as_object()).map(|p| Value::Object(arch_obj(p, aur, &bp, &is_inst))).take(60).collect();
    Ok(json!({"query": q, "aur": aur, "items": items, "enabled": true}))
}

fn fp_remote_ok(s: &str) -> bool {
    let s = dollar(s);
    let mut it = s.chars();
    match it.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    let rest: Vec<char> = it.collect();
    rest.len() <= 63 && rest.iter().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(*c))
}

fn fp_summary_stamp(remote: &str) -> Vec<Stamp1> {
    let a = join(&cfg().fp_summaries, &format!("{}.idx", remote));
    let b = join(&cfg().fp_summaries, remote);
    stamp(&[Some(&a), Some(&b)])
}

pub fn fp_table(remote: &str) -> Arc<Obj> {
    if !fp_remote_ok(remote) {
        return Arc::new(Obj::new());
    }
    let path = join(&cfg().cache, &format!("flatpak-{}.json", remote));
    let r1 = remote.to_string();
    let r2 = remote.to_string();
    warm(&format!("fptable:{}", remote), move || stamp_key(&fp_summary_stamp(&r1)), None, move || {
        let st = fp_summary_stamp(&r2);
        if st.iter().all(|x| x.is_none()) {
            return Obj::new();
        }
        let key = stamp_json(&st);
        if let Some(Value::Object(d)) = load_json(&path) {
            if d.get("key") == Some(&key) {
                if let Some(Value::Object(refs)) = d.get("refs") {
                    return refs.clone();
                }
            }
        }
        let r = run(&["flatpak", "remote-ls", "--system", "--cached", "--app", "--columns=ref,version,download-size,installed-size,runtime", &r2], 120, Some(&fp_env()));
        if r.rc != 0 {
            return Obj::new();
        }
        let mut refs = Obj::new();
        for l in splitlines(&r.out) {
            let p: Vec<&str> = l.split('\t').collect();
            if p.len() >= 5 && p[0].starts_with("app/") {
                refs.insert(p[0].to_string(), json!({"version": p[1], "download": nbsp(p[2]), "installed": nbsp(p[3]), "runtime": p[4]}));
            }
        }
        if !refs.is_empty() && makedirs(&cfg().cache).is_ok() {
            let _ = index::write_json(&path, &json!({"key": key, "refs": Value::Object(refs.clone())}));
        }
        refs
    })
}

fn fp_remote_info(e: &Obj) -> Obj {
    let mut info = Obj::new();
    if which("flatpak").is_none() {
        return info;
    }
    let inst = "--system";
    let remote = e.get("remote").map(py_str).unwrap_or_else(|| "flathub".into());
    let has_ref = opt_truthy(e.get("ref"));
    let r#ref = if has_ref { py_str(&e["ref"]) } else { py_str(e.get("id").unwrap_or(&Value::Null)) };
    let env = fp_env();
    let row = if has_ref { fp_table(&remote).get(&r#ref).cloned() } else { None };
    if let Some(Value::Object(row)) = row.filter(|r| truthy(r)) {
        for (k, v) in row {
            info.insert(k, v);
        }
        let rm = remote.clone();
        let rf = r#ref.clone();
        let env2 = env.clone();
        let meta = warm(&format!("fpmeta:{}", r#ref), || stamp_key(&fp_summary_stamp(&remote)), None, move || {
            let r = run(&["flatpak", "remote-info", inst, "--cached", "--show-metadata", &rm, &rf], 40, Some(&env2));
            (r.rc, r.out)
        });
        if meta.0 == 0 {
            info.insert("metadata".into(), json!(meta.1));
            return info;
        }
    }
    let r = run(&["flatpak", "remote-info", inst, &remote, &r#ref], 40, Some(&env));
    if r.rc == 0 {
        for l in splitlines(&r.out) {
            if let Some((k, v)) = strip(l).split_once(':') {
                info.insert(strip(k).to_lowercase(), json!(nbsp(v)));
            }
        }
    }
    let r = run(&["flatpak", "remote-info", inst, "--show-metadata", &remote, &r#ref], 40, Some(&env));
    if r.rc == 0 {
        info.insert("metadata".into(), json!(r.out));
    }
    info
}

fn parse_keyfile(text: &str) -> HashMap<String, Vec<(String, String)>> {
    let mut res: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut sec: Option<String> = None;
    for l in splitlines(text) {
        let l = strip(l);
        if l.starts_with('[') && l.ends_with(']') && l.len() >= 2 {
            let s = l[1..l.len() - 1].to_string();
            res.entry(s.clone()).or_default();
            sec = Some(s);
        } else if l.contains('=') {
            if let Some(s) = &sec {
                let (k, v) = l.split_once('=').unwrap_or((l, ""));
                let e = res.entry(s.clone()).or_default();
                let k = strip(k).to_string();
                let v = strip(v).to_string();
                match e.iter_mut().find(|x| x.0 == k) {
                    Some(x) => x.1 = v,
                    None => e.push((k, v)),
                }
            }
        }
    }
    res
}

pub fn fp_permissions(meta: &str) -> (Vec<Value>, i64, &'static str) {
    let kf = parse_keyfile(meta);
    let empty = Vec::new();
    let ctx = kf.get("Context").unwrap_or(&empty);
    let split = |k: &str| -> Vec<String> { ctx.iter().find(|x| x.0 == k).map(|x| x.1.split(';').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect()).unwrap_or_default() };
    let shared = split("shared");
    let sockets = split("sockets");
    let devices = split("devices");
    let fs = split("filesystems");
    let feats = split("features");
    let mut perms: Vec<Value> = Vec::new();
    let mut add = |id: &str, title: &str, detail: &str, level: i64| perms.push(json!({"id": id, "title": title, "detail": detail, "level": level}));
    let has = |v: &Vec<String>, x: &str| v.iter().any(|s| s == x);
    if has(&shared, "network") {
        add("network", "Network", "Can access the internet and your local network", 0);
    } else {
        add("network", "No network access", "Cannot reach the internet", -1);
    }
    let head = |f: &str| f.split(':').next().unwrap_or("").to_string();
    let host: Vec<&String> = fs.iter().filter(|f| ["host", "host-os", "host-etc", "/"].contains(&head(f).as_str())).collect();
    let home: Vec<&String> = fs.iter().filter(|f| ["home", "~"].contains(&head(f).as_str())).collect();
    let other: Vec<&String> = fs.iter().filter(|f| !host.contains(f) && !home.contains(f) && !f.starts_with('!')).collect();
    if !host.is_empty() {
        add("files", "All files", "Can read and change every file on the computer", 2);
    } else if !home.is_empty() {
        add("files", "Home folder", "Can read and change files in your home folder", 1);
    } else if !other.is_empty() {
        let mut names: Vec<String> = other.iter().map(|f| head(f).replace("xdg-", "").replace("~/", "")).collect::<HashSet<_>>().into_iter().collect();
        names.sort();
        names.truncate(4);
        add("files", "Some folders", &format!("Can use: {}", names.join(", ")), 1);
    } else {
        add("files", "No file access", "Opens files only through the file chooser you control", -1);
    }
    if has(&sockets, "x11") && !has(&sockets, "wayland") {
        add("display", "Legacy display (X11)", "Can see and type into other X11 windows", 2);
    } else if has(&sockets, "fallback-x11") || has(&sockets, "wayland") {
        add("display", "Own windows", "Draws only its own windows (Wayland)", 0);
    }
    if has(&devices, "all") {
        add("devices", "All devices", "Can use webcams, game controllers, USB and other devices", 1);
    } else if has(&devices, "dri") {
        add("devices", "Graphics acceleration", "Uses the GPU", 0);
    }
    if has(&sockets, "pulseaudio") {
        add("audio", "Microphone and speakers", "Can play sound and may record audio", 1);
    }
    if has(&sockets, "system-bus") || has(&sockets, "session-bus") {
        add("bus", "Full system access", "Can talk to every desktop and system service", 2);
    }
    if let Some(sess) = kf.get("Session Bus Policy") {
        if sess.iter().any(|x| x.0.starts_with("org.freedesktop.Flatpak")) {
            add("escape", "Can run outside the sandbox", "Uses org.freedesktop.Flatpak to start host commands", 2);
        }
    }
    if has(&feats, "devel") {
        add("devel", "Debugging", "Can trace other processes in its sandbox", 1);
    }
    if has(&feats, "bluetooth") {
        add("bluetooth", "Bluetooth", "Can use Bluetooth devices", 1);
    }
    let worst = perms.iter().filter_map(|p| p.get("level").and_then(|l| l.as_i64())).fold(0, i64::max);
    let rating = match worst {
        0 => "Sandboxed",
        1 => "Sandboxed with some access",
        _ => "Weak sandbox",
    };
    (perms, worst, rating)
}

pub struct Pending {
    pub order: Vec<(String, String)>,
    pub map: HashMap<(String, String), Value>,
}

impl Pending {
    pub fn get(&self, kind: &str, name: &str) -> Option<&Value> {
        self.map.get(&(kind.to_string(), name.to_string()))
    }
}

pub fn pending_updates() -> Pending {
    let mut p = Pending { order: Vec::new(), map: HashMap::new() };
    let text = match read_text(&join(&cfg().update, "updates")) {
        Ok(t) => t,
        Err(_) => return p,
    };
    for l in splitlines(&text) {
        let f: Vec<&str> = l.trim_end_matches('\n').split('\t').collect();
        if f.len() >= 7 && (f[0] == "system" || f[0] == "apps") {
            let k = (f[0].to_string(), f[1].to_string());
            let size = if is_digits(f[4]) { f[4].parse::<i64>().unwrap_or(0) } else { 0 };
            let v = json!({"kind": f[0], "name": f[1], "from": f[2], "to": f[3], "size": size, "summary": if f[5] != "-" { f[5] } else { "" }, "security": f[6] == "1"});
            if !p.map.contains_key(&k) {
                p.order.push(k.clone());
            }
            p.map.insert(k, v);
        }
    }
    p
}

pub fn apt_show(pkg: &str) -> Obj {
    let mut f = pkg_info(pkg);
    if !f.is_empty() {
        let sec = get_str(&f, "Section").to_string();
        let comp = if sec.contains('/') { sec.split('/').next().unwrap_or("").to_string() } else { "main".to_string() };
        let size = get_str(&f, "Size").to_string();
        f.insert("Download-Size".into(), json!(if is_digits(&size) { human(size.parse::<f64>().unwrap_or(0.0)) } else { String::new() }));
        let origin = f.get("Origin").map(py_str).unwrap_or_else(|| "debian".into());
        f.insert("APT-Sources".into(), json!(format!("{}/{} ", origin, comp)));
        f.insert("Section".into(), json!(sec.rsplit('/').next().unwrap_or("")));
        return f;
    }
    if is_file(&cfg().pkg_tsv) {
        return Obj::new();
    }
    let r = run(&["apt-cache", "show", pkg], 60, None);
    let first = r.out.split("\n\n").next().unwrap_or("");
    for l in splitlines(first) {
        if l.starts_with(' ') || l.starts_with('\t') {
            continue;
        }
        if let Some((k, v)) = l.split_once(':') {
            if !f.contains_key(k) {
                f.insert(k.to_string(), json!(strip(v)));
            }
        }
    }
    f
}

fn vendor_show(pkg: &str) -> HashMap<String, String> {
    let r = run(&["apt-cache", "show", pkg], 60, None);
    let mut best: HashMap<String, String> = HashMap::new();
    if r.rc != 0 {
        return best;
    }
    for st in r.out.split("\n\n") {
        let mut f: HashMap<String, String> = HashMap::new();
        for l in splitlines(st) {
            if l.starts_with(' ') || l.starts_with('\t') {
                continue;
            }
            if let Some((k, v)) = l.split_once(':') {
                f.entry(k.to_string()).or_insert_with(|| strip(v).to_string());
            }
        }
        if f.get("Package").map(|s| s.as_str()) == Some(pkg) && (best.is_empty() || vkey(f.get("Version").map(|s| s.as_str()).unwrap_or("")) > vkey(best.get("Version").map(|s| s.as_str()).unwrap_or(""))) {
            best = f;
        }
    }
    best
}

fn vendor_app_ok(s: &str) -> bool {
    let s = dollar(s);
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 32 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn alts(ctx: &Ctx, e: &Obj, okey: &str, vendor: bool) -> Value {
    let mut res = Vec::new();
    for x in ctx.group(e) {
        if as_str(x.get("key")) == okey {
            continue;
        }
        let mut m = Obj::new();
        m.insert("key".into(), get_or(x, "key", Value::Null));
        m.insert("src".into(), get_or(x, "src", Value::Null));
        m.insert("ver".into(), get_or(x, "ver", json!("")));
        m.insert("installed".into(), json!(ctx.installed(x)));
        if vendor {
            m.insert("vendor".into(), get_or(x, "vendor", json!("")));
        }
        res.push(Value::Object(m));
    }
    Value::Array(res)
}

fn app_vendor(app: &str) -> R {
    if !vendor_app_ok(app) {
        return Ok(err("invalid app name"));
    }
    let (repos, apps) = vendor_catalog();
    let a = match apps.iter().find(|x| x.app == app) {
        Some(a) => a.clone(),
        None => return Ok(err(format!("not found: vendor:{}", app))),
    };
    let r = match repos.iter().find(|x| x.repo == a.repo) {
        Some(r) => r.clone(),
        None => return Ok(err(format!("not found: vendor:{}", app))),
    };
    let ctx = Ctx::new(true, None)?;
    let e = full_entry(ctx.cat.key(&format!("vendor:{}", app)));
    let pkg = a.packages[0].clone();
    let mut o = match &e {
        Some(e) => e.clone(),
        None => {
            let icon = format!("theme:{}", if !a.desktop.is_empty() { norm_id(&a.desktop[0]) } else { app.to_string() });
            let mut o = Obj::new();
            o.insert("id".into(), json!(if a.flathub.is_empty() { app.to_string() } else { a.flathub.clone() }));
            o.insert("name".into(), json!(a.name));
            o.insert("summary".into(), json!(a.summary));
            o.insert("icon".into(), json!(icon));
            o.insert("cats".into(), json!(a.cats));
            o.insert("shots".into(), json!([]));
            o.insert("dev".into(), json!(a.vendor));
            o
        }
    };
    if !opt_truthy(o.get("desc")) {
        o.insert("desc".into(), json!(format!("<p>{}</p>", html_escape(&a.summary))));
    }
    let st = ctx.status.get(&pkg).cloned();
    let on = vendor_repo_on(&a.repo);
    let f = if on { vendor_show(&pkg) } else { HashMap::new() };
    let isz = f.get("Installed-Size").cloned().unwrap_or_default();
    let arch = deb_arch();
    let uri = r.uri.replace("{arch}", &arch);
    let host = {
        let mut s = uri.as_str();
        if let Some(i) = s.find("://") {
            if i > 0 && s[..i].bytes().all(|b| b.is_ascii_lowercase() || b == b'+') {
                s = &s[i + 3..];
            }
        }
        s.split('/').next().unwrap_or("").to_string()
    };
    let fpr = r.fingerprints.first().cloned().unwrap_or_default();
    let size = f.get("Size").cloned().unwrap_or_default();
    let home = if a.home.is_empty() { get_or(&o, "home", json!("")) } else { json!(a.home) };
    let ins = [
        ("key", json!(format!("vendor:{}", app))),
        ("src", json!("vendor")),
        ("pkg", json!(pkg)),
        ("vendor", json!(a.vendor)),
        ("repo", json!(a.repo)),
        ("repoOn", json!(on)),
        ("available", json!(a.arches.contains(&arch))),
        ("arches", json!(a.arches)),
        ("packages", json!(a.packages)),
        ("services", json!(a.services)),
        ("hint", json!(a.note)),
        ("home", home),
        ("origin", json!(format!("From {}", a.vendor))),
        ("installed", json!(st.is_some())),
        ("installedVer", json!(st.as_ref().map(|s| s.ver.clone()).unwrap_or_default())),
        ("remoteVer", json!(f.get("Version").cloned().unwrap_or_default())),
        ("download", json!(if is_digits(&size) { human(size.parse::<f64>().unwrap_or(0.0)) } else { String::new() })),
        ("installedSize", json!(if is_digits(&isz) { human(isz.parse::<f64>().unwrap_or(0.0) * 1024.0) } else { st.as_ref().map(|s| human(s.size as f64)).unwrap_or_default() })),
        ("source", json!({"uri": uri, "suite": r.suite, "components": r.components, "fingerprints": r.fingerprints, "file": vendor_source_file(&a.repo)})),
        ("permissions", json!([])),
    ];
    for (k, v) in ins {
        o.insert(k.to_string(), v);
    }
    o.insert("sandbox".into(), json!({"level": 2, "rating": "Not sandboxed", "text": format!("Installed system-wide from {}'s own apt repository; it runs with your full user permissions.", a.vendor)}));
    let upd = if st.is_some() { pending_updates().get("system", &pkg).cloned() } else { None };
    o.insert("update".into(), upd.clone().unwrap_or(Value::Null));
    if upd.as_ref().map(|u| opt_truthy(u.get("security"))).unwrap_or(false) {
        let to = upd.as_ref().and_then(|u| u.get("to")).map(py_str).unwrap_or_default();
        o.insert("security".into(), json!({"level": "warn", "text": format!("An update is waiting: {}. Install it in Updates.", to)}));
    } else {
        let fp_s = if fpr.is_empty() {
            "pinned".to_string()
        } else {
            let chars: Vec<char> = fpr.chars().collect();
            let n = chars.len() as i64;
            let mut parts = Vec::new();
            let mut i = n - 16;
            while i < n {
                let s = i.max(0) as usize;
                let e = (i + 4).clamp(0, n) as usize;
                let lo = if i < 0 { (n + i).max(0) as usize } else { s };
                let hi = if i + 4 < 0 { (n + i + 4).max(0) as usize } else { e };
                parts.push(if lo < hi { chars[lo..hi].iter().collect::<String>() } else { String::new() });
                i += 4;
            }
            parts.join(" ")
        };
        o.insert("security".into(), json!({"level": "ok", "text": format!("Official {} repository at {}. KwickOS pins {}'s signing key ({}) and apt refuses any package list or package it did not sign. Updates arrive with your system updates.", a.vendor, host, a.vendor, fp_s)}));
    }
    let altv = match &e {
        Some(e) => alts(&ctx, e, as_str(o.get("key")), true),
        None => json!([]),
    };
    o.insert("alts".into(), altv);
    Ok(Value::Object(o))
}

pub fn cmd_app(args: &[String]) -> R {
    let key = args.first().cloned().unwrap_or_default();
    let (src, ident) = match key.split_once(':') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (key.clone(), String::new()),
    };
    if src == "arch" || src == "aur" {
        return app_arch(&src, &ident);
    }
    if src == "nix" {
        return app_nix(&ident);
    }
    if src == "vendor" {
        return app_vendor(&ident);
    }
    if src == "agent" {
        for a in agents_vec() {
            if as_str(a.get("id")) == ident {
                let mut a = a.clone();
                a.insert("sandbox".into(), json!({"level": 2, "rating": "Not sandboxed", "text": "Agents run as command-line tools with your user permissions."}));
                a.insert("security".into(), json!({"level": "ok", "text": "KwickOS pins each agent release and verifies its SHA-256 before installing."}));
                a.insert("alts".into(), json!([]));
                return Ok(Value::Object(a));
            }
        }
        return Ok(err(format!("unknown agent {}", ident)));
    }
    if src == "model" {
        for m in models_now().iter() {
            if as_str(m.get("id")) == ident {
                let mut m = m.clone();
                m.insert("sandbox".into(), json!({"level": 1, "rating": "Sandboxed", "text": "The model runs inside the KwickOS inference engine, which only sees the GPU and its own folders."}));
                m.insert("security".into(), json!({"level": "ok", "text": "KwickOS checks the download against the published SHA-256 before the model is used."}));
                m.insert("alts".into(), json!([]));
                return Ok(Value::Object(m));
            }
        }
        return Ok(err(format!("unknown model {}", ident)));
    }
    let ctx = Ctx::new(true, None)?;
    let mut e0 = ctx.cat.key(&key);
    if e0.is_none() && src == "apt" {
        e0 = ctx.cat.pkg(&ident);
    }
    let mut e = full_entry(e0);
    if e.is_none() && src == "apt" {
        let f = apt_show(&ident);
        if !opt_truthy(f.get("Package")) {
            return Ok(err(format!("not found: {}", key)));
        }
        let mut n = Obj::new();
        n.insert("key".into(), json!(format!("apt:{}", ident)));
        n.insert("src".into(), json!("apt"));
        n.insert("id".into(), json!(ident));
        n.insert("pkg".into(), json!(ident));
        n.insert("name".into(), json!(ident));
        n.insert("summary".into(), get_or(&f, "Description", json!("")));
        n.insert("desc".into(), json!(""));
        n.insert("icon".into(), json!("theme:package-x-generic"));
        n.insert("cats".into(), json!([]));
        n.insert("shots".into(), json!([]));
        n.insert("home".into(), get_or(&f, "Homepage", json!("")));
        e = Some(n);
    }
    let e = match e {
        Some(e) => e,
        None => return Ok(err(format!("not found: {}", key))),
    };
    let mut o = e.clone();
    o.insert("installed".into(), json!(ctx.installed(&e)));
    o.insert("alts".into(), alts(&ctx, &e, as_str(e.get("key")), false));
    if as_str(e.get("src")) == "flathub" {
        let info = fp_remote_info(&e);
        let id = py_str(e.get("id").unwrap_or(&Value::Null));
        let inst = ctx.fp.get(&id).cloned();
        let (perms, worst, rating) = fp_permissions(as_str(info.get("metadata")));
        o.insert("installedVer".into(), json!(inst.as_ref().map(|i| i.ver.clone()).unwrap_or_default()));
        o.insert("scope".into(), json!(inst.as_ref().map(|i| i.inst.clone()).unwrap_or_default()));
        o.insert("remoteVer".into(), get_or(&info, "version", json!("")));
        o.insert("download".into(), get_or(&info, "download", json!("")));
        let isz = match &inst {
            None => get_or(&info, "installed", json!("")),
            Some(i) if !i.size.is_empty() => json!(i.size),
            Some(_) => get_or(&info, "installed", json!("")),
        };
        o.insert("installedSize".into(), isz);
        o.insert("runtimeName".into(), match info.get("runtime").filter(|v| truthy(v)) {
            Some(v) => v.clone(),
            None => get_or(&e, "runtime", json!("")),
        });
        o.insert("permissions".into(), Value::Array(perms));
        o.insert("sandbox".into(), json!({"level": worst, "rating": rating, "text": "Runs in a Flatpak sandbox with only the access listed here."}));
        let eol = or_str(info.get("end-of-life"));
        if !eol.is_empty() {
            o.insert("security".into(), json!({"level": "warn", "text": format!("End of life: {}", eol)}));
        } else {
            o.insert("security".into(), json!({"level": "ok", "text": format!("{}Updates come from the developer through Flathub; the runtime gets security fixes from its maintainers.", if opt_truthy(e.get("verified")) { "Verified developer. " } else { "" })}));
        }
        let upd = if inst.is_some() { pending_updates().get("apps", &id).cloned() } else { None };
        o.insert("update".into(), upd.unwrap_or(Value::Null));
        if info.is_empty() && inst.is_none() {
            o.insert("offline".into(), json!(true));
        }
    } else {
        let pkg = match e.get("pkg").filter(|v| truthy(v)) {
            Some(p) => py_str(p),
            None => py_str(e.get("id").unwrap_or(&Value::Null)),
        };
        let f = apt_show(&pkg);
        let st = ctx.status.get(&pkg).cloned();
        o.insert("pkg".into(), json!(pkg));
        o.insert("installedVer".into(), json!(st.as_ref().map(|s| s.ver.clone()).unwrap_or_default()));
        o.insert("remoteVer".into(), get_or(&f, "Version", json!("")));
        o.insert("download".into(), get_or(&f, "Download-Size", json!("")));
        let isz = get_str(&f, "Installed-Size").to_string();
        o.insert("installedSize".into(), json!(if is_digits(&isz) { human(isz.parse::<f64>().unwrap_or(0.0) * 1024.0) } else { String::new() }));
        o.insert("section".into(), get_or(&f, "Section", json!("")));
        if !opt_truthy(o.get("home")) {
            o.insert("home".into(), get_or(&f, "Homepage", json!("")));
        }
        if !opt_truthy(o.get("desc")) && opt_truthy(f.get("Description")) {
            o.insert("desc".into(), json!(format!("<p>{}</p>", html_escape(&or_str(f.get("Description"))))));
        }
        o.insert("system".into(), json!(system_set(&ctx.status).contains(&pkg)));
        let srcs = f.get("APT-Sources").map(py_str).unwrap_or_default();
        o.insert("origin".into(), json!(srcs));
        o.insert("sandbox".into(), json!({"level": 2, "rating": "Not sandboxed", "text": "Debian packages are installed system-wide and run with your full user permissions."}));
        let upd = if st.is_some() { pending_updates().get("system", &pkg).cloned() } else { None };
        o.insert("update".into(), upd.clone().unwrap_or(Value::Null));
        let mut comp = "main";
        let mut best = usize::MAX;
        for c in ["main", "contrib", "non-free", "non-free-firmware"] {
            if let Some(pos) = srcs.find(&format!("/{} ", c)) {
                if pos < best {
                    best = pos;
                    comp = c;
                }
            }
        }
        if upd.as_ref().map(|u| opt_truthy(u.get("security"))).unwrap_or(false) {
            let to = upd.as_ref().and_then(|u| u.get("to")).map(py_str).unwrap_or_default();
            o.insert("security".into(), json!({"level": "warn", "text": format!("A security update is waiting: {}. Install it in Updates.", to)}));
        } else if srcs.contains("security") {
            o.insert("security".into(), json!({"level": "ok", "text": "This version is a Debian security release."}));
        } else if comp == "main" {
            o.insert("security".into(), json!({"level": "ok", "text": "No pending security update. Debian's security team fixes vulnerabilities in main."}));
        } else {
            o.insert("security".into(), json!({"level": "info", "text": format!("From Debian {}: security support can be limited.", comp)}));
        }
        o.insert("permissions".into(), json!([]));
    }
    Ok(Value::Object(o))
}

fn app_nix(attr: &str) -> R {
    if !nix::attr_ok(attr) {
        return Ok(err("invalid package name"));
    }
    if !nixmod() || nix_exe().is_none() {
        return Ok(err("Nix support is not installed"));
    }
    let ctx = Ctx::new(true, None)?;
    let r = if nix::index_path(false).is_some() { nix::lookup(&[attr.to_string()], None).remove(attr) } else { None };
    let twin = full_entry(ctx.cat.nix(attr));
    let prof = nix_profile_now();
    let mine = prof.iter().filter(|e| as_str(e.get("attr")) == attr).last().cloned();
    if r.is_none() && twin.is_none() && mine.is_none() {
        return Ok(err(format!("not found: nix:{}", attr)));
    }
    let r = r.unwrap_or_default();
    let st = nix_status_now().as_ref().clone().unwrap_or_default();
    let mut o = match &twin {
        Some(t) => t.clone(),
        None => {
            let mut o = Obj::new();
            o.insert("key".into(), json!(format!("nix:{}", attr)));
            o.insert("src".into(), json!("nix"));
            o.insert("id".into(), json!(attr));
            o.insert("pkg".into(), json!(attr));
            o.insert("name".into(), json!(attr));
            o.insert("icon".into(), json!("theme:package-x-generic"));
            o.insert("cats".into(), json!([]));
            o.insert("shots".into(), json!([]));
            let summary = match r.get("description").filter(|v| truthy(v)) {
                Some(v) => v.clone(),
                None => mine.as_ref().map(|m| get_or(m, "description", json!(""))).unwrap_or(json!("")),
            };
            let s = or_str(Some(&summary));
            o.insert("summary".into(), summary);
            o.insert("desc".into(), json!(if s.is_empty() { String::new() } else { format!("<p>{}</p>", html_escape(&s)) }));
            o
        }
    };
    let remote_ver = match r.get("version").filter(|v| truthy(v)) {
        Some(v) => v.clone(),
        None => get_or(&o, "ver", json!("")),
    };
    let ins = [
        ("key", json!(format!("nix:{}", attr))),
        ("src", json!("nix")),
        ("pkg", json!(attr)),
        ("installed", json!(mine.is_some())),
        ("installedVer", mine.as_ref().map(|m| get_or(m, "version", json!(""))).unwrap_or(json!(""))),
        ("remoteVer", remote_ver),
        ("download", json!("")),
        ("installedSize", json!("")),
        ("repo", get_or(&st, "branch", json!(""))),
        ("permissions", json!([])),
    ];
    for (k, v) in ins {
        o.insert(k.to_string(), v);
    }
    if opt_truthy(r.get("homepage")) && !opt_truthy(o.get("home")) {
        o.insert("home".into(), r["homepage"].clone());
    }
    if opt_truthy(r.get("license")) {
        o.insert("license".into(), r["license"].clone());
    }
    if opt_truthy(r.get("main")) {
        o.insert("main".into(), r["main"].clone());
    }
    let flags = get_str(&r, "flags");
    let unfree = flags.contains('u') || opt_truthy(o.get("unfree"));
    let insecure = flags.contains('i') || opt_truthy(o.get("insecure"));
    if unfree {
        o.insert("unfree".into(), json!(true));
    }
    let upd = match &mine {
        Some(m) if opt_truthy(m.get("update")) => json!({"from": get_or(m, "version", Value::Null), "to": m["update"].clone()}),
        _ => Value::Null,
    };
    o.insert("update".into(), upd);
    o.insert("sandbox".into(), json!({"level": 2, "rating": "Not sandboxed", "text": "Nix packages go into your own Nix profile, need no administrator and do not change the system, but they run with your full user permissions."}));
    let sec = if insecure {
        json!({"level": "bad", "text": "nixpkgs marks this version as insecure (known vulnerabilities); Nix refuses to install it."})
    } else if st.get("cache") == Some(&Value::Bool(false)) {
        json!({"level": "info", "text": "There is no binary cache for RISC-V: Get builds this package from source on this computer, which can take a long time."})
    } else if unfree {
        json!({"level": "info", "text": format!("Unfree licence ({}). Get accepts it for this package.", match o.get("license").filter(|v| truthy(v)) { Some(v) => py_str(v), None => "unfree".into() })})
    } else {
        json!({"level": "ok", "text": format!("Built by the NixOS build farm from {} and downloaded from cache.nixos.org, checked against its pinned signing key.", match st.get("branch").filter(|v| truthy(v)) { Some(v) => py_str(v), None => "nixpkgs".into() })})
    };
    o.insert("security".into(), sec);
    let altv = match &twin {
        Some(t) => alts(&ctx, t, as_str(o.get("key")), false),
        None => json!([]),
    };
    o.insert("alts".into(), altv);
    Ok(Value::Object(o))
}

fn app_arch(src: &str, name: &str) -> R {
    let st = arch_now();
    if st.is_none() {
        return Ok(err("kwick-arch is not installed"));
    }
    let mut cmd: Vec<&str> = vec!["info", name];
    if src == "aur" {
        cmd.push("--aur");
    }
    cmd.push("--json");
    let d = match arch_json(&cmd, 90) {
        Some(Value::Object(o)) if !opt_truthy(o.get("error")) => o,
        Some(Value::Object(o)) => return Ok(json!({"error": get_or(&o, "error", json!("no information"))})),
        _ => return Ok(err("no information")),
    };
    let meta = match d.get("package") {
        Some(Value::Object(m)) => m.clone(),
        _ => Obj::new(),
    };
    let mut p = meta.clone();
    for (k, v) in &d {
        if k != "package" {
            p.insert(k.clone(), v.clone());
        }
    }
    let fill = |p: &mut Obj, k: &str, mk: &str, d: Value| {
        if !opt_truthy(p.get(k)) {
            let v = meta.get(mk).cloned().unwrap_or(d);
            p.insert(k.to_string(), v);
        }
    };
    if !opt_truthy(p.get("name")) {
        let v = match meta.get("Name").filter(|v| truthy(v)) {
            Some(v) => v.clone(),
            None => json!(name),
        };
        p.insert("name".into(), v);
    }
    fill(&mut p, "version", "Version", json!(""));
    fill(&mut p, "description", "Description", json!(""));
    fill(&mut p, "maintainer", "Maintainer", json!(""));
    fill(&mut p, "url", "URL", json!(""));
    if src == "aur" {
        p.insert("repo".into(), json!("aur"));
    }
    let ctx = Ctx::new(false, None)?;
    let inst = arch_installed();
    let bp = by_pkg_fn(&ctx);
    let is_inst = |n: &str| inst.iter().any(|x| x.0 == n);
    let mut o = arch_obj(&p, src == "aur", &bp, &is_inst);
    let twin = full_entry(ctx.cat.pkg(name)).unwrap_or_default();
    o.insert("desc".into(), json!(format!("<p>{}</p>", html_escape(&or_str(p.get("description"))))));
    if opt_truthy(twin.get("desc")) {
        o.insert("desc".into(), twin["desc"].clone());
    }
    o.insert("shots".into(), get_or(&twin, "shots", json!([])));
    let home = ["url", "homepage"].iter().map(|k| p.get(*k)).find(|v| v.map(truthy).unwrap_or(false)).flatten().cloned().unwrap_or_else(|| get_or(&twin, "home", json!("")));
    o.insert("home".into(), home);
    let lic = ["licenses", "license"].iter().map(|k| p.get(*k)).find(|v| v.map(truthy).unwrap_or(false)).flatten().cloned().or_else(|| meta.get("License").filter(|v| truthy(v)).cloned()).unwrap_or(json!(""));
    o.insert("license".into(), match &lic {
        Value::Array(a) => json!(a.iter().map(py_str).collect::<Vec<_>>().join(", ")),
        v => v.clone(),
    });
    o.insert("commit".into(), or_val(d.get("commit"), json!("")));
    o.insert("pkgbase".into(), or_val(d.get("pkgbase"), json!("")));
    o.insert("pinned".into(), get_or(&d, "pinned", Value::Null));
    o.insert("votes".into(), match p.get("votes") {
        Some(v) => v.clone(),
        None => get_or(&meta, "NumVotes", Value::Null),
    });
    o.insert("advisories".into(), or_val(p.get("advisories"), json!([])));
    o.insert("dev".into(), match p.get("maintainer").filter(|v| truthy(v)).or_else(|| p.get("packager").filter(|v| truthy(v))) {
        Some(v) => v.clone(),
        None => json!(""),
    });
    o.insert("installedVer".into(), inst.iter().find(|x| x.0 == name).map(|x| get_or(&x.1, "version", json!(""))).unwrap_or(json!("")));
    o.insert("remoteVer".into(), get_or(&o, "ver", json!("")));
    let dl = p.get("download_size").filter(|v| truthy(v)).or_else(|| p.get("size")).cloned().unwrap_or(Value::Null);
    o.insert("download".into(), match &dl {
        Value::Number(_) | Value::Bool(_) => json!(human_v(&dl)),
        v if truthy(v) => v.clone(),
        _ => json!(""),
    });
    let isz = p.get("installed_size").cloned().unwrap_or(Value::Null);
    o.insert("installedSize".into(), match &isz {
        Value::Number(_) | Value::Bool(_) => json!(human_v(&isz)),
        v if truthy(v) => v.clone(),
        _ => json!(""),
    });
    let mut pkgbuild = or_str(d.get("pkgbuild"));
    if pkgbuild.is_empty() {
        pkgbuild = or_str(p.get("pkgbuild"));
    }
    let scripts: Vec<Value> = match d.get("install_scripts").filter(|v| truthy(v)) {
        Some(Value::Object(m)) => m.iter().map(|(k, v)| json!({"name": k, "text": v})).collect(),
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    for sc in scripts {
        if let Value::Object(sc) = sc {
            let body = match sc.get("text").filter(|v| truthy(v)).or_else(|| sc.get("content").filter(|v| truthy(v))) {
                Some(v) => py_str(v),
                None => continue,
            };
            let nm = match sc.get("name").filter(|v| truthy(v)).or_else(|| sc.get("file").filter(|v| truthy(v))) {
                Some(v) => py_str(v),
                None => "install script".into(),
            };
            pkgbuild.push_str(&format!("\n\n==> {}\n{}", nm, body));
        }
    }
    o.insert("pkgbuild".into(), json!(pkgbuild));
    let findings = ["findings", "risk_findings"].iter().map(|k| d.get(*k)).find(|v| v.map(truthy).unwrap_or(false)).flatten().or_else(|| p.get("findings").filter(|v| truthy(v))).cloned().unwrap_or(json!([]));
    o.insert("findings".into(), findings);
    let risk = d.get("risk").filter(|v| truthy(v)).or_else(|| p.get("risk").filter(|v| truthy(v))).cloned().unwrap_or_else(|| get_or(&o, "risk", json!("")));
    o.insert("risk".into(), risk);
    let cve = d.get("cve").filter(|v| truthy(v)).or_else(|| p.get("cve").filter(|v| truthy(v))).cloned().unwrap_or(json!([]));
    o.insert("cve".into(), cve.clone());
    let sb_text = match d.get("sandbox").filter(|v| truthy(v)) {
        Some(v) => v.clone(),
        None => json!(if src == "aur" { "Built from a user-submitted PKGBUILD and installed into the Arch environment." } else { "Installed from the Arch Linux repositories into the Arch environment." }),
    };
    o.insert("sandbox".into(), json!({"level": 2, "rating": "Not sandboxed", "text": sb_text}));
    let cves: Vec<Value> = match &cve {
        Value::Array(a) => a.clone(),
        v if truthy(v) => vec![v.clone()],
        _ => Vec::new(),
    };
    if !cves.is_empty() {
        let names: Vec<String> = cves
            .iter()
            .take(6)
            .map(|c| match c {
                Value::String(s) => s.clone(),
                Value::Object(m) => match m.get("id").filter(|v| truthy(v)).or_else(|| m.get("name").filter(|v| truthy(v))) {
                    Some(v) => py_str(v),
                    None => "?".into(),
                },
                _ => "?".into(),
            })
            .collect();
        o.insert("security".into(), json!({"level": "bad", "text": format!("{} known vulnerabilit{}: {}", cves.len(), if cves.len() == 1 { "y" } else { "ies" }, names.join(", "))}));
    } else if src == "aur" {
        o.insert("security".into(), json!({"level": "warn", "text": "AUR packages are not reviewed by Arch Linux. Read the build script before installing."}));
    } else {
        o.insert("security".into(), json!({"level": "ok", "text": "No known vulnerabilities for this version."}));
    }
    o.insert("alts".into(), json!([]));
    o.insert("permissions".into(), json!([]));
    Ok(Value::Object(o))
}

fn arch_is_aur(p: &Obj) -> bool {
    p.get("repo").map(py_str).unwrap_or_default().to_lowercase() == "aur" || opt_truthy(p.get("aur"))
}

pub fn cmd_installed(_args: &[String]) -> R {
    let ctx = Ctx::new(true, None)?;
    let sysset = system_set(&ctx.status);
    let upd = pending_updates();
    let mut res: Vec<Obj> = Vec::new();
    let mut fps: Vec<(&String, &FpInst)> = ctx.fp.iter().collect();
    fps.sort_by(|a, b| a.0.cmp(b.0));
    for (appid, inf) in fps {
        let e = ctx.cat.key(&format!("flathub:{}", appid)).or_else(|| ctx.lookup(appid));
        let mut o = match e {
            Some(e) => compact(e, None),
            None => {
                let mut o = Obj::new();
                o.insert("key".into(), json!(format!("flathub:{}", appid)));
                o.insert("src".into(), json!("flathub"));
                o.insert("id".into(), json!(appid));
                o.insert("name".into(), json!(appid.rsplit('.').next().unwrap_or("")));
                o.insert("icon".into(), json!(format!("theme:{}", appid)));
                o
            }
        };
        o.insert("src".into(), json!("flathub"));
        o.insert("key".into(), json!(format!("flathub:{}", appid)));
        o.insert("installed".into(), json!(true));
        o.insert("installedVer".into(), json!(inf.ver));
        o.insert("size".into(), json!(inf.size));
        o.insert("scope".into(), json!(inf.inst));
        o.insert("update".into(), json!(upd.get("apps", appid).map(truthy).unwrap_or(false)));
        res.push(o);
    }
    let dfiles = desktop_files_now();
    let mut dl: Vec<(&String, &Vec<String>)> = dfiles.iter().collect();
    dl.sort_by(|a, b| a.0.cmp(b.0));
    let mut seen_pkgs: HashSet<(String, String)> = HashSet::new();
    let home = &cfg().home;
    for (pkg, files) in dl {
        if !ctx.status.contains_key(pkg) || ctx.cat.by_vpkg.contains_key(pkg) {
            continue;
        }
        for path in files {
            let did = basename(path).to_string();
            let mut d = read_desktop(path);
            for over in [join(&join(home, ".local/share/applications"), &did), join("/usr/local/share/applications", &did)] {
                if is_file(&over) {
                    let od = read_desktop(&over);
                    if od.as_ref().map(|x| !x.is_empty()).unwrap_or(false) {
                        d = od;
                    }
                    break;
                }
            }
            let d = match d {
                Some(d) if !d.is_empty() => d,
                _ => continue,
            };
            let g = |k: &str| d.get(k).map(|s| s.as_str());
            if g("NoDisplay") == Some("true") || g("Hidden") == Some("true") || g("Type").unwrap_or("Application") != "Application" {
                continue;
            }
            let mut e: Option<&Obj> = None;
            if let Some(list) = ctx.cat.by_id.get(&norm_id(&did)) {
                for i in list {
                    let b = ctx.cat.get(*i);
                    if as_str(b.get("src")) == "apt" {
                        e = Some(b);
                        break;
                    }
                }
            }
            let mut o = match e {
                Some(e) => compact(e, None),
                None => Obj::new(),
            };
            let name = match e.and_then(|e| e.get("name")).filter(|v| truthy(v)) {
                Some(v) => v.clone(),
                None => json!(g("Name").unwrap_or(pkg)),
            };
            let summary = match e.and_then(|e| e.get("summary")).filter(|v| truthy(v)) {
                Some(v) => v.clone(),
                None => json!(g("Comment").unwrap_or_else(|| g("GenericName").unwrap_or(""))),
            };
            let icon = match g("Icon").filter(|s| !s.is_empty()) {
                Some(ic) if !ic.starts_with('/') => json!(format!("theme:{}", ic)),
                Some(ic) => json!(format!("file://{}", ic)),
                None => e.map(|e| get_or(e, "icon", json!(""))).unwrap_or(json!("")),
            };
            o.insert("key".into(), match e {
                Some(e) => get_or(e, "key", Value::Null),
                None => json!(format!("apt:{}", pkg)),
            });
            o.insert("src".into(), json!("apt"));
            o.insert("id".into(), e.and_then(|e| e.get("id").cloned()).unwrap_or(json!(pkg)));
            o.insert("pkg".into(), json!(pkg));
            o.insert("name".into(), name.clone());
            o.insert("summary".into(), summary);
            o.insert("icon".into(), icon);
            o.insert("desktop".into(), json!(did));
            let st = &ctx.status[pkg];
            o.insert("installed".into(), json!(true));
            o.insert("installedVer".into(), json!(st.ver));
            o.insert("size".into(), json!(human(st.size as f64)));
            o.insert("system".into(), json!(sysset.contains(pkg)));
            o.insert("update".into(), json!(upd.get("system", pkg).map(truthy).unwrap_or(false)));
            let sk = (pkg.clone(), dumps(&name));
            if seen_pkgs.contains(&sk) {
                continue;
            }
            seen_pkgs.insert(sk);
            res.push(o);
        }
    }
    let mut vp: Vec<(&String, &usize)> = ctx.cat.by_vpkg.iter().collect();
    vp.sort_by(|a, b| a.0.cmp(b.0));
    for (pkg, i) in vp {
        if let Some(st) = ctx.status.get(pkg) {
            let mut ex = Obj::new();
            ex.insert("installed".into(), json!(true));
            ex.insert("installedVer".into(), json!(st.ver));
            ex.insert("size".into(), json!(human(st.size as f64)));
            ex.insert("update".into(), json!(upd.get("system", pkg).map(truthy).unwrap_or(false)));
            res.push(compact(ctx.cat.get(*i), Some(ex)));
        }
    }
    let ar = arch_now();
    if ar.as_ref().as_ref().map(|a| opt_truthy(a.get("enabled"))).unwrap_or(false) {
        let mut inst = arch_installed();
        inst.sort_by(|a, b| a.0.cmp(&b.0));
        let bp = by_pkg_fn(&ctx);
        for (name, p) in &inst {
            let is_inst = |n: &str| n == name;
            let mut o = arch_obj(p, arch_is_aur(p), &bp, &is_inst);
            o.insert("installed".into(), json!(true));
            o.insert("installedVer".into(), json!(or_str(p.get("version"))));
            res.push(o);
        }
    }
    for e in nix_profile_now().iter() {
        let attr = or_str(e.get("attr"));
        let mut o = match ctx.cat.nix(&attr) {
            Some(t) => compact(t, None),
            None => {
                let mut o = Obj::new();
                o.insert("key".into(), json!(format!("nix:{}", attr)));
                o.insert("src".into(), json!("nix"));
                o.insert("id".into(), json!(attr));
                o.insert("pkg".into(), json!(attr));
                o.insert("name".into(), json!(attr));
                o.insert("summary".into(), get_or(e, "description", json!("")));
                o.insert("icon".into(), json!("theme:package-x-generic"));
                o
            }
        };
        o.insert("key".into(), json!(format!("nix:{}", attr)));
        o.insert("src".into(), json!("nix"));
        o.insert("pkg".into(), json!(attr));
        o.insert("installed".into(), json!(true));
        o.insert("installedVer".into(), get_or(e, "version", json!("")));
        o.insert("update".into(), json!(opt_truthy(e.get("update"))));
        res.push(o);
    }
    for a in agents_vec() {
        if opt_truthy(a.get("installed")) {
            let mut ex = Obj::new();
            ex.insert("installed".into(), json!(true));
            res.push(compact(&a, Some(ex)));
        }
    }
    for m in models_now().iter() {
        if opt_truthy(m.get("installed")) {
            let mut ex = Obj::new();
            ex.insert("installed".into(), json!(true));
            res.push(compact(m, Some(ex)));
        }
    }
    res.sort_by_cached_key(|o| or_str(o.get("name")).to_lowercase());
    Ok(json!({"items": res}))
}

pub fn update_status() -> Arc<(i32, String)> {
    if !exists("/usr/sbin/kwick-update") {
        return Arc::new((1, String::new()));
    }
    let u = cfg().update.clone();
    let mut files = vec![u.clone()];
    for n in ["updates", "state", "job", "progress", "result"] {
        files.push(join(&u, n));
    }
    files.push("/etc/kwick-release".into());
    files.push("/etc/kwick/update.conf".into());
    warm(
        "updstatus",
        move || {
            let refs: Vec<Option<&str>> = files.iter().map(|s| Some(s.as_str())).collect();
            stamp_key(&stamp(&refs))
        },
        Some(5.0),
        || {
            let r = run(&["/usr/sbin/kwick-update", "status", "--json"], 20, None);
            (r.rc, r.out)
        },
    )
}

pub fn cmd_updates(_args: &[String]) -> R {
    let ctx = Ctx::new(true, None)?;
    let upd = pending_updates();
    let us = update_status();
    let st: Obj = if us.0 == 0 {
        match serde_json::from_str::<Value>(&us.1) {
            Ok(Value::Object(o)) => o,
            _ => Obj::new(),
        }
    } else {
        Obj::new()
    };
    let mut apps: Vec<Obj> = Vec::new();
    let mut system: Vec<Value> = Vec::new();
    let mut dfiles: Option<Arc<HashMap<String, Vec<String>>>> = None;
    for k in &upd.order {
        let (kind, name) = (k.0.as_str(), k.1.as_str());
        let u = upd.map[k].as_object().cloned().unwrap_or_default();
        let g = |f: &str| u.get(f).cloned().unwrap_or(Value::Null);
        if kind == "apps" {
            if !ctx.fp.contains_key(name) {
                continue;
            }
            let e = ctx.cat.key(&format!("flathub:{}", name)).or_else(|| ctx.lookup(name));
            let mut o = match e {
                Some(e) => compact(e, None),
                None => {
                    let mut o = Obj::new();
                    o.insert("key".into(), json!(format!("flathub:{}", name)));
                    o.insert("src".into(), json!("flathub"));
                    o.insert("id".into(), json!(name));
                    o.insert("name".into(), or_val(u.get("summary"), json!(name)));
                    o.insert("icon".into(), json!(format!("theme:{}", name)));
                    o
                }
            };
            o.insert("key".into(), json!(format!("flathub:{}", name)));
            o.insert("src".into(), json!("flathub"));
            o.insert("id".into(), json!(name));
            o.insert("from".into(), g("from"));
            o.insert("to".into(), g("to"));
            o.insert("size".into(), g("size"));
            o.insert("security".into(), g("security"));
            o.insert("notes".into(), e.map(|e| get_or(e, "notes", json!(""))).unwrap_or(json!("")));
            apps.push(o);
            continue;
        }
        let item = json!({"name": name, "from": g("from"), "to": g("to"), "size": g("size"), "security": g("security"), "summary": g("summary")});
        if let Some(v) = ctx.cat.vpkg(name) {
            if ctx.status.contains_key(name) {
                let mut o = compact(v, None);
                o.insert("key".into(), get_or(v, "key", Value::Null));
                o.insert("src".into(), json!("vendor"));
                o.insert("pkg".into(), json!(name));
                o.insert("from".into(), g("from"));
                o.insert("to".into(), g("to"));
                o.insert("size".into(), g("size"));
                o.insert("security".into(), g("security"));
                o.insert("notes".into(), json!(""));
                apps.push(o);
                system.push(item);
                continue;
            }
        }
        let mut e: Option<Obj> = ctx.cat.pkg(name).cloned();
        if e.is_none() {
            if dfiles.is_none() {
                dfiles = Some(desktop_files_now());
            }
            if let Some(df) = &dfiles {
                for path in df.get(name).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if let Some(d) = read_desktop(path) {
                        if !d.is_empty() && d.get("NoDisplay").map(|s| s.as_str()) != Some("true") && d.get("Name").map(|s| !s.is_empty()).unwrap_or(false) {
                            let icon = match d.get("Icon").filter(|s| !s.is_empty()) {
                                Some(i) => format!("theme:{}", i),
                                None => String::new(),
                            };
                            let mut n = Obj::new();
                            n.insert("key".into(), json!(format!("apt:{}", name)));
                            n.insert("src".into(), json!("apt"));
                            n.insert("id".into(), json!(name));
                            n.insert("pkg".into(), json!(name));
                            n.insert("name".into(), json!(d["Name"]));
                            n.insert("icon".into(), json!(icon));
                            e = Some(n);
                            break;
                        }
                    }
                }
            }
        }
        if let Some(e) = &e {
            if ctx.status.contains_key(name) {
                let mut o = compact(e, None);
                o.insert("key".into(), get_or(e, "key", Value::Null));
                o.insert("src".into(), json!("apt"));
                o.insert("pkg".into(), json!(name));
                o.insert("from".into(), g("from"));
                o.insert("to".into(), g("to"));
                o.insert("size".into(), g("size"));
                o.insert("security".into(), g("security"));
                o.insert("notes".into(), get_or(e, "notes", json!("")));
                apps.push(o);
            }
        }
        system.push(item);
    }
    let mut arch: Vec<Value> = Vec::new();
    let ar = arch_now();
    if ar.as_ref().as_ref().map(|a| opt_truthy(a.get("enabled"))).unwrap_or(false) {
        let d = arch_json(&["upgrade", "--check", "--json"], 120);
        let bp = by_pkg_fn(&ctx);
        for p in arch_list(&d) {
            let p = match p.as_object() {
                Some(p) => p.clone(),
                None => continue,
            };
            let name = arch_name(&p);
            if name.is_empty() {
                continue;
            }
            let is_inst = |n: &str| n == name;
            let mut o = arch_obj(&p, arch_is_aur(&p), &bp, &is_inst);
            let pick = |ks: &[&str]| -> String {
                for k in ks {
                    if let Some(v) = p.get(*k).filter(|v| truthy(v)) {
                        return py_str(v);
                    }
                }
                String::new()
            };
            o.insert("from".into(), json!(pick(&["from", "old", "current", "installed"])));
            o.insert("to".into(), json!(pick(&["to", "new", "version"])));
            o.insert("security".into(), json!(opt_truthy(p.get("security"))));
            o.insert("blocked".into(), json!(opt_truthy(p.get("blocked"))));
            o.insert("cve".into(), or_val(p.get("cve"), json!([])));
            arch.push(Value::Object(o));
        }
        if let Some(Value::Object(dd)) = &d {
            if let Some(Value::Array(au)) = dd.get("aur_updates") {
                for p in au {
                    let p = match p.as_object() {
                        Some(p) => p,
                        None => continue,
                    };
                    let name = match p.get("name").filter(|v| truthy(v)) {
                        Some(n) => py_str(n),
                        None => continue,
                    };
                    let is_inst = |n: &str| n == name;
                    let mut o = arch_obj(p, true, &bp, &is_inst);
                    o.insert("from".into(), json!(or_str(p.get("from"))));
                    o.insert("to".into(), json!(or_str(p.get("to"))));
                    o.insert("needsReview".into(), json!(true));
                    o.insert("installed".into(), json!(false));
                    arch.push(Value::Object(o));
                }
            }
        }
    }
    let mut nixu: Vec<Obj> = Vec::new();
    for e in nix_profile_now().iter() {
        if !opt_truthy(e.get("update")) {
            continue;
        }
        let attr = or_str(e.get("attr"));
        let mut o = match ctx.cat.nix(&attr) {
            Some(t) => compact(t, None),
            None => {
                let mut o = Obj::new();
                o.insert("key".into(), json!(format!("nix:{}", attr)));
                o.insert("src".into(), json!("nix"));
                o.insert("id".into(), json!(attr));
                o.insert("pkg".into(), json!(attr));
                o.insert("name".into(), json!(attr));
                o.insert("summary".into(), get_or(e, "description", json!("")));
                o.insert("icon".into(), json!("theme:package-x-generic"));
                o
            }
        };
        o.insert("key".into(), json!(format!("nix:{}", attr)));
        o.insert("src".into(), json!("nix"));
        o.insert("pkg".into(), json!(attr));
        o.insert("installed".into(), json!(true));
        o.insert("from".into(), get_or(e, "version", json!("")));
        o.insert("to".into(), e["update"].clone());
        o.insert("security".into(), json!(false));
        nixu.push(o);
    }
    nixu.sort_by_cached_key(|o| or_str(o.get("name")).to_lowercase());
    apps.sort_by_cached_key(|o| (if opt_truthy(o.get("security")) { 0 } else { 1 }, or_str(o.get("name")).to_lowercase()));
    Ok(json!({
        "apps": apps,
        "system": system,
        "arch": arch,
        "nix": nixu,
        "checked": get_or(&st, "checked", json!(0)),
        "job": get_or(&st, "job", Value::Null),
        "release_available": get_or(&st, "release_available", Value::Null),
        "release_latest": get_or(&st, "release_latest", Value::Null),
        "error": get_or(&st, "error", json!("")),
        "available": !st.is_empty(),
    }))
}

fn lstrip_dash_digit(s: &str) -> bool {
    is_digits(s.trim_start_matches('-'))
}

fn py_int_str(s: &str) -> Option<i64> {
    let t = s.strip_prefix('-');
    match t {
        Some(r) if is_digits(r) => r.parse::<i64>().ok().map(|x| -x),
        None if is_digits(s) => s.parse::<i64>().ok(),
        _ => None,
    }
}

pub fn read_job(d: &str) -> Obj {
    let mut res = Obj::new();
    res.insert("running".into(), json!(false));
    if let Ok(t) = read_text(&join(d, "job")) {
        let p = split_ws(&t);
        if !p.is_empty() && is_dir(&format!("/proc/{}", p[0])) {
            res = Obj::new();
            res.insert("running".into(), json!(true));
            res.insert("kind".into(), json!(p.get(1).copied().unwrap_or("")));
            res.insert("target".into(), json!(p.get(2).copied().unwrap_or("")));
            res.insert("since".into(), json!(if p.len() > 3 && is_digits(p[3]) { p[3].parse::<i64>().unwrap_or(0) } else { 0 }));
            match read_text(&join(d, "progress")) {
                Ok(pt) => {
                    let pt = strip(&pt).to_string();
                    let (pct, msg) = match pt.split_once('\t') {
                        Some((a, b)) => (a.to_string(), b.to_string()),
                        None => (pt.clone(), String::new()),
                    };
                    res.insert("progress".into(), json!(if lstrip_dash_digit(&pct) { py_int_str(&pct).unwrap_or(-1) } else { -1 }));
                    res.insert("message".into(), json!(msg));
                }
                Err(_) => {
                    res.insert("progress".into(), json!(-1));
                }
            }
        }
    }
    if let Ok(t) = read_text(&join(d, "result")) {
        let t = strip(&t).to_string();
        let r: Vec<&str> = t.splitn(5, ' ').collect();
        if r.len() >= 4 {
            res.insert(
                "result".into(),
                json!({
                    "kind": r[0],
                    "rc": if lstrip_dash_digit(r[1]) { py_int_str(r[1]).unwrap_or(1) } else { 1 },
                    "time": if is_digits(r[2]) { r[2].parse::<i64>().unwrap_or(0) } else { 0 },
                    "target": r[3],
                    "message": if r.len() > 4 { r[4] } else { "" },
                }),
            );
        }
    }
    res
}

pub fn cmd_job(_args: &[String]) -> R {
    let a = read_job(&cfg().state);
    let b = read_job(&join(&cfg().cache, "job"));
    let running = |x: &Obj| x.get("running") == Some(&Value::Bool(true));
    let mut res = if running(&b) { b.clone() } else { a.clone() };
    let ra = a.get("result").cloned();
    let rb = b.get("result").cloned();
    if ra.is_some() || rb.is_some() {
        let mut best: Option<Value> = None;
        for r in [ra, rb].into_iter().flatten() {
            let t = r.get("time").and_then(|v| v.as_i64()).unwrap_or(0);
            if best.as_ref().map(|b| t > b.get("time").and_then(|v| v.as_i64()).unwrap_or(0)).unwrap_or(true) {
                best = Some(r);
            }
        }
        if let Some(b) = best {
            res.insert("result".into(), b);
        }
    }
    let u = read_job(&cfg().update);
    if running(&u) {
        res.insert("update".into(), json!({"running": true, "progress": get_or(&u, "progress", json!(-1)), "message": get_or(&u, "message", json!("")), "kind": get_or(&u, "kind", json!(""))}));
    }
    Ok(Value::Object(res))
}

pub fn cmd_state(_args: &[String]) -> R {
    let dp = join(&cfg().dpkg, "status");
    let up = join(&cfg().update, "updates");
    let man = index::nix_manifest();
    let parts = [stamp_repr(&stamp(&[Some(&dp)])), stamp_repr(&fp_stamp()), stamp_repr(&stamp(&[man.as_deref()])), stamp_repr(&stamp(&[Some(&cfg().vendor_sources)])), stamp_repr(&stamp(&[Some(&up)]))];
    let repr = format!("({})", parts.join(", "));
    Ok(json!({"stamp": &sha1_hex(repr.as_bytes())[..16]}))
}

pub fn cmd_index(args: &[String]) -> R {
    index::index(args.iter().any(|a| a == "--rebuild"), true, true)?;
    Ok(json!({"ok": true}))
}

pub fn cmd_refresh(args: &[String]) -> R {
    let mut r = pkgs::refresh_dep11(args.iter().any(|a| a == "--force"))?;
    if nixmod() && nix_on() {
        let p = nix::index_path(false);
        let stale = match &p {
            None => true,
            Some(p) => now() - nix::load_meta(p).get("built").and_then(|v| v.as_f64()).filter(|x| *x != 0.0).unwrap_or(0.0) > 7.0 * 86400.0,
        };
        if stale {
            let v = match nix::build(false, Some(pkgs::REFRESH_AGE as i64), None) {
                Ok(v) => v,
                Err(e) => json!({"ok": false, "error": e}),
            };
            r.insert("nix".into(), v);
        }
    }
    let meta_p = format!("{}.meta", cfg().index);
    let before = load_json(&meta_p).and_then(|m| m.get("built").cloned()).filter(|v| truthy(v)).unwrap_or(json!(0));
    index::index(args.iter().any(|a| a == "--rebuild"), true, true)?;
    let meta = match load_json(&meta_p) {
        Some(Value::Object(o)) => o,
        _ => Obj::new(),
    };
    r.insert("count".into(), get_or(&meta, "count", json!(0)));
    r.insert("rebuilt".into(), json!(get_or(&meta, "built", json!(0)) != before));
    Ok(Value::Object(r))
}

fn appstream_stale() -> Vec<String> {
    let r = run(&["flatpak", "remotes", "--columns=name"], 30, None);
    if r.rc != 0 {
        return Vec::new();
    }
    let a = fp_arch();
    let mut names: Vec<String> = splitlines(&r.out).iter().map(|l| strip(l).to_string()).filter(|l| !l.is_empty()).collect::<HashSet<_>>().into_iter().collect();
    names.sort();
    let mut stale = Vec::new();
    let nowt = now();
    for rm in names {
        let mut t: f64 = 0.0;
        for base in ["/var/lib/flatpak/appstream".to_string(), join(&cfg().home, ".local/share/flatpak/appstream")] {
            for name in [".timestamp", "active/appstream.xml.gz"] {
                let f = join(&join(&join(&base, &rm), &a), name);
                if exists(&f) {
                    t = t.max(mtime_py(&f).unwrap_or(0.0));
                }
            }
        }
        if nowt - t > pkgs::REFRESH_AGE {
            stale.push(rm);
        }
    }
    stale
}

pub fn cmd_appstream(args: &[String]) -> R {
    if which("flatpak").is_none() {
        return Ok(json!({"updated": false, "stale": []}));
    }
    let stale = appstream_stale();
    if args.iter().any(|a| a == "--check") || stale.is_empty() {
        return Ok(json!({"updated": false, "stale": stale}));
    }
    makedirs(&cfg().cache).map_err(|e| format!("OSError: {}", e))?;
    let lp = join(&cfg().cache, ".appstream.lock");
    let lock = std::fs::File::create(&lp).map_err(|e| format!("OSError: {}", os_error_text(&e, &lp)))?;
    if lock.try_lock().is_err() {
        let _ = lock.lock();
        drop(lock);
        return Ok(json!({"updated": true, "stale": appstream_stale()}));
    }
    let mut ok = true;
    for r in &stale {
        let res = run(&["flatpak", "update", "--appstream", "--noninteractive", r], 900, None);
        ok = ok && res.rc == 0;
    }
    let ir = index::index(false, true, true);
    let _ = lock.unlock();
    ir?;
    Ok(json!({"updated": ok, "stale": appstream_stale()}))
}

pub fn cmd_appearance(_args: &[String]) -> R {
    let cfgd = join(&env_nonempty_or("XDG_CONFIG_HOME", &join(&cfg().home, ".config")), "kwick");
    let rd = |n: &str, d: &str| -> String {
        let p = join(&cfgd, n);
        let v = if is_file(&p) { read_text(&p).map(|t| strip(&t).to_string()).unwrap_or_default() } else { String::new() };
        if v.is_empty() {
            d.to_string()
        } else {
            v
        }
    };
    let mut accent = String::new();
    let mut accent_text = Value::String(String::new());
    let mut fill = Value::String(String::new());
    let mut sidebar = Value::String(String::new());
    let de = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    let appearance_env = std::env::var("KWICK_STORE_APPEARANCE").ok().filter(|s| !s.is_empty());
    let light = appearance_env.clone().unwrap_or_else(|| rd("appearance", "dark")) == "light";
    let mut accent_v: Option<Value> = None;
    if which("kwick-layout").is_some() {
        let r = run(&["kwick-layout", "colors", "--json"], 5, None);
        let c = if r.rc == 0 {
            match serde_json::from_str::<Value>(&r.out) {
                Ok(Value::Object(o)) => o,
                _ => Obj::new(),
            }
        } else {
            Obj::new()
        };
        let s = match c.get(if light { "light" } else { "dark" }) {
            Some(Value::Object(o)) if !o.is_empty() => o.clone(),
            _ => Obj::new(),
        };
        accent_v = Some(get_or(&s, "accent", json!("")));
        accent_text = get_or(&s, "text", json!(""));
        fill = get_or(&s, "fill", json!(""));
        if is_file(&join(&cfgd, "sidebar")) || c.get("layout").and_then(|v| v.as_str()) == Some("macos") {
            sidebar = get_or(&c, "sidebar", json!(""));
        }
    }
    let has_accent = accent_v.as_ref().map(truthy).unwrap_or(false);
    if !has_accent && de.contains("gnome") && which("gsettings").is_some() {
        let r = run(&["gsettings", "get", "org.gnome.desktop.interface", "accent-color"], 5, None);
        accent = match strip(&r.out) {
            "'blue'" => "#0a84ff",
            "'purple'" => "#bf5af2",
            "'pink'" => "#ff375f",
            "'red'" => "#ff453a",
            "'orange'" => "#ff9f0a",
            "'yellow'" => "#ffd60a",
            "'green'" => "#30d158",
            "'slate'" => "#98989d",
            "'teal'" => "#30b0c7",
            _ => "",
        }
        .to_string();
        accent_v = Some(json!(accent));
    } else if !has_accent && which("kreadconfig6").is_some() {
        let r = run(&["kreadconfig6", "--file", "kdeglobals", "--group", "General", "--key", "AccentColor"], 5, None);
        let so = strip(&r.out).to_string();
        let p: Vec<&str> = so.split(',').collect();
        if p.len() >= 3 && p[..3].iter().all(|x| is_digits(strip(x))) {
            let n: Vec<i64> = p[..3].iter().map(|x| strip(x).parse::<i64>().unwrap_or(0)).collect();
            accent = format!("#{:02x}{:02x}{:02x}", n[0], n[1], n[2]);
            accent_v = Some(json!(accent));
        }
    }
    let tiling = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").map(|s| !s.is_empty()).unwrap_or(false) || std::env::var("SWAYSOCK").map(|s| !s.is_empty()).unwrap_or(false);
    let layout = std::env::var("KWICK_STORE_LAYOUT").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| rd("layout", "macos"));
    let appearance = appearance_env.unwrap_or_else(|| rd("appearance", "dark"));
    Ok(json!({
        "layout": layout,
        "appearance": appearance,
        "accent": accent_v.unwrap_or(json!(accent)),
        "accentText": accent_text,
        "fill": fill,
        "sidebar": sidebar,
        "desktop": if tiling { "tiling" } else if de.contains("gnome") { "gnome" } else { "kde" },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flatpak_permissions() {
        let meta = "[Application]\nname=x\n\n[Context]\nshared=network;ipc;\nsockets=wayland;fallback-x11;pulseaudio;\nfilesystems=xdg-download;~/Games:ro;!home;\n\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n";
        let (perms, worst, rating) = fp_permissions(meta);
        let ids: Vec<&str> = perms.iter().map(|p| p["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["network", "files", "display", "audio", "escape"]);
        assert_eq!(perms[1]["detail"], json!("Can use: Games, download"));
        assert_eq!((worst, rating), (2, "Weak sandbox"));
        let (perms, worst, rating) = fp_permissions("");
        assert_eq!(perms.len(), 2);
        assert_eq!((worst, rating), (0, "Sandboxed"));
        let (_, worst, _) = fp_permissions("[Context]\nfilesystems=home;\nsockets=x11;\n");
        assert_eq!(worst, 2);
    }

    #[test]
    fn remote_names() {
        assert!(fp_remote_ok("flathub"));
        assert!(fp_remote_ok("flathub-beta"));
        assert!(!fp_remote_ok("../etc"));
        assert!(!fp_remote_ok(""));
        assert!(!fp_remote_ok("-x"));
        assert!(vendor_app_ok("tailscale"));
        assert!(!vendor_app_ok("Chrome"));
        assert!(!vendor_app_ok("a;b"));
    }

    #[test]
    fn keyfile_sections() {
        let kf = parse_keyfile("[A]\nx = 1\n[B]\ny=2\nx=3\n[A]\nx=4\nstray\n");
        assert_eq!(kf["A"], vec![("x".to_string(), "4".to_string())]);
        assert_eq!(kf["B"].len(), 2);
    }
}
