use crate::ctx::{agents_now, compact, models_now};
use crate::index::which;
use crate::state::cfg;
use crate::util::*;
use serde_json::{json, Value};
use std::collections::HashMap;

pub fn agents_list() -> Option<Vec<Obj>> {
    let exe = which("kwick-agents")?;
    let mut res = Vec::new();
    let r = run(&[&exe, "list", "--json"], 20, None);
    let mut data: Option<Value> = None;
    if r.rc == 0 {
        data = serde_json::from_str(&r.out).ok();
    }
    if let Some(Value::Object(d)) = &data {
        let pick = ["modules", "agents", "items"].iter().map(|k| d.get(*k)).find(|v| v.map(truthy).unwrap_or(false)).flatten().cloned();
        data = Some(pick.unwrap_or(Value::Null));
    }
    if let Some(Value::Array(list)) = &data {
        if list.first().map(|x| x.is_object()).unwrap_or(false) {
            for a in list {
                let a = match a.as_object() {
                    Some(o) => o,
                    None => continue,
                };
                let mid = ["id", "name", "module"].iter().map(|k| a.get(*k)).find(|v| v.map(truthy).unwrap_or(false)).flatten();
                let mid = match mid {
                    Some(m) => py_str(m),
                    None => continue,
                };
                let st = ["state", "status"].iter().map(|k| a.get(*k)).find(|v| v.map(truthy).unwrap_or(false)).flatten().cloned().unwrap_or_else(|| json!(if opt_truthy(a.get("installed")) { "yes" } else { "no" }));
                let sl = py_str(&st).to_lowercase();
                let st = match sl.as_str() {
                    "installed" | "true" => "yes".to_string(),
                    "unavailable" => "na".to_string(),
                    "false" => "no".to_string(),
                    _ => sl,
                };
                let title = or_str(a.get("title")).to_string();
                let title = if title.is_empty() { or_str(a.get("display_name")) } else { title };
                let desc = or_str(a.get("description"));
                let desc = if desc.is_empty() { or_str(a.get("desc")) } else { desc };
                let note = or_str(a.get("note"));
                let note = if note.is_empty() { or_str(a.get("why")) } else { note };
                res.push(agent_obj(&mid, &title, &desc, &st, &note, a));
            }
            return Some(res);
        }
    }
    let r = run(&[&exe, "status", "--machine"], 20, None);
    if r.rc != 0 && strip(&r.out).is_empty() {
        return Some(res);
    }
    let empty = Obj::new();
    for l in splitlines(&r.out) {
        let p: Vec<&str> = l.split('|').collect();
        if p.len() >= 3 && !p[0].is_empty() {
            res.push(agent_obj(p[0], "", p[2], p[1], if p.len() > 3 { p[3] } else { "" }, &empty));
        }
    }
    Some(res)
}

pub fn agent_obj(mid: &str, title: &str, desc: &str, state: &str, note: &str, extra: &Obj) -> Obj {
    let name = if !title.is_empty() { title.to_string() } else { mid.split(['-', '_']).map(capitalize).collect::<Vec<_>>().join(" ") };
    let long = or_str(extra.get("long_description"));
    let body = if !long.is_empty() { long } else { desc.to_string() };
    let pick = |a: &str, b: &str| -> Value {
        match extra.get(a) {
            Some(v) if truthy(v) => v.clone(),
            _ => match extra.get(b) {
                Some(v) if truthy(v) => v.clone(),
                _ => json!(""),
            },
        }
    };
    let mut o = Obj::new();
    o.insert("key".into(), json!(format!("agent:{}", mid)));
    o.insert("src".into(), json!("agent"));
    o.insert("id".into(), json!(mid));
    o.insert("name".into(), json!(name));
    o.insert("summary".into(), json!(desc));
    o.insert("desc".into(), json!(if body.is_empty() { String::new() } else { format!("<p>{}</p>", html_escape(&body)) }));
    o.insert("icon".into(), or_val(extra.get("icon"), json!(format!("file://{}", join(&join(&cfg().data, "icons"), "agent.svg")))));
    o.insert("cats".into(), json!(["AI"]));
    o.insert("dev".into(), pick("vendor", "developer"));
    o.insert("ver".into(), json!(or_str(extra.get("version"))));
    o.insert("home".into(), pick("homepage", "url"));
    o.insert("installed".into(), json!(state == "yes"));
    o.insert("available".into(), json!(state != "na"));
    o.insert("note".into(), json!(note));
    o.insert("kind".into(), or_val(extra.get("kind"), json!("agent")));
    o.insert("shots".into(), json!([]));
    o
}

pub fn inference_json(args: &[&str]) -> Option<Obj> {
    let exe = which("kwick-agents")?;
    let mut cmd: Vec<&str> = vec![&exe, "inference"];
    cmd.extend_from_slice(args);
    cmd.push("--json");
    let r = run(&cmd, 30, None);
    match serde_json::from_str::<Value>(&r.out) {
        Ok(Value::Object(o)) => Some(o),
        _ => None,
    }
}

fn model_id_ok(s: &str) -> bool {
    let s = dollar(s);
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "._:/-".contains(c))
}

fn license_name(l: &str) -> Option<&'static str> {
    Some(match l {
        "apache-2.0" => "Apache 2.0",
        "mit" => "MIT",
        "bsd-3-clause" => "BSD 3-Clause",
        "cc-by-4.0" => "CC BY 4.0",
        "gemma" => "Gemma terms",
        "llama3.3" => "Llama 3.3 licence",
        "llama3.1" => "Llama 3.1 licence",
        "other" => "Custom licence",
        _ => return None,
    })
}

fn fit_title(v: &str) -> &'static str {
    match v {
        "gpu" => "Fits your GPU",
        "moe-offload" | "cpu-split" => "Needs RAM offload",
        "cpu" => "Runs on the CPU",
        "no" => "Does not fit this computer",
        _ => "",
    }
}

pub fn model_obj(m: &Obj) -> Option<Obj> {
    let mid = or_str(m.get("id"));
    if !model_id_ok(&mid) {
        return None;
    }
    let fit = match m.get("fit") {
        Some(Value::Object(o)) => o.clone(),
        _ => Obj::new(),
    };
    let mut verdict = or_str(fit.get("verdict"));
    let need = int_or0(fit.get("need_mb"));
    let budget = int_or0(fit.get("budget_mb"));
    if (verdict == "gpu" || verdict == "cpu") && budget > 0 && need > budget {
        verdict = "no".into();
    }
    let size = int_or0(m.get("size"));
    let mut note = fit_title(&verdict).to_string();
    if !note.is_empty() && need != 0 {
        note.push_str(&format!(": needs {:.1} GB, {:.1} GB available", need as f64 / 1024.0, budget as f64 / 1024.0));
    }
    let lic_raw = or_str(m.get("license"));
    let mut lic = license_name(&lic_raw.to_lowercase()).map(|s| s.to_string()).unwrap_or(lic_raw.clone());
    if m.get("commercial_ok") == Some(&Value::Bool(false)) {
        lic.push_str(", no commercial use");
    }
    let quant = or_str(m.get("quant"));
    let parts: Vec<String> = [quant.clone(), if size != 0 { gib(size as f64) } else { String::new() }, lic].into_iter().filter(|x| !x.is_empty()).collect();
    let dl = match m.get("download") {
        Some(Value::Object(o)) => Some(o.clone()),
        _ => None,
    };
    let partial = int_or0(m.get("partial_bytes"));
    if dl.as_ref().map(|d| !d.is_empty() && d.get("state").and_then(|v| v.as_str()) == Some("failed")).unwrap_or(false) {
        let d = dl.unwrap_or_default();
        note = strip(&format!("Download failed: {}", or_str(d.get("error")))).to_string();
    } else if partial != 0 && !opt_truthy(m.get("installed")) {
        note = format!("{}{} already downloaded; Get resumes it", if note.is_empty() { String::new() } else { format!("{}. ", note) }, gib(partial as f64));
    }
    let desc_src = or_str(m.get("description"));
    let desc_src = if desc_src.is_empty() {
        let mut p = parts.clone();
        if !note.is_empty() {
            p.push(note.clone());
        }
        p.join("  \u{b7}  ")
    } else {
        desc_src
    };
    let mut o = Obj::new();
    o.insert("key".into(), json!(format!("model:{}", mid)));
    o.insert("src".into(), json!("model"));
    o.insert("id".into(), json!(mid));
    o.insert("name".into(), or_val(m.get("title"), json!(mid)));
    o.insert("summary".into(), json!(parts.join("  \u{b7}  ")));
    o.insert("desc".into(), json!(format!("<p>{}</p>", html_escape(&desc_src))));
    o.insert("icon".into(), json!(format!("file://{}", join(&join(&cfg().data, "icons"), "agent.svg"))));
    o.insert("cats".into(), json!(["AI"]));
    o.insert("dev".into(), or_val(m.get("repo"), json!("")));
    o.insert("ver".into(), or_val(m.get("quant"), json!("")));
    o.insert("home".into(), or_val(m.get("license_url"), json!("")));
    o.insert("installed".into(), json!(opt_truthy(m.get("installed"))));
    o.insert("available".into(), json!(verdict != "no"));
    o.insert("note".into(), json!(note));
    o.insert("kind".into(), json!("model"));
    o.insert("download".into(), json!(if size != 0 { gib(size as f64) } else { String::new() }));
    o.insert("shots".into(), json!([]));
    Some(o)
}

pub fn local_models_list() -> Vec<Obj> {
    let d = inference_json(&["models"]);
    let mut res = Vec::new();
    if let Some(d) = d {
        if let Some(Value::Array(ms)) = d.get("models") {
            for m in ms {
                if let Some(o) = m.as_object() {
                    if let Some(x) = model_obj(o) {
                        res.push(x);
                    }
                }
            }
        }
    }
    res
}

pub fn local_ai_items(ag: Option<&[Obj]>) -> Vec<Obj> {
    let owned;
    let ag: &[Obj] = match ag {
        Some(a) => a,
        None => {
            owned = agents_now();
            owned.as_ref().as_deref().unwrap_or(&[])
        }
    };
    let mut res: Vec<Obj> = ag.iter().filter(|a| as_str(a.get("kind")) == "local-models").map(|a| compact(a, None)).collect();
    res.extend(models_now().iter().map(|m| compact(m, None)));
    res
}

pub fn arch_exe() -> Option<String> {
    which("kwick-arch")
}

pub fn arch_status() -> Option<Obj> {
    let exe = arch_exe()?;
    let r = run(&[&exe, "status", "--json"], 20, None);
    let d = match serde_json::from_str::<Value>(&r.out) {
        Ok(Value::Object(o)) => o,
        _ => Obj::new(),
    };
    let en = match d.get("enabled") {
        None | Some(Value::Null) => matches!(d.get("state").and_then(|v| v.as_str()), Some("enabled") | Some("on") | Some("ready")),
        Some(v) => truthy(v),
    };
    let supported = d.get("supported") != Some(&Value::Bool(false)) && r.rc != 7;
    let mut detail = Obj::new();
    for k in ["version", "packages", "disk_bytes", "last_check"] {
        if let Some(v) = d.get(k) {
            detail.insert(k.to_string(), v.clone());
        }
    }
    let mut o = Obj::new();
    o.insert("installed".into(), json!(supported));
    o.insert("supported".into(), json!(supported));
    o.insert("reason".into(), get_or(&d, "reason", json!("")));
    o.insert("enabled".into(), json!(en && supported));
    o.insert("aur".into(), json!(true));
    o.insert("detail".into(), Value::Object(detail));
    Some(o)
}

pub fn arch_json(args: &[&str], timeout: u64) -> Option<Value> {
    let exe = arch_exe()?;
    let mut cmd: Vec<&str> = vec![&exe];
    cmd.extend_from_slice(args);
    let r = run(&cmd, timeout, None);
    let d = match serde_json::from_str::<Value>(&r.out) {
        Ok(v) => v,
        Err(_) => {
            let src = if !r.err.is_empty() { &r.err } else { &r.out };
            let s = strip(src);
            let msg = if s.is_empty() { "kwick-arch failed".to_string() } else { splitlines(s).last().copied().unwrap_or("").to_string() };
            return Some(json!({"error": msg, "rc": r.rc}));
        }
    };
    if let Value::Object(o) = &d {
        if o.get("ok") == Some(&Value::Bool(false)) {
            let mut o = o.clone();
            let code = o.get("error").cloned().unwrap_or(Value::Null);
            o.insert("code".into(), code);
            let err = ["message", "error"].iter().map(|k| o.get(*k)).find(|v| v.map(truthy).unwrap_or(false)).flatten().cloned().unwrap_or(json!("kwick-arch failed"));
            o.insert("error".into(), err);
            o.insert("rc".into(), json!(r.rc));
            return Some(Value::Object(o));
        }
    }
    Some(d)
}

pub fn arch_list(d: &Option<Value>) -> Vec<Value> {
    match d {
        Some(Value::Object(o)) => {
            for k in ["results", "packages", "items", "updates"] {
                if let Some(Value::Array(a)) = o.get(k) {
                    return a.clone();
                }
            }
            Vec::new()
        }
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    }
}

pub fn arch_name(p: &Obj) -> String {
    match p.get("name").filter(|v| truthy(v)).or_else(|| p.get("pkgname").filter(|v| truthy(v))) {
        Some(v) => py_str(v),
        None => String::new(),
    }
}

pub fn arch_obj(p: &Obj, aur: bool, by_pkg: &dyn Fn(&str) -> Option<Obj>, installed: &dyn Fn(&str) -> bool) -> Obj {
    let name = arch_name(p);
    let repo_s = p.get("repo").map(py_str).unwrap_or_default();
    let src = if aur || repo_s.to_lowercase() == "aur" { "aur" } else { "arch" };
    let twin = by_pkg(&name).unwrap_or_default();
    let mut o = Obj::new();
    o.insert("key".into(), json!(format!("{}:{}", src, name)));
    o.insert("src".into(), json!(src));
    o.insert("id".into(), json!(name));
    o.insert("pkg".into(), json!(name));
    o.insert("name".into(), or_val(twin.get("name"), json!(name)));
    let summary = match p.get("description").filter(|v| truthy(v)).or_else(|| p.get("desc").filter(|v| truthy(v))) {
        Some(v) => v.clone(),
        None => get_or(&twin, "summary", json!("")),
    };
    o.insert("summary".into(), summary);
    o.insert("icon".into(), or_val(twin.get("icon"), json!("theme:package-x-generic")));
    o.insert("ver".into(), json!(or_str(p.get("version"))));
    o.insert("repo".into(), or_val(p.get("repo"), json!(if src == "aur" { "aur" } else { "" })));
    o.insert("votes".into(), get_or(p, "votes", Value::Null));
    o.insert("popularity".into(), get_or(p, "popularity", Value::Null));
    o.insert("cve".into(), or_val(p.get("cve"), json!([])));
    o.insert("risk".into(), or_val(p.get("risk"), json!("")));
    o.insert("installed".into(), json!(installed(&name)));
    o.insert("cats".into(), get_or(&twin, "cats", json!([])));
    o.insert("shots".into(), get_or(&twin, "shots", json!([])));
    o
}

pub fn arch_installed() -> Vec<(String, Obj)> {
    let d = arch_json(&["list", "--json"], 30);
    let mut res: Vec<(String, Obj)> = Vec::new();
    let mut idx: HashMap<String, usize> = HashMap::new();
    for p in arch_list(&d) {
        if let Value::Object(p) = p {
            let n = arch_name(&p);
            if !n.is_empty() {
                match idx.get(&n) {
                    Some(i) => res[*i].1 = p,
                    None => {
                        idx.insert(n.clone(), res.len());
                        res.push((n, p));
                    }
                }
            }
        }
    }
    res
}
