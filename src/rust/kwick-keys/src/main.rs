mod apply;
mod chord;
mod core;
mod kde;
mod keymap;
mod paths;
mod py;
#[cfg(test)]
mod tests;

use crate::apply::{Ctx, Steal, do_apply, fatal};
use crate::chord::{Chord, ChordError, caps_text, parse, parse_loose};
use crate::core::*;
use crate::kde::{Bus, Kga, bus_available};
use crate::keymap::{Action, Keymap, LAYOUTS, Overrides, SESSIONS, TILING};
use crate::paths::Paths;
use crate::py::{join, ljust, plain, strip};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::process::Command;

const USAGE: &str = "usage: kwick-keys [show]                   the shortcut cheat sheet (again to close it)
       kwick-keys list [--json]                every action and its shortcuts
       kwick-keys set ACTION CHORD [CHORD...]  change a shortcut (none removes it; --force takes it from others)
       kwick-keys reset [ACTION...]            back to the KwickOS default (all with no ACTION)
       kwick-keys conflicts [--all] [--json]   shortcuts used twice, here or in KDE, GNOME, Hyprland or sway
       kwick-keys apply [--if-needed]          write the shortcuts into this desktop and reload them
       kwick-keys export [FILE]                your changes as JSON
       kwick-keys import FILE [--merge]        load an export (replaces your changes unless --merge)
       kwick-keys run ACTION[:VALUE]           do what a shortcut does
       kwick-keys check ACTION CHORD           validate without saving
options: --session kde|gnome|hyprland|sway  --layout cupertino|redmond|helsinki
chords: Meta+Space, Ctrl+Alt+T, Meta+Shift+S, Meta+#  (Meta = Super or Cmd; Alt = Option; # = 1-9 or arrows)";

fn out(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(s.as_bytes());
    let _ = o.write_all(b"\n");
}

fn out_raw(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(s.as_bytes());
}

fn die(msg: &str, code: i32) -> ! {
    let _ = std::io::stdout().flush();
    py::err_line(&format!("kwick-keys: {msg}"));
    std::process::exit(code)
}

fn load(paths: &Paths) -> Keymap {
    match Keymap::load(paths) {
        Ok(k) => k,
        Err(e) => die(&e, 1),
    }
}

fn action<'a>(km: &'a Keymap, aid: &str) -> &'a Action {
    match km.find(aid) {
        Some(a) => a,
        None => die(&format!("unknown action '{aid}' (see kwick-keys list)"), 2),
    }
}

fn detect_session() -> &'static str {
    if py::env_or("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return "hyprland";
    }
    if py::env_or("SWAYSOCK").is_some() {
        return "sway";
    }
    let de = py::env("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    if de.contains("kde") || de.contains("plasma") {
        return "kde";
    }
    if de.contains("gnome") {
        return "gnome";
    }
    if de.contains("hyprland") {
        return "hyprland";
    }
    if de.contains("sway") {
        return "sway";
    }
    "kde"
}

fn detect_layout(paths: &Paths) -> String {
    match py::read_text(&join(&join(&paths.config, "kwick"), "layout")) {
        Ok(t) => {
            let v = strip(&t);
            if LAYOUTS.contains(&v) { v.to_string() } else { "macos".to_string() }
        }
        Err(_) => "macos".to_string(),
    }
}

fn ctx(paths: &Paths, args: &[String]) -> (String, String, Vec<String>) {
    let mut session: Option<String> = None;
    let mut layout: Option<String> = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--session" && i + 1 < args.len() {
            session = Some(args[i + 1].clone());
            i += 2;
        } else if args[i] == "--layout" && i + 1 < args.len() {
            layout = Some(match args[i + 1].as_str() {
                "cupertino" => "macos".to_string(),
                "redmond" => "windows".to_string(),
                "helsinki" => "linux".to_string(),
                v => v.to_string(),
            });
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    let session = session.filter(|s| !s.is_empty()).unwrap_or_else(|| detect_session().to_string());
    let layout = layout.filter(|s| !s.is_empty()).unwrap_or_else(|| detect_layout(paths));
    if !SESSIONS.contains(&session.as_str()) {
        die(&format!("unknown session '{session}' (kde, gnome, hyprland or sway)"), 2);
    }
    if !LAYOUTS.contains(&layout.as_str()) {
        die(&format!("unknown layout '{layout}' (cupertino, redmond or helsinki)"), 2);
    }
    (session, layout, rest)
}

fn has(rest: &[String], flag: &str) -> bool {
    rest.iter().any(|r| r == flag)
}

fn foreign_for(km: &Keymap, paths: &Paths, kga: &mut dyn Kga, session: &str, layout: &str, chords: &[Chord]) -> Vec<Foreign> {
    let mut found = foreign_bindings(km, paths, session, layout, &ForeignInput::live()).unwrap_or_default();
    if session == "kde" && !chords.is_empty() && bus_available() {
        let mut mine: HashSet<(String, String)> = found.iter().filter_map(|x| x.target.as_ref()).filter(|t| t.len() >= 3).map(|t| (t[1].clone(), t[2].clone())).collect();
        for a in &km.actions {
            if !a.available("kde", layout) || a.fixed {
                continue;
            }
            let t = a.target("kde", layout).unwrap_or(Value::Null);
            for v in a.values() {
                if let Some(kt) = kde_target(&t, a, v) {
                    mine.insert((kt.comp, kt.act));
                }
            }
        }
        let mut seen: HashSet<(String, String, String)> = found
            .iter()
            .filter_map(|x| x.target.as_ref().filter(|t| t.len() >= 3).map(|t| (x.chord.to_string(), t[1].clone(), t[2].clone())))
            .collect();
        for c in chords {
            for (comp, cname, act, aname) in kga.who(c.qt() as i32).unwrap_or_default() {
                let key = (c.to_string(), comp.clone(), act.clone());
                if mine.contains(&(comp.clone(), act.clone())) || comp.starts_with("kwick-keys-") || seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                let a = if aname.is_empty() { act.clone() } else { aname };
                let cn = if cname.is_empty() { comp.clone() } else { cname };
                found.push(Foreign { chord: *c, raw: c.to_string(), who: format!("{a} ({cn})"), target: Some(vec!["kde".to_string(), comp, act]) });
            }
        }
    }
    found
}

fn cmd_list(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    let km = load(paths);
    let with = !has(&rest, "--no-conflicts");
    let foreign = if with { foreign_for(&km, paths, &mut Bus::default(), &session, &layout, &[]) } else { Vec::new() };
    let data = payload(&km, paths, &session, &layout, &foreign, with);
    if has(&rest, "--json") {
        out(&py::dumps(&data, &py::COMPACT));
        return 0;
    }
    let actions = data["actions"].as_array().cloned().unwrap_or_default();
    let width = actions.iter().map(|a| a["id"].as_str().unwrap_or("").chars().count()).max().unwrap_or(0);
    for c in data["categories"].as_array().cloned().unwrap_or_default() {
        out(c["title"].as_str().unwrap_or(""));
        for a in &actions {
            if a["category"] != c["id"] {
                continue;
            }
            let chords: Vec<&str> = a["chords"].as_array().map(|x| x.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
            let keys = if chords.is_empty() { "-".to_string() } else { chords.join(", ") };
            let mut flag = String::new();
            if a["custom"].as_bool() == Some(true) {
                flag.push_str(" *");
            }
            if a["conflicts"].as_array().is_some_and(|x| !x.is_empty()) {
                flag.push_str(" !");
            }
            out(&format!("  {}  {} {}{}", ljust(a["id"].as_str().unwrap_or(""), width), ljust(a["title"].as_str().unwrap_or(""), 34), keys, flag));
        }
        out("");
    }
    out("* changed by you   ! conflicts (kwick-keys conflicts)");
    0
}

fn check_chords(a: &Action, texts: &[String]) -> Result<Vec<Chord>, ChordError> {
    if a.fixed {
        return Err(ChordError::new(&format!("{} is reserved and can't be changed", a.title)));
    }
    if texts.len() == 1 && ["none", "off", "disable", "disabled", ""].contains(&strip(&texts[0]).to_lowercase().as_str()) {
        return Ok(Vec::new());
    }
    let mut out: Vec<Chord> = Vec::new();
    for t in texts {
        let c = parse(t, a.each_opt())?;
        if !out.contains(&c) {
            out.push(c);
        }
    }
    if out.is_empty() {
        return Err(ChordError::new("no shortcut given"));
    }
    Ok(out)
}

fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    Value::Object(m)
}

fn chord_list(c: &[Chord]) -> Value {
    Value::Array(c.iter().map(|x| Value::String(x.to_string())).collect())
}

fn maps(v: &[Map<String, Value>]) -> Value {
    Value::Array(v.iter().map(|m| Value::Object(m.clone())).collect())
}

fn cmd_set(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    let force = has(&rest, "--force");
    let as_json = has(&rest, "--json");
    let rest: Vec<String> = rest.into_iter().filter(|r| r != "--force" && r != "--json").collect();
    if rest.len() < 2 {
        die("usage: kwick-keys set ACTION CHORD [CHORD...]", 2);
    }
    let mut km = load(paths);
    let a = action(&km, &rest[0]);
    let chords = match check_chords(a, &rest[1..]) {
        Ok(c) => c,
        Err(e) => {
            if as_json {
                out(&py::dumps(&obj(vec![("ok", json!(false)), ("error", json!(e.0))]), &py::SPACED));
                std::process::exit(2);
            }
            die(&e.0, 2);
        }
    };
    let mut trial: Overrides = km.overrides.clone();
    trial.insert(a.id.clone(), chords.clone());
    let internal = all_internal(&km, &trial, &a.id, &session, &layout);
    let probe: Vec<Chord> = chords.iter().flat_map(|c| a.values().into_iter().map(move |v| c.expand_opt(v))).collect();
    let mut bus = Bus::default();
    let fr = foreign_for(&km, paths, &mut bus, &session, &layout, &probe);
    let foreign: Vec<Map<String, Value>> = conflicts(&km, &session, &layout, &fr, Some(&trial), Some(&a.id)).into_iter().filter(|x| x["kind"].as_str() != Some("kwick")).collect();
    let mut found = internal.clone();
    found.extend(foreign.iter().cloned());
    if !found.is_empty() && !force {
        let msg: Vec<String> = found.iter().map(describe).collect();
        let msg = msg.join("; ");
        if as_json {
            out(&py::dumps(&obj(vec![("ok", json!(false)), ("error", json!(msg)), ("conflicts", maps(&found))]), &py::SPACED));
            return 3;
        }
        die(&format!("{msg} (use --force to take it)"), 3);
    }
    let mut steal = Vec::new();
    for x in &internal {
        let Some(other) = km.find(x["withId"].as_str().unwrap_or("")) else { continue };
        let hit = parse_loose(x["chord"].as_str().unwrap_or(""));
        let base = match trial.get(&other.id) {
            Some(b) => b.clone(),
            None => other.defaults(x["session"].as_str().unwrap_or(""), x["layout"].as_str().unwrap_or("")),
        };
        let kept: Vec<Chord> = base.into_iter().filter(|c| !other.values().iter().any(|w| Some(c.expand_opt(*w)) == hit)).collect();
        trial.insert(other.id.clone(), kept);
    }
    for x in &foreign {
        let Some(hit) = parse_loose(x["chord"].as_str().unwrap_or("")) else { continue };
        if let Some(Value::Array(t)) = x.get("target") {
            let t: Vec<String> = t.iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
            if !t.is_empty() && (t[0] == "kde" || t[0] == "gnome") && t.len() >= 3 {
                steal.push(Steal { native_target: (t[1].clone(), t[2].clone()), qt: hit.qt(), chord: hit });
            }
        }
    }
    let mut d: Vec<String> = a.defaults(&session, &layout).iter().map(|c| c.to_string()).collect();
    let mut c: Vec<String> = chords.iter().map(|c| c.to_string()).collect();
    d.sort();
    c.sort();
    let aid = a.id.clone();
    if c == d {
        trial.remove(&aid);
    }
    km.overrides = trial;
    if let Err(e) = km.save() {
        fatal(e);
    }
    let mut cx = Ctx::new(paths, &mut bus);
    let problems = do_apply(&mut cx, &km, &session, &layout, as_json, true, &steal);
    if as_json {
        out(&py::dumps(
            &obj(vec![("ok", json!(problems.is_empty())), ("chords", chord_list(&chords)), ("error", json!(problems.join("; "))), ("conflicts", maps(&found))]),
            &py::SPACED,
        ));
    } else {
        let list: Vec<String> = chords.iter().map(|c| c.to_string()).collect();
        out(&format!("{}: {}", aid, if list.is_empty() { "none".to_string() } else { list.join(", ") }));
    }
    if problems.is_empty() { 0 } else { 1 }
}

fn cmd_check(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    if rest.len() < 2 {
        die("usage: kwick-keys check ACTION CHORD", 2);
    }
    let km = load(paths);
    let a = action(&km, &rest[0]);
    let chords = match check_chords(a, &rest[1..]) {
        Ok(c) => c,
        Err(e) => {
            out(&py::dumps(&obj(vec![("ok", json!(false)), ("error", json!(e.0))]), &py::SPACED));
            return 2;
        }
    };
    let mut trial = km.overrides.clone();
    trial.insert(a.id.clone(), chords.clone());
    let probe: Vec<Chord> = chords.iter().flat_map(|c| a.values().into_iter().map(move |v| c.expand_opt(v))).collect();
    let mut found = all_internal(&km, &trial, &a.id, &session, &layout);
    let fr = foreign_for(&km, paths, &mut Bus::default(), &session, &layout, &probe);
    found.extend(conflicts(&km, &session, &layout, &fr, Some(&trial), Some(&a.id)).into_iter().filter(|x| x["kind"].as_str() != Some("kwick")));
    out(&py::dumps(&obj(vec![("ok", json!(found.is_empty())), ("chords", chord_list(&chords)), ("conflicts", maps(&found))]), &py::SPACED));
    if found.is_empty() { 0 } else { 3 }
}

fn cmd_reset(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    let as_json = has(&rest, "--json");
    let ids: Vec<&String> = rest.iter().filter(|r| !r.starts_with("--") && *r != "all").collect();
    let mut km = load(paths);
    if !ids.is_empty() {
        for aid in ids {
            action(&km, aid);
            km.overrides.remove(aid.as_str());
        }
    } else {
        km.overrides.clear();
    }
    if let Err(e) = km.save() {
        fatal(e);
    }
    let mut bus = Bus::default();
    let mut cx = Ctx::new(paths, &mut bus);
    do_apply(&mut cx, &km, &session, &layout, as_json, true, &[]);
    if as_json {
        out("{\"ok\": true}");
    }
    0
}

fn cmd_conflicts(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    let km = load(paths);
    let fr = foreign_for(&km, paths, &mut Bus::default(), &session, &layout, &[]);
    let mut found = conflicts(&km, &session, &layout, &fr, None, None);
    if has(&rest, "--all") {
        for s in SESSIONS {
            for l in LAYOUTS {
                if (s, l) != (session.as_str(), layout.as_str()) {
                    found.extend(conflicts(&km, s, l, &[], None, None));
                }
            }
        }
    }
    if has(&rest, "--json") {
        out(&py::dumps(&maps(&found), &py::SPACED));
        return if found.is_empty() { 0 } else { 1 };
    }
    if found.is_empty() {
        out(&format!("no conflicts in {session} ({layout} layout)"));
        return 0;
    }
    for x in &found {
        let xs = x["session"].as_str().unwrap_or("");
        let xl = x["layout"].as_str().unwrap_or("");
        let where_ = if (xs, xl) == (session.as_str(), layout.as_str()) { String::new() } else { format!("  [{xs}, {xl}]") };
        out(&format!("{} {} also {}{}", ljust(x["chord"].as_str().unwrap_or(""), 22), ljust(x["action"].as_str().unwrap_or(""), 20), x["with"].as_str().unwrap_or(""), where_));
    }
    1
}

pub fn apply_stamp(paths: &Paths, session: &str, layout: &str) -> String {
    format!("{} {} {} {}\n", session, layout, py::mtime_ns(&join(&paths.data, "defaults.json")), py::mtime_ns(&paths.user_file))
}

pub fn kde_missing(km: &Keymap, paths: &Paths, layout: &str) -> bool {
    let (entries, _) = read_kde_rc(None, &paths.kde_rc);
    for a in &km.actions {
        if a.fixed || !a.sessions.iter().any(|s| s == "kde") || !a.available("kde", layout) || km.chords(a, "kde", layout).is_empty() {
            continue;
        }
        let Some(t) = a.target("kde", layout) else { continue };
        if !t.as_object().is_some_and(|o| py::truthy(o.get("own"))) {
            continue;
        }
        for v in a.values() {
            let Some(kt) = kde_target(&t, a, v) else { continue };
            let e = entries.get(&(kt.comp.clone(), "_launch".to_string()));
            if e.is_none_or(|e| e.0.is_empty()) || !Path::new(&join(&paths.apps, &kt.comp)).exists() {
                return true;
            }
        }
    }
    false
}

pub type Applier<'a> = dyn FnMut(&mut Ctx, &Keymap, &str, &str, bool, bool) -> Vec<String> + 'a;

pub fn apply_cmd(paths: &Paths, args: &[String], kga: &mut dyn Kga, apply: &mut Applier) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    let km = load(paths);
    let stamp = paths.stamp(&session);
    let want = apply_stamp(paths, &session, &layout);
    let if_needed = has(&rest, "--if-needed");
    if if_needed {
        let same = py::read_text(&stamp).is_ok_and(|t| t == want);
        if same && !(session == "kde" && kde_missing(&km, paths, &layout)) {
            return 0;
        }
        if session == "kde" && !kga.wait(30.0) {
            return 1;
        }
    }
    let tries = if if_needed { 4 } else { 1 };
    let mut problems = Vec::new();
    let mut cx = Ctx::new(paths, kga);
    for n in 0..tries {
        problems = apply(&mut cx, &km, &session, &layout, has(&rest, "--quiet"), !has(&rest, "--no-reload"));
        if problems.is_empty() {
            break;
        }
        if n + 1 < tries {
            py::sleep(2.0 * (n + 1) as f64);
        }
    }
    let report = format!("{}.problems", &stamp[..stamp.len() - ".stamp".len()]);
    if !problems.is_empty() {
        let _ = py::write_atomic(&report, &(problems.join("\n") + "\n"));
        return 1;
    }
    let _ = std::fs::remove_file(&report);
    let _ = py::write_atomic(&stamp, &want);
    0
}

fn cmd_apply(paths: &Paths, args: &[String]) -> i32 {
    let mut bus = Bus::default();
    apply_cmd(paths, args, &mut bus, &mut |cx, km, s, l, quiet, reload| do_apply(cx, km, s, l, quiet, reload, &[]))
}

fn normpath(p: &str) -> String {
    let abs = if p.starts_with('/') {
        p.to_string()
    } else {
        let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        join(&cwd, p)
    };
    let initial = if abs.starts_with("//") && !abs.starts_with("///") { 2 } else { 1 };
    let mut parts: Vec<&str> = Vec::new();
    for comp in abs.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            if !parts.is_empty() && parts.last() != Some(&"..") {
                parts.pop();
            }
            continue;
        }
        parts.push(comp);
    }
    format!("{}{}", "/".repeat(initial), parts.join("/"))
}

fn cmd_export(paths: &Paths, args: &[String]) -> i32 {
    let km = load(paths);
    let bindings = km.bindings_json();
    let n = bindings.as_object().map(|o| o.len()).unwrap_or(0);
    let data = obj(vec![("version", json!(1)), ("kwick-keys", json!(true)), ("bindings", bindings)]);
    let text = py::indented(&data, 2, false, false) + "\n";
    if !args.is_empty() && args[0] != "-" {
        if let Err(e) = py::write_atomic(&normpath(&args[0]), &text) {
            fatal(e);
        }
        out(&format!("exported {} shortcut{} to {}", n, if n == 1 { "" } else { "s" }, args[0]));
    } else {
        out_raw(&text);
    }
    0
}

fn py_repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut o = String::new();
    o.push(q);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c == q => {
                o.push('\\');
                o.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => o.push_str(&format!("\\x{:02x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push(q);
    o
}

fn os_error(e: &std::io::Error, path: &str) -> String {
    match e.raw_os_error() {
        Some(n) => {
            let msg = unsafe { std::ffi::CStr::from_ptr(libc::strerror(n)) }.to_string_lossy().into_owned();
            format!("[Errno {n}] {msg}: {}", py_repr(path))
        }
        None => e.to_string(),
    }
}

fn cmd_import(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    let merge = has(&rest, "--merge");
    let rest: Vec<String> = rest.into_iter().filter(|r| r != "--merge").collect();
    if rest.is_empty() {
        die("usage: kwick-keys import FILE [--merge]", 2);
    }
    let raw: Result<Vec<u8>, String> = if rest[0] == "-" {
        let mut b = Vec::new();
        std::io::Read::read_to_end(&mut std::io::stdin(), &mut b).map(|_| b).map_err(|e| e.to_string())
    } else {
        std::fs::read(&rest[0]).map_err(|e| os_error(&e, &rest[0]))
    };
    let data: Value = match raw.and_then(|b| String::from_utf8(b).map_err(|e| e.to_string())).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => die(&format!("can't read {}: {}", rest[0], e), 2),
    };
    let Some(bindings) = data.as_object().and_then(|o| o.get("bindings")).and_then(|b| b.as_object()) else {
        die(&format!("{} is not a kwick-keys export (no \"bindings\" object)", rest[0]), 2);
    };
    let mut km = load(paths);
    let mut errors = Vec::new();
    let mut new: Overrides = if merge { km.overrides.clone() } else { Overrides::new() };
    for (aid, chords) in bindings {
        let Some(a) = km.find(aid) else {
            errors.push(format!("unknown action '{}'", plain(&py::chars_prefix(aid, 64))));
            continue;
        };
        let Some(list) = chords.as_array().filter(|l| l.iter().all(|c| c.is_string())) else {
            errors.push(format!("{aid}: expected a list of shortcuts"));
            continue;
        };
        if list.is_empty() {
            new.insert(aid.clone(), Vec::new());
            continue;
        }
        let texts: Vec<String> = list.iter().map(|c| c.as_str().unwrap_or("").to_string()).collect();
        match check_chords(a, &texts) {
            Ok(c) => {
                new.insert(aid.clone(), c);
            }
            Err(e) => errors.push(format!("{aid}: {e}")),
        }
    }
    if !errors.is_empty() {
        die(&format!("nothing imported:\n  {}", errors.join("\n  ")), 2);
    }
    km.overrides = new;
    if let Err(e) = km.save() {
        fatal(e);
    }
    let mut bus = Bus::default();
    let mut cx = Ctx::new(paths, &mut bus);
    do_apply(&mut cx, &km, &session, &layout, false, true, &[]);
    let found = conflicts(&km, &session, &layout, &[], None, None);
    let n = bindings.len();
    out(&format!("imported {} shortcut{}", n, if n == 1 { "" } else { "s" }));
    for x in &found {
        out(&format!("  conflict: {} {} also {}", x["chord"].as_str().unwrap_or(""), x["action"].as_str().unwrap_or(""), x["with"].as_str().unwrap_or("")));
    }
    0
}

fn pid_alive(pidfile: &str, needle: &str) -> Option<i32> {
    let text = std::fs::read_to_string(pidfile).ok()?;
    let pid = py::parse_int(&text)?;
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if !cmdline.windows(needle.len()).any(|w| w == needle.as_bytes()) {
        return None;
    }
    i32::try_from(pid).ok()
}

fn kill(pid: i32) {
    unsafe {
        libc::kill(pid, libc::SIGTERM);
    }
}

fn run_action(km: &Keymap, a: &Action, v: Option<&str>, session: &str, layout: &str) -> i32 {
    let _ = km;
    if !a.each.is_empty() && v.is_none() {
        die(&format!("{} needs a value, as in {}:{}", a.id, a.id, a.each[0]), 2);
    }
    if let Some(v) = v {
        if !a.each.iter().any(|e| e == v) {
            die(&format!("{} has no '{}' (one of {})", a.id, v, a.each.join(", ")), 2);
        }
    }
    let t = a.target(session, layout);
    if session == "kde" {
        if let Some(t) = t.as_ref().filter(|t| t.as_object().is_some_and(|o| o.contains_key("component"))) {
            if let Some(kt) = kde_target(t, a, v) {
                if Bus::default().invoke(&kt.comp, &kt.act) {
                    return 0;
                }
            }
        }
    }
    let t_truthy = py::truthy(t.as_ref());
    let call = |argv: Vec<String>| -> i32 {
        match Command::new(&argv[0]).args(&argv[1..]).stdout(std::process::Stdio::null()).status() {
            Ok(s) => {
                use std::os::unix::process::ExitStatusExt;
                s.code().unwrap_or_else(|| -s.signal().unwrap_or(1)) & 0xff
            }
            Err(e) => fatal(e),
        }
    };
    if session == "hyprland" && t_truthy && a.command.is_empty() {
        let d = tiling_target(t.as_ref().unwrap_or(&Value::Null), v);
        let (disp, arg) = partition(&d, ",");
        return call(vec!["hyprctl".into(), "dispatch".into(), strip(disp).into(), strip(arg).into()]);
    }
    if session == "sway" && t_truthy && a.command.is_empty() {
        return call(vec!["swaymsg".into(), tiling_target(t.as_ref().unwrap_or(&Value::Null), v)]);
    }
    if !a.command.is_empty() {
        let cmd = match template(&json!(a.command), v, None) {
            Value::String(s) => s,
            other => other.to_string(),
        };
        if let Err(e) = py::spawn_detached(Command::new("sh").arg("-c").arg(cmd)) {
            fatal(e);
        }
        return 0;
    }
    die(&format!("{} can't be started from here in {}", a.title, session), 1);
}

fn cmd_show(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    let pidfile = join(&paths.runtime, "kwick-keys-show.pid");
    if let Some(pid) = pid_alive(&pidfile, "kwick/keys/") {
        kill(pid);
        let _ = std::fs::remove_file(&pidfile);
        return 0;
    }
    let km = load(paths);
    let fr = foreign_for(&km, paths, &mut Bus::default(), &session, &layout, &[]);
    let mut data = payload(&km, paths, &session, &layout, &fr, true);
    let qml = py::which("qml6").or_else(|| py::which("qml"));
    let layer = session != "gnome";
    let view = join(&paths.data, if layer { "overlay.qml" } else { "overlay-window.qml" });
    if !has(&rest, "--text") && py::env_or("WAYLAND_DISPLAY").is_some() && Path::new(&view).exists() {
        if let Some(qml) = qml {
            let (code, fonts) = py::run(&["kwick-fonts", "names", &layout], None, 3.0);
            if code == 0 && !strip(&fonts).is_empty() {
                if let Some(o) = data.as_object_mut() {
                    o.insert("font".into(), json!(strip(py::splitlines(&fonts).first().copied().unwrap_or(""))));
                }
            }
            let mut cmd = Command::new(&qml);
            cmd.arg(&view);
            cmd.env("QT_QUICK_CONTROLS_STYLE", "Basic").env("QT_QPA_PLATFORM", "wayland");
            if layer {
                cmd.env("QT_WAYLAND_SHELL_INTEGRATION", "layer-shell");
            } else if py::executable(&paths.app) {
                cmd = Command::new(&paths.app);
                cmd.arg(&view);
                cmd.env("QT_QUICK_CONTROLS_STYLE", "Basic").env("QT_QPA_PLATFORM", "wayland");
                cmd.env("KWICK_APP_ID", "kwick-keys")
                    .env("KWICK_APP_NAME", "Keyboard Shortcuts")
                    .env("KWICK_APP_ICON", "preferences-desktop-keyboard-shortcuts")
                    .env("KWICK_APP_QML", &view);
            }
            cmd.arg("--").arg(py::dumps(&data, &py::COMPACT));
            match py::spawn_detached(&mut cmd) {
                Ok(pid) => {
                    let _ = py::write_atomic(&pidfile, &format!("{pid}\n"));
                }
                Err(e) => fatal(e),
            }
            return 0;
        }
    }
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let actions = data["actions"].as_array().cloned().unwrap_or_default();
    for c in data["categories"].as_array().cloned().unwrap_or_default() {
        for a in &actions {
            let chords: Vec<String> = a["chords"].as_array().map(|x| x.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
            if a["category"] != c["id"] || chords.is_empty() {
                continue;
            }
            let id = a["id"].as_str().unwrap_or("");
            let act = action(&km, id);
            let label = act.label();
            let parts: Vec<String> = chords.iter().filter_map(|ch| parse(ch, act.each_opt()).ok()).map(|p| caps_text(&p, &layout, label.as_deref())).collect();
            rows.push((parts.join("  "), a["title"].as_str().unwrap_or("").to_string(), id.to_string()));
        }
    }
    let width = rows.iter().map(|r| r.0.chars().count()).chain(std::iter::once(10)).max().unwrap_or(10);
    let lines: Vec<String> = rows.iter().map(|r| format!("{}  {}", ljust(&r.0, width), r.1)).collect();
    if TILING.contains(&session.as_str()) && py::have("fuzzel") && !has(&rest, "--print") {
        let input = lines.join("\n") + "\n";
        let (code, o) = py::run(&["fuzzel", "--dmenu", "--index", "--width", "60", "--lines", "20", "--prompt", "keys  "], Some(&input), 600.0);
        let pick = strip(&o);
        if code == 0 && !pick.is_empty() && pick.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(i) = pick.parse::<usize>() {
                if i < rows.len() {
                    let a = action(&km, &rows[i].2);
                    if runnable(a, &session, &layout) && a.each.is_empty() {
                        return run_action(&km, a, None, &session, &layout);
                    }
                }
            }
        }
        return 0;
    }
    out(&lines.join("\n"));
    0
}

fn cmd_run(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, rest) = ctx(paths, args);
    if rest.is_empty() {
        die("usage: kwick-keys run ACTION[:VALUE]", 2);
    }
    let km = load(paths);
    let (aid, v) = partition(&rest[0], ":");
    let a = action(&km, aid);
    if !a.available(&session, &layout) {
        die(&format!("{} isn't available in {}", a.title, session), 1);
    }
    run_action(&km, a, if v.is_empty() { None } else { Some(v) }, &session, &layout)
}

fn cmd_inhibit(paths: &Paths, args: &[String]) -> i32 {
    let (session, _layout, rest) = ctx(paths, args);
    let pidfile = join(&paths.runtime, "kwick-keys-inhibit.pid");
    if rest.first().map(String::as_str) == Some("--stop") {
        if let Some(pid) = pid_alive(&pidfile, "inhibit") {
            kill(pid);
        }
        return 0;
    }
    let mut seconds: i64 = 30;
    if let Some(r) = rest.first() {
        match py::parse_int(r) {
            Some(n) => seconds = n.clamp(1, 120),
            None => die("usage: kwick-keys inhibit [SECONDS] | --stop", 2),
        }
    }
    let me = std::process::id() as i32;
    if let Some(old) = pid_alive(&pidfile, "inhibit") {
        if old != me {
            kill(old);
            py::sleep(0.1);
        }
    }
    let mut set: libc::sigset_t = unsafe { std::mem::zeroed() };
    unsafe {
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::sigaddset(&mut set, libc::SIGHUP);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
    }
    let mut bus = Bus::default();
    let action = |bus: &mut Bus, on: bool| match session.as_str() {
        "kde" => {
            bus.block(on);
        }
        "hyprland" => {
            py::run(&["hyprctl", "dispatch", "submap", if on { "kwick-record" } else { "reset" }], None, 10.0);
        }
        "sway" => {
            py::run(&["swaymsg", "mode", if on { "kwick-record" } else { "default" }], None, 10.0);
        }
        _ => {}
    };
    if let Err(e) = py::write_atomic(&pidfile, &format!("{me}\n")) {
        fatal(e);
    }
    action(&mut bus, true);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds as u64);
    loop {
        let now = std::time::Instant::now();
        if now >= end {
            break;
        }
        let left = end - now;
        let ts = libc::timespec { tv_sec: left.as_secs() as libc::time_t, tv_nsec: left.subsec_nanos() as libc::c_long };
        let r = unsafe { libc::sigtimedwait(&set, std::ptr::null_mut(), &ts) };
        if r > 0 {
            break;
        }
    }
    action(&mut bus, false);
    let _ = std::fs::remove_file(&pidfile);
    0
}

fn cmd_widget(paths: &Paths, args: &[String]) -> i32 {
    if args.is_empty() {
        die("usage: kwick-keys widget PLUGIN", 2);
    }
    let path = join(&paths.config, "plasma-org.kde.plasma.desktop-appletsrc");
    let Ok(text) = py::read_lossy(&path) else { die("no Plasma panel configuration", 1) };
    let mut applet: Option<String> = None;
    let mut group: Option<String> = None;
    let want = format!("plugin={}", args[0]);
    for line in py::splitlines(&text) {
        if line.starts_with('[') {
            group = applet_group(strip(line));
        } else if group.is_some() && strip(line) == want {
            applet = group.clone();
            break;
        }
    }
    let Some(applet) = applet else { die(&format!("{} isn't on a panel", args[0]), 1) };
    if Bus::default().invoke("plasmashell", &format!("activate widget {applet}")) { 0 } else { 1 }
}

fn applet_group(line: &str) -> Option<String> {
    let rest = line.strip_prefix("[Containments][")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let rest = rest[digits.len()..].strip_prefix("][Applets][")?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if id.is_empty() || &rest[id.len()..] != "]" {
        return None;
    }
    Some(id)
}

fn cmd_cycle(paths: &Paths) -> i32 {
    let cur = detect_layout(paths);
    let i = LAYOUTS.iter().position(|l| *l == cur).unwrap_or(0);
    let nxt = LAYOUTS[(i + 1) % LAYOUTS.len()];
    use std::os::unix::process::CommandExt;
    let e = Command::new("kwick-layout").arg(nxt).exec();
    fatal(e)
}

fn cmd_generate(paths: &Paths, args: &[String]) -> i32 {
    let (session, layout, _) = ctx(paths, args);
    let km = load(paths);
    match session.as_str() {
        "hyprland" => out_raw(&hypr_conf(&km, &layout)),
        "sway" => out_raw(&sway_conf(&km, &layout)),
        _ => die("generate makes Hyprland and sway includes (--session hyprland|sway)", 2),
    }
    0
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let paths = Paths::from_env();
    let code = if argv.is_empty() {
        cmd_show(&paths, &[])
    } else {
        let args = &argv[1..];
        match argv[0].as_str() {
            "-h" | "--help" | "help" => {
                out(USAGE);
                0
            }
            "show" => cmd_show(&paths, args),
            "list" => cmd_list(&paths, args),
            "set" => cmd_set(&paths, args),
            "reset" => cmd_reset(&paths, args),
            "conflicts" => cmd_conflicts(&paths, args),
            "apply" => cmd_apply(&paths, args),
            "export" => cmd_export(&paths, args),
            "import" => cmd_import(&paths, args),
            "run" => cmd_run(&paths, args),
            "check" => cmd_check(&paths, args),
            "inhibit" => cmd_inhibit(&paths, args),
            "widget" => cmd_widget(&paths, args),
            "cycle-layout" => cmd_cycle(&paths),
            "generate" => cmd_generate(&paths, args),
            _ => {
                py::err_line(USAGE);
                2
            }
        }
    };
    let _ = std::io::stdout().flush();
    std::process::exit(code);
}
