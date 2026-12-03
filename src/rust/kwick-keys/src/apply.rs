use crate::chord::{Chord, parse_gnome, parse_loose, qt_names};
use crate::core::*;
use crate::kde::{Kga, bus_available};
use crate::keymap::{Action, Keymap};
use crate::paths::Paths;
use crate::py::{self, join};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::Path;

pub struct Steal {
    pub native_target: (String, String),
    pub qt: u32,
    pub chord: Chord,
}

pub struct Ctx<'a> {
    pub paths: &'a Paths,
    pub kga: &'a mut dyn Kga,
    pub wrote: bool,
    pub bus: bool,
}

impl<'a> Ctx<'a> {
    pub fn new(paths: &'a Paths, kga: &'a mut dyn Kga) -> Ctx<'a> {
        Ctx { paths, kga, wrote: false, bus: bus_available() }
    }
}

pub fn fatal(e: impl std::fmt::Display) -> ! {
    py::err_line(&format!("kwick-keys: {e}"));
    std::process::exit(1)
}

fn written(state: &mut Value) -> &mut Map<String, Value> {
    if !state.is_object() {
        *state = json!({"written": {}});
    }
    let o = state.as_object_mut().unwrap_or_else(|| unreachable!());
    if !o.get("written").is_some_and(|w| w.is_object()) {
        o.insert("written".into(), json!({}));
    }
    o.get_mut("written").and_then(|w| w.as_object_mut()).unwrap_or_else(|| unreachable!())
}

fn stolen(state: &mut Value) -> &mut Vec<Value> {
    let o = state.as_object_mut().unwrap_or_else(|| unreachable!());
    if !o.get("stolen").is_some_and(|w| w.is_array()) {
        o.insert("stolen".into(), json!([]));
    }
    o.get_mut("stolen").and_then(|w| w.as_array_mut()).unwrap_or_else(|| unreachable!())
}

fn take_stolen(state: &mut Value) -> Vec<Value> {
    match state.as_object().and_then(|o| o.get("stolen")).and_then(|s| s.as_array()) {
        Some(a) => a.clone(),
        None => Vec::new(),
    }
}

fn strs(v: &[Chord]) -> Vec<String> {
    v.iter().map(|c| c.to_string()).collect()
}

fn sorted<T: Ord + Clone>(v: &[T]) -> Vec<T> {
    let mut x = v.to_vec();
    x.sort();
    x
}

pub fn should_write(state: &mut Value, tkey: &str, desired: &[String], current: Option<&[String]>, custom: bool) -> bool {
    let last: Option<Vec<String>> = written(state).get(tkey).map(|v| v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default());
    if custom {
        return match current {
            Some(c) => sorted(c) != sorted(desired),
            None => true,
        };
    }
    if let Some(last) = last {
        return sorted(&last) != sorted(desired) && current.is_none_or(|c| sorted(c) != sorted(desired));
    }
    match current {
        None => !desired.is_empty(),
        Some(c) => !desired.iter().all(|d| c.contains(d)),
    }
}

pub fn desired_for(km: &Keymap, a: &Action, session: &str, layout: &str, v: Option<&str>) -> Vec<Chord> {
    km.chords(a, session, layout).iter().map(|c| c.expand_opt(v)).collect()
}

pub fn load_state(paths: &Paths) -> Value {
    let mut s = py::read_json(&paths.state_file).unwrap_or(json!({"written": {}}));
    written(&mut s);
    s
}

fn save_state(paths: &Paths, state: &Value) -> std::io::Result<()> {
    py::write_atomic(&paths.state_file, &(py::indented(state, 1, true, true) + "\n"))
}

fn kde_set(ctx: &mut Ctx, component: &str, action: &str, ints: &[i64], fc: &str, fa: &str, register: bool) -> bool {
    ctx.wrote = true;
    let vals: Vec<i32> = if ints.is_empty() { vec![0] } else { ints.iter().map(|n| *n as i32).collect() };
    let fc = if fc.is_empty() { component } else { fc };
    let fa = if fa.is_empty() { action } else { fa };
    for s in [component, action, fc, fa] {
        if s.contains(',') {
            py::err_line(&format!("kwick-keys: names with commas can't be sent to kglobalaccel: {s}"));
            std::process::exit(1);
        }
    }
    let ids = [component, action, fc, fa];
    if register {
        ctx.kga.register(&ids);
        ctx.kga.set(&ids, &vals)
    } else {
        ctx.kga.set_foreign(&ids, &vals)
    }
}

fn kde_free(ctx: &mut Ctx, component: &str, action: &str, chords: &[Chord], state: &mut Value) {
    for c in chords {
        let owners: Vec<(String, String)> = ctx.kga.who(c.qt() as i32).unwrap_or_default().into_iter().map(|w| (w.0, w.2)).collect();
        for (comp, act) in owners {
            if comp == component && act == action {
                continue;
            }
            let cur = ctx.kga.get(&comp, &act);
            let Some(cur) = cur.filter(|c| !c.is_empty()) else { continue };
            if !cur.contains(&(c.qt() as i64)) {
                continue;
            }
            let rest: Vec<i64> = cur.iter().copied().filter(|n| *n != c.qt() as i64).collect();
            kde_set(ctx, &comp, &act, &rest, "", "", false);
            stolen(state).push(json!({"session": "kde", "target": [comp, act], "chord": c.to_string()}));
        }
    }
}

pub fn write_desktop(path: &str, a: &Action, v: Option<&str>) -> bool {
    let run = match v {
        Some(v) if !v.is_empty() => format!("{}:{}", a.id, v),
        _ => a.id.clone(),
    };
    let body = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=kwick-keys run {}\nIcon=preferences-desktop-keyboard-shortcuts\nNoDisplay=true\nX-KDE-GlobalAccel-CommandShortcut=true\n",
        a.title, run
    );
    if py::read_text(path).is_ok_and(|t| t == body) {
        return false;
    }
    if let Err(e) = py::write_atomic(path, &body) {
        fatal(e);
    }
    true
}

pub fn apply_kde(ctx: &mut Ctx, km: &Keymap, layout: &str, state: &mut Value, steal: &[Steal]) -> Vec<String> {
    let paths = ctx.paths;
    let (entries, _) = read_kde_rc(None, &paths.kde_rc);
    let mut problems = Vec::new();
    let mut fresh = false;
    for a in &km.actions {
        if a.fixed || !a.sessions.iter().any(|s| s == "kde") || !a.available("kde", layout) {
            continue;
        }
        let Some(t) = a.target("kde", layout) else { continue };
        if !t.as_object().is_some_and(|o| py::truthy(o.get("own"))) {
            continue;
        }
        for v in a.values() {
            if !desired_for(km, a, "kde", layout, v).is_empty() {
                if let Some(kt) = kde_target(&t, a, v) {
                    fresh = write_desktop(&join(&paths.apps, &kt.comp), a, v) || fresh;
                }
            }
        }
    }
    if fresh && py::have("kbuildsycoca6") {
        py::run(&["kbuildsycoca6"], None, 60.0);
    }
    for s in steal {
        let (comp, act) = &s.native_target;
        if let Some(cur) = ctx.kga.get(comp, act).filter(|c| !c.is_empty()) {
            let rest: Vec<i64> = cur.into_iter().filter(|n| *n != s.qt as i64).collect();
            kde_set(ctx, comp, act, &rest, "", "", false);
            stolen(state).push(json!({"session": "kde", "target": [comp, act], "chord": s.chord.to_string()}));
        }
    }
    for a in &km.actions {
        if a.fixed || !a.sessions.iter().any(|s| s == "kde") {
            continue;
        }
        let avail = a.available("kde", layout);
        let Some(t) = a.target("kde", layout) else { continue };
        let own = t.as_object().is_some_and(|o| py::truthy(o.get("own")));
        for v in a.values() {
            let Some(kt) = kde_target(&t, a, v) else { continue };
            let tkey = format!("kde:{}:{}", kt.comp, kt.act);
            let desired = if avail { desired_for(km, a, "kde", layout, v) } else { Vec::new() };
            let desired_s = strs(&desired);
            let desired_q: Vec<i64> = sorted(&desired.iter().map(|c| c.qt() as i64).collect::<Vec<_>>());
            if own {
                let path = join(&paths.apps, &kt.comp);
                if !desired.is_empty() {
                    write_desktop(&path, a, v);
                }
                let got = ctx.kga.get(&kt.comp, &kt.act);
                let cur = got.as_deref().map(qt_names).unwrap_or_default();
                if sorted(&cur) != sorted(&desired_s) {
                    kde_free(ctx, &kt.comp, &kt.act, &desired, state);
                    let ints: Vec<i64> = desired.iter().map(|c| c.qt() as i64).collect();
                    kde_set(ctx, &kt.comp, &kt.act, &ints, &a.title, &kt.friendly_a, !desired.is_empty());
                    let got = ctx.kga.get(&kt.comp, &kt.act);
                    if let Some(g) = got {
                        if !desired.is_empty() && sorted(&g) != desired_q {
                            problems.push(format!("{}: KDE didn't take {}", a.title, desired_s.join(", ")));
                        }
                    }
                }
                if desired.is_empty() && Path::new(&path).exists() {
                    let _ = std::fs::remove_file(&path);
                }
                written(state).insert(tkey, json!(desired_s));
                continue;
            }
            let entry = entries.get(&(kt.comp.clone(), kt.act.clone()));
            let current_s: Option<Vec<String>> = if kt.register {
                if !a.service_exists(&kt.comp) {
                    continue;
                }
                ctx.kga.get(&kt.comp, &kt.act).map(|g| qt_names(&g))
            } else {
                match entry {
                    None => continue,
                    Some(e) => Some(e.0.iter().filter_map(|s| parse_loose(s)).map(|c| c.to_string()).collect()),
                }
            };
            if !avail && !written(state).contains_key(&tkey) {
                continue;
            }
            if !should_write(state, &tkey, &desired_s, current_s.as_deref(), km.custom(a)) {
                continue;
            }
            kde_free(ctx, &kt.comp, &kt.act, &desired, state);
            let ints: Vec<i64> = desired.iter().map(|c| c.qt() as i64).collect();
            let ok = kde_set(ctx, &kt.comp, &kt.act, &ints, &kt.friendly_c, &kt.friendly_a, kt.register);
            let got = if ok { ctx.kga.get(&kt.comp, &kt.act) } else { None };
            if let Some(g) = &got {
                if sorted(g) != desired_q {
                    let names: HashSet<String> = qt_names(g).into_iter().collect();
                    let mut missing: Vec<String> = desired_s.iter().filter(|d| !names.contains(*d)).cloned().collect::<HashSet<_>>().into_iter().collect();
                    missing.sort();
                    let what = if missing.is_empty() { "a different shortcut".to_string() } else { missing.join(", ") };
                    problems.push(format!("{}: KDE kept {} for {}", a.title, what, kt.act));
                    written(state).insert(tkey, json!(qt_names(g)));
                    continue;
                }
            }
            written(state).insert(tkey, json!(desired_s));
        }
    }
    let ours: HashSet<String> = km.expanded("kde", layout).iter().map(|(c, _, _)| c.to_string()).collect();
    let mut keep = Vec::new();
    for st in take_stolen(state) {
        let chord = st.get("chord").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if st.get("session").and_then(|v| v.as_str()) != Some("kde") || ours.contains(&chord) {
            keep.push(st);
            continue;
        }
        let target: Vec<String> = st.get("target").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        if target.len() != 2 {
            continue;
        }
        let cur = ctx.kga.get(&target[0], &target[1]);
        let back = parse_loose(&chord);
        if let (Some(cur), Some(back)) = (cur, back) {
            if !cur.contains(&(back.qt() as i64)) {
                let mut more = cur.clone();
                more.push(back.qt() as i64);
                kde_set(ctx, &target[0], &target[1], &more, "", "", false);
            }
        }
    }
    if let Some(o) = state.as_object_mut() {
        o.insert("stolen".into(), Value::Array(keep));
    }
    let mut own = HashSet::new();
    for a in &km.actions {
        let t = if !a.command.is_empty() && a.sessions.iter().any(|s| s == "kde") { a.target("kde", layout) } else { None };
        if let Some(t) = t {
            if t.as_object().is_some_and(|o| py::truthy(o.get("own"))) {
                for v in a.values() {
                    if let Some(kt) = kde_target(&t, a, v) {
                        own.insert(kt.comp);
                    }
                }
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(&paths.apps) {
        for e in rd.flatten() {
            let f = e.file_name().to_string_lossy().into_owned();
            if f.starts_with("kwick-keys-") && f.ends_with(".desktop") && !own.contains(&f) {
                let _ = std::fs::remove_file(join(&paths.apps, &f));
            }
        }
    }
    if py::have("kwriteconfig6") {
        py::run(&["kwriteconfig6", "--file", "kwickspotlightrc", "--group", "Shortcuts", "--key", "Managed", "true"], None, 10.0);
    }
    problems
}

fn gs(args: &[&str]) {
    let mut v = vec!["gsettings"];
    v.extend_from_slice(args);
    py::run(&v, None, 10.0);
}

pub fn apply_gnome(km: &Keymap, layout: &str, state: &mut Value, steal: &[Steal]) -> Vec<String> {
    if !py::have("gsettings") {
        return vec!["gsettings is not installed".to_string()];
    }
    for s in steal {
        let (schema, k) = &s.native_target;
        if let Some(path) = schema.strip_prefix("custom:") {
            gs(&["set", &format!("{GNOME_MEDIA}.custom-keybinding:{path}"), "binding", "''"]);
        } else {
            let cur = gvariant_strings(gsettings_get(schema, k).as_deref());
            let keep: Vec<String> = cur.into_iter().filter(|x| parse_gnome(x) != Some(s.chord)).collect();
            gs(&["set", schema, k, &gvariant_list(&keep)]);
        }
        stolen(state).push(json!({"session": "gnome", "target": [schema, k], "chord": s.chord.to_string()}));
    }
    let ours: HashSet<String> = km.expanded("gnome", layout).iter().map(|(c, _, _)| c.to_string()).collect();
    let mut left = Vec::new();
    for st in take_stolen(state) {
        let chord = st.get("chord").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if st.get("session").and_then(|v| v.as_str()) != Some("gnome") || ours.contains(&chord) {
            left.push(st);
            continue;
        }
        let target: Vec<String> = st.get("target").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        if target.len() != 2 {
            continue;
        }
        let Some(back) = parse_loose(&chord) else { continue };
        if let Some(path) = target[0].strip_prefix("custom:") {
            gs(&["set", &format!("{GNOME_MEDIA}.custom-keybinding:{path}"), "binding", &gvariant_one(&back.gnome())]);
        } else {
            let mut cur = gvariant_strings(gsettings_get(&target[0], &target[1]).as_deref());
            if !cur.contains(&back.gnome()) {
                cur.push(back.gnome());
                gs(&["set", &target[0], &target[1], &gvariant_list(&cur)]);
            }
        }
    }
    if let Some(o) = state.as_object_mut() {
        o.insert("stolen".into(), Value::Array(left));
    }
    let mut custom_paths: Vec<String> = Vec::new();
    let mut live: HashSet<String> = HashSet::new();
    for a in &km.actions {
        if a.fixed || !a.sessions.iter().any(|s| s == "gnome") {
            continue;
        }
        let avail = a.available("gnome", layout);
        let Some(t) = a.target("gnome", layout) else { continue };
        for v in a.values() {
            let desired = if avail { desired_for(km, a, "gnome", layout, v) } else { Vec::new() };
            let desired_s = strs(&desired);
            let mut custom = t.as_object().is_some_and(|o| py::truthy(o.get("custom")));
            let gt = if custom { None } else { Some(gnome_target(&t, v)) };
            let sk = gt.as_ref().and_then(schema_key);
            let mut raw = None;
            if let Some((schema, key)) = &sk {
                raw = gsettings_get(schema, key);
                if raw.is_none() && !a.command.is_empty() {
                    custom = true;
                }
            }
            if custom {
                for (i, c) in desired.iter().enumerate() {
                    let name = format!(
                        "kwick-keys-{}{}{}",
                        a.id.replace('.', "-"),
                        v.filter(|x| !x.is_empty()).map(|x| format!("-{x}")).unwrap_or_default(),
                        if i > 0 { format!("-{i}") } else { String::new() }
                    );
                    let path = format!("{GNOME_CUSTOM}{name}/");
                    custom_paths.push(path.clone());
                    let rel = format!("{GNOME_MEDIA}.custom-keybinding:{path}");
                    let run = match v {
                        Some(x) if !x.is_empty() => format!("kwick-keys run {}:{}", a.id, x),
                        _ => format!("kwick-keys run {}", a.id),
                    };
                    gs(&["set", &rel, "name", &gvariant_one(&a.title)]);
                    gs(&["set", &rel, "command", &gvariant_one(&run)]);
                    gs(&["set", &rel, "binding", &gvariant_one(&c.gnome())]);
                }
                continue;
            }
            let (Some((schema, key)), Some(raw)) = (sk, raw) else { continue };
            let tkey = format!("gnome:{schema}:{key}");
            live.insert(tkey.clone());
            let current_s: Vec<String> = gvariant_strings(Some(&raw)).iter().filter_map(|s| parse_gnome(s)).map(|c| c.to_string()).collect();
            if !avail && !written(state).contains_key(&tkey) {
                continue;
            }
            if !should_write(state, &tkey, &desired_s, Some(&current_s), km.custom(a)) {
                continue;
            }
            if desired.is_empty() && !km.custom(a) {
                gs(&["reset", &schema, &key]);
            } else {
                let list: Vec<String> = desired.iter().map(|c| c.gnome()).collect();
                gs(&["set", &schema, &key, &gvariant_list(&list)]);
            }
            written(state).insert(tkey, json!(desired_s));
        }
    }
    let stale: Vec<String> = written(state).keys().filter(|k| k.starts_with("gnome:") && !live.contains(*k)).cloned().collect();
    for tkey in stale {
        let mut parts = tkey.splitn(3, ':');
        let _ = parts.next();
        let schema = parts.next().unwrap_or("").to_string();
        let key = parts.next().unwrap_or("").to_string();
        if gsettings_get(&schema, &key).is_some() {
            gs(&["reset", &schema, &key]);
        }
        written(state).shift_remove(&tkey);
    }
    if let Some(raw) = gsettings_get(GNOME_MEDIA, "custom-keybindings") {
        let cur = gvariant_strings(Some(&raw));
        let keep: Vec<String> = cur.iter().filter(|p| !p.contains("/kwick-keys-")).cloned().collect();
        for p in &cur {
            if p.contains("/kwick-keys-") && !custom_paths.contains(p) {
                gs(&["reset-recursively", &format!("{GNOME_MEDIA}.custom-keybinding:{p}")]);
            }
        }
        let mut new = keep;
        new.extend(custom_paths.iter().cloned());
        if new != cur {
            gs(&["set", GNOME_MEDIA, "custom-keybindings", &gvariant_list(&new)]);
        }
    }
    Vec::new()
}

pub fn write_if_changed(path: &str, text: &str) -> bool {
    if py::read_text(path).is_ok_and(|t| t == text) {
        return false;
    }
    if let Err(e) = py::write_atomic(path, text) {
        fatal(e);
    }
    true
}

pub fn write_tiling(paths: &Paths, km: &Keymap, layout: &str) {
    write_if_changed(&paths.hypr_file, &hypr_conf(km, layout));
    write_if_changed(&paths.sway_file, &sway_conf(km, layout));
    write_if_changed(&paths.gnome_grabs, &(py::indented(&gnome_grabs(km, layout), 1, true, false) + "\n"));
}

pub fn do_apply(ctx: &mut Ctx, km: &Keymap, session: &str, layout: &str, quiet: bool, reload: bool, steal: &[Steal]) -> Vec<String> {
    let paths = ctx.paths;
    write_tiling(paths, km, layout);
    let mut state = load_state(paths);
    let mut problems = Vec::new();
    if session == "kde" && ctx.bus {
        if !ctx.kga.ready() {
            return vec!["KDE's shortcut service isn't running, the shortcuts apply at the next login".to_string()];
        }
        problems = apply_kde(ctx, km, layout, &mut state, steal);
        if ctx.wrote {
            py::sleep(0.8);
        }
    } else if session == "gnome" {
        problems = apply_gnome(km, layout, &mut state, steal);
    } else if session == "hyprland" && reload && py::env_or("HYPRLAND_INSTANCE_SIGNATURE").is_some() && py::have("hyprctl") {
        py::run(&["hyprctl", "reload"], None, 10.0);
    } else if session == "sway" && reload && py::env_or("SWAYSOCK").is_some() && py::have("swaymsg") {
        py::run(&["swaymsg", "reload"], None, 10.0);
    }
    let _ = save_state(paths, &state);
    for p in &problems {
        if !quiet {
            py::err_line(&format!("kwick-keys: {p}"));
        }
    }
    problems
}
