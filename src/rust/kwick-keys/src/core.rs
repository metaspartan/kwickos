use crate::chord::{Chord, caps, parse_gnome, parse_loose};
use crate::keymap::{Action, Keymap, LAYOUTS, Overrides, SESSIONS, TILING, shared};
use crate::paths::Paths;
use crate::py::{self, expanduser, join, norm, quoted_strings, splitlines, strip};
use indexmap::IndexMap;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const GNOME_CUSTOM: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
pub const GNOME_MEDIA: &str = "org.gnome.settings-daemon.plugins.media-keys";
pub const GNOME_SCHEMAS: [&str; 6] = [
    "org.gnome.desktop.wm.keybindings",
    "org.gnome.shell.keybindings",
    "org.gnome.mutter.keybindings",
    "org.gnome.mutter.wayland.keybindings",
    GNOME_MEDIA,
    "org.gnome.shell.extensions.kwick-spotlight",
];

pub fn session_name(s: &str) -> &'static str {
    match s {
        "kde" => "Plasma",
        "gnome" => "GNOME",
        "hyprland" => "Hyprland",
        _ => "sway",
    }
}

#[derive(Clone, Debug)]
pub struct Foreign {
    pub chord: Chord,
    pub raw: String,
    pub who: String,
    pub target: Option<Vec<String>>,
}

pub type RcEntries = IndexMap<(String, String), (Vec<String>, Vec<String>, String)>;

pub fn split_rc_value(value: &str) -> Vec<String> {
    let chars: Vec<char> = value.chars().collect();
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && i + 1 < chars.len() {
            let nxt = chars[i + 1];
            cur.push(match nxt {
                't' => '\t',
                's' => ' ',
                'n' => '\n',
                c => c,
            });
            i += 2;
            continue;
        }
        if ch == ',' {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
        i += 1;
    }
    parts.push(cur);
    parts
}

pub fn rc_chords(text: &str) -> Vec<String> {
    text.split('\t').map(strip).filter(|s| !s.is_empty() && s.to_lowercase() != "none").map(str::to_string).collect()
}

fn bracket_groups(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(i) = rest.find('[') {
        let after = &rest[i + 1..];
        match after.find(']') {
            Some(j) => {
                out.push(&after[..j]);
                rest = &after[j + 1..];
            }
            None => break,
        }
    }
    out
}

pub fn read_kde_rc(text: Option<&str>, path: &str) -> (RcEntries, HashMap<String, String>) {
    let owned;
    let text = match text {
        Some(t) => t,
        None => match py::read_lossy(path) {
            Ok(t) => {
                owned = t;
                &owned
            }
            Err(_) => return (IndexMap::new(), HashMap::new()),
        },
    };
    let mut entries = RcEntries::new();
    let mut names = HashMap::new();
    let mut comp: Option<String> = None;
    let mut service = false;
    for line in splitlines(text) {
        if line.starts_with('[') {
            let groups = bracket_groups(line);
            service = groups.len() == 2 && groups[0] == "services";
            comp = if service { Some(groups[1].to_string()) } else if groups.len() == 1 { Some(groups[0].to_string()) } else { None };
            continue;
        }
        let Some(c) = &comp else { continue };
        if !line.contains('=') || line.starts_with('#') {
            continue;
        }
        let (k, v) = line.split_once('=').unwrap_or((line, ""));
        let k = strip(k).to_string();
        if k == "_k_friendly_name" {
            names.insert(c.clone(), v.to_string());
            continue;
        }
        let parts = split_rc_value(v);
        if service {
            entries.insert((c.clone(), k), (rc_chords(&parts[0]), Vec::new(), c.clone()));
        } else {
            let friendly = if parts.len() > 2 { parts[2].clone() } else { k.clone() };
            let def = if parts.len() > 1 { rc_chords(&parts[1]) } else { Vec::new() };
            entries.insert((c.clone(), k), (rc_chords(&parts[0]), def, friendly));
        }
    }
    (entries, names)
}

pub fn template(value: &Value, v: Option<&str>, args: Option<&Value>) -> Value {
    match (value, v) {
        (Value::String(s), Some(v)) => {
            let arg = args.and_then(|a| a.get(v)).and_then(|x| x.as_str()).unwrap_or(v);
            Value::String(s.replace("{key}", v).replace("{arg}", arg))
        }
        _ => value.clone(),
    }
}

pub struct KdeTarget {
    pub comp: String,
    pub act: String,
    pub friendly_c: String,
    pub friendly_a: String,
    pub register: bool,
}

fn vstr(v: Option<&Value>) -> Option<String> {
    v.map(|x| match x {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    })
}

pub fn kde_target(t: &Value, a: &Action, v: Option<&str>) -> Option<KdeTarget> {
    let o = t.as_object()?;
    if o.contains_key("service") {
        let mut name = vstr(o.get("service")).unwrap_or_default();
        if py::truthy(o.get("own")) {
            if let Some(v) = v {
                let keep = name.chars().count().saturating_sub(8);
                name = name.chars().take(keep).collect::<String>() + "-" + v + ".desktop";
            }
        }
        return Some(KdeTarget {
            comp: name,
            act: "_launch".to_string(),
            friendly_c: vstr(o.get("friendly")).unwrap_or_else(|| a.title.clone()),
            friendly_a: format!("Launch {}", a.title),
            register: true,
        });
    }
    let act = o.get("action")?;
    let act = match act {
        Value::Object(m) => m.get(v?).cloned()?,
        other => template(other, v, None),
    };
    if act.is_null() {
        return None;
    }
    let comp = vstr(o.get("component")).unwrap_or_default();
    Some(KdeTarget {
        friendly_c: vstr(o.get("friendly")).unwrap_or_else(|| comp.clone()),
        comp,
        act: vstr(Some(&act)).unwrap_or_default(),
        friendly_a: a.title.clone(),
        register: false,
    })
}

pub fn gnome_target(t: &Value, v: Option<&str>) -> Value {
    let mut t = t;
    if let (Some(v), Some(o)) = (v, t.as_object()) {
        if let Some(x) = o.get(v) {
            t = x;
        }
    }
    if let Some(o) = t.as_object() {
        if o.contains_key("schema") {
            return json!({"schema": o["schema"].clone(), "key": template(o.get("key").unwrap_or(&Value::Null), v, None)});
        }
    }
    t.clone()
}

pub fn schema_key(gt: &Value) -> Option<(String, String)> {
    let o = gt.as_object()?;
    if !o.contains_key("schema") {
        return None;
    }
    Some((vstr(o.get("schema")).unwrap_or_default(), vstr(o.get("key")).unwrap_or_default()))
}

pub fn tiling_target(t: &Value, v: Option<&str>) -> String {
    let r = match t {
        Value::Object(o) => template(o.get("do").unwrap_or(&Value::Null), v, o.get("args")),
        other => template(other, v, None),
    };
    match r {
        Value::String(s) => s,
        other => other.to_string(),
    }
}

pub fn partition<'a>(s: &'a str, sep: &str) -> (&'a str, &'a str) {
    match s.find(sep) {
        Some(i) => (&s[..i], &s[i + sep.len()..]),
        None => (s, ""),
    }
}

pub fn hypr_sig(dispatcher: &str, arg: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in strip(arg).chars() {
        if py::is_space(c) {
            space = true;
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    format!("{},{}", strip(dispatcher), out)
}

pub fn hypr_entries(km: &Keymap, layout: &str) -> Vec<(Chord, String)> {
    let mut out = Vec::new();
    for a in &km.actions {
        if !a.available("hyprland", layout) || a.fixed {
            continue;
        }
        let t = a.target("hyprland", layout).unwrap_or(Value::Null);
        for c in km.chords(a, "hyprland", layout) {
            for v in a.values() {
                let tt = tiling_target(&t, v);
                let (d, arg) = partition(&tt, ",");
                out.push((c.expand_opt(v), hypr_sig(d, arg)));
            }
        }
    }
    out
}

pub fn hypr_lines(km: &Keymap, layout: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for (c, sig) in hypr_entries(km, layout) {
        let (mods, k) = c.hypr();
        let (d, arg) = partition(&sig, ",");
        lines.push(if !arg.is_empty() { format!("bind = {mods}, {k}, {d}, {arg}") } else { format!("bind = {mods}, {k}, {d},") });
    }
    lines
}

pub fn hypr_conf(km: &Keymap, layout: &str) -> String {
    let mut lines = hypr_lines(km, layout);
    for l in ["", "submap = kwick-record", "bind = SUPER CTRL ALT SHIFT, F24, submap, reset", "submap = reset"] {
        lines.push(l.to_string());
    }
    lines.join("\n") + "\n"
}

pub fn sway_conf(km: &Keymap, layout: &str) -> String {
    let mut lines = Vec::new();
    for a in &km.actions {
        if !a.available("sway", layout) || a.fixed {
            continue;
        }
        let t = a.target("sway", layout).unwrap_or(Value::Null);
        for c in km.chords(a, "sway", layout) {
            for v in a.values() {
                lines.push(format!("bindsym {} {}", c.expand_opt(v).sway(), tiling_target(&t, v)));
            }
        }
    }
    for l in ["", "mode \"kwick-record\" {", "  bindsym Mod4+Ctrl+Mod1+Shift+F24 mode default", "}"] {
        lines.push(l.to_string());
    }
    lines.join("\n") + "\n"
}

pub fn gnome_grabs(km: &Keymap, layout: &str) -> Value {
    let mut out = Map::new();
    for a in &km.actions {
        if let Some(Value::Object(t)) = a.raw.get("gnome") {
            if let Some(g) = t.get("grab") {
                let key = vstr(Some(g)).unwrap_or_default();
                let v = if a.available("gnome", layout) {
                    km.chords(a, "gnome", layout).iter().map(|c| Value::String(c.gnome())).collect()
                } else {
                    Vec::new()
                };
                out.insert(key, Value::Array(v));
            }
        }
    }
    Value::Object(out)
}

pub fn gsettings_get(schema: &str, k: &str) -> Option<String> {
    let (code, out) = py::run(&["gsettings", "get", schema, k], None, 10.0);
    if code != 0 {
        return None;
    }
    Some(strip(&out).to_string())
}

pub fn gvariant_strings(text: Option<&str>) -> Vec<String> {
    match text {
        None => Vec::new(),
        Some(t) => quoted_strings(t).into_iter().map(|m| m.replace("\\'", "'")).collect(),
    }
}

pub fn gvariant_list(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_string();
    }
    let parts: Vec<String> = items.iter().map(|i| format!("'{}'", i.replace('\\', "\\\\").replace('\'', "\\'"))).collect();
    format!("[{}]", parts.join(", "))
}

pub fn gvariant_one(item: &str) -> String {
    let l = gvariant_list(&[item.to_string()]);
    l[1..l.len() - 1].to_string()
}

pub type GnomeValues = IndexMap<(String, String), Vec<String>>;

pub fn gnome_all() -> GnomeValues {
    let mut out = GnomeValues::new();
    for schema in GNOME_SCHEMAS {
        let (code, text) = py::run(&["gsettings", "list-recursively", schema], None, 10.0);
        if code != 0 {
            continue;
        }
        for line in splitlines(&text) {
            let parts: Vec<&str> = line.splitn(3, ' ').collect();
            if parts.len() < 3 || parts[0] != schema {
                continue;
            }
            let val = parts[2];
            if val.starts_with('[') || val.starts_with("@as") || val.starts_with('\'') {
                let accels = gvariant_strings(Some(val));
                if !accels.is_empty() && accels.iter().all(|s| s.contains('<') || s.chars().count() > 1) {
                    out.insert((schema.to_string(), parts[1].to_string()), accels);
                }
            }
        }
    }
    let custom = gsettings_get(GNOME_MEDIA, "custom-keybindings");
    for path in gvariant_strings(custom.as_deref()) {
        if path.contains("/kwick-keys-") {
            continue;
        }
        let rel = format!("{GNOME_MEDIA}.custom-keybinding:{path}");
        let b = gvariant_strings(gsettings_get(&rel, "binding").as_deref());
        let name = gvariant_strings(gsettings_get(&rel, "name").as_deref());
        if !b.is_empty() {
            let n = name.first().cloned().unwrap_or_else(|| path.clone());
            out.insert((format!("custom:{path}"), n), b);
        }
    }
    out
}

pub fn hypr_all() -> Value {
    let (code, out) = py::run(&["hyprctl", "binds", "-j"], None, 10.0);
    if code != 0 {
        return json!([]);
    }
    serde_json::from_str(&out).unwrap_or(json!([]))
}

pub fn sway_config_text(config: &str) -> String {
    let mut text = String::new();
    let mut seen = HashSet::new();
    fn load(path: &str, text: &mut String, seen: &mut HashSet<String>) {
        let path = expanduser(path);
        if seen.contains(&path) || py::basename(&path) == "kwick-keys.conf" {
            return;
        }
        seen.insert(path.clone());
        let Ok(body) = py::read_lossy(&path) else { return };
        for line in splitlines(&body) {
            let t = line.trim_start_matches(py::is_space);
            if let Some(rest) = t.strip_prefix("include") {
                if rest.starts_with(py::is_space) {
                    let r = rest.trim_start_matches(py::is_space);
                    let tok: String = r.chars().take_while(|c| !py::is_space(*c)).collect();
                    if !tok.is_empty() {
                        load(&tok, text, seen);
                        continue;
                    }
                }
            }
            text.push_str(line);
            text.push('\n');
        }
    }
    load(&join(&join(config, "sway"), "config"), &mut text, &mut seen);
    text
}

fn py_str(v: Option<&Value>) -> String {
    match v {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) => "None".to_string(),
        Some(Value::Bool(b)) => if *b { "True".to_string() } else { "False".to_string() },
        Some(other) => other.to_string(),
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn match_set(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("set")?;
    if !rest.starts_with(py::is_space) {
        return None;
    }
    let rest = rest.trim_start_matches(py::is_space);
    let r = rest.strip_prefix('$')?;
    let name: String = r.chars().take_while(|c| is_word(*c)).collect();
    if name.is_empty() {
        return None;
    }
    let after = &r[name.len()..];
    if !after.starts_with(py::is_space) {
        return None;
    }
    let after = after.trim_start_matches(py::is_space);
    let val: String = after.chars().take_while(|c| !py::is_space(*c)).collect();
    if val.is_empty() {
        return None;
    }
    Some((format!("${name}"), val))
}

fn match_bindsym(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("bindsym")?;
    if !rest.starts_with(py::is_space) {
        return None;
    }
    let rest = rest.trim_start_matches(py::is_space);
    let mut toks: Vec<(&str, &str)> = Vec::new();
    let mut s = rest;
    while !s.is_empty() {
        let end = s.find(py::is_space).unwrap_or(s.len());
        let tok = &s[..end];
        let after = &s[end..];
        let next = after.trim_start_matches(py::is_space);
        toks.push((tok, &after[..after.len() - next.len()]));
        s = next;
    }
    let mut flags = 0;
    while flags < toks.len() && toks[flags].0.starts_with("--") && toks[flags].0.chars().count() > 2 && !toks[flags].1.is_empty() {
        flags += 1;
    }
    for k in (0..=flags).rev() {
        if k >= toks.len() {
            continue;
        }
        if toks[k].1.is_empty() {
            continue;
        }
        let mut cmd = String::new();
        for (i, (t, sp)) in toks.iter().enumerate().skip(k + 1) {
            cmd.push_str(t);
            if i + 1 < toks.len() {
                cmd.push_str(sp);
            }
        }
        return Some((toks[k].0.to_string(), cmd));
    }
    None
}

pub struct ForeignInput<'a> {
    pub kde_text: Option<&'a str>,
    pub gnome_values: Option<&'a GnomeValues>,
    pub hypr_binds: Option<&'a Value>,
    pub sway_text: Option<&'a str>,
}

impl ForeignInput<'_> {
    pub fn live() -> Self {
        ForeignInput { kde_text: None, gnome_values: None, hypr_binds: None, sway_text: None }
    }
}

pub fn foreign_bindings(km: &Keymap, paths: &Paths, session: &str, layout: &str, input: &ForeignInput) -> Option<Vec<Foreign>> {
    let mut mine: HashSet<(String, String)> = HashSet::new();
    for a in &km.actions {
        if !a.available(session, layout) || a.fixed {
            continue;
        }
        let t = a.target(session, layout).unwrap_or(Value::Null);
        for v in a.values() {
            if session == "kde" {
                if let Some(kt) = kde_target(&t, a, v) {
                    mine.insert((kt.comp, kt.act));
                }
            } else if session == "gnome" {
                if let Some(sk) = schema_key(&gnome_target(&t, v)) {
                    mine.insert(sk);
                }
            }
        }
    }
    let mut out: Vec<(Option<Chord>, String, String, Option<Vec<String>>)> = Vec::new();
    if session == "kde" {
        let (entries, names) = read_kde_rc(input.kde_text, &paths.kde_rc);
        for ((comp, act), (active, _, friendly)) in &entries {
            if mine.contains(&(comp.clone(), act.clone())) || comp.starts_with("kwick-keys-") {
                continue;
            }
            for s in active {
                let cname = names.get(comp).cloned().unwrap_or_else(|| comp.clone());
                let cname = cname.split(',').next().unwrap_or("").to_string();
                let f = if friendly.is_empty() { act.clone() } else { friendly.clone() };
                out.push((parse_loose(s), s.clone(), format!("{f} ({cname})"), Some(vec!["kde".to_string(), comp.clone(), act.clone()])));
            }
        }
    } else if session == "gnome" {
        let owned;
        let values = match input.gnome_values {
            Some(v) => v,
            None => {
                owned = gnome_all();
                &owned
            }
        };
        for ((schema, k), accels) in values {
            if mine.contains(&(schema.clone(), k.clone())) || schema.contains("kwick-keys-") {
                continue;
            }
            let where_ = if schema.starts_with("custom:") { "custom".to_string() } else { schema.rsplit('.').next().unwrap_or("").to_string() };
            for s in accels {
                out.push((parse_gnome(s), s.clone(), format!("{} ({})", k.replace('-', " "), where_), Some(vec!["gnome".to_string(), schema.clone(), k.clone()])));
            }
        }
    } else if session == "hyprland" {
        let ours: HashSet<(String, String)> = hypr_entries(km, layout).into_iter().map(|(c, d)| (c.to_string(), d)).collect();
        let owned;
        let binds = match input.hypr_binds {
            Some(b) => b,
            None => {
                owned = hypr_all();
                &owned
            }
        };
        let list: Vec<&Value> = match binds {
            Value::Array(a) => a.iter().collect(),
            Value::Object(o) if o.is_empty() => Vec::new(),
            Value::Object(_) | Value::String(_) => return None,
            _ => return None,
        };
        for b in list {
            let o = b.as_object()?;
            let low = norm(&py_str(Some(o.get("key").unwrap_or(&json!("")))));
            let Some(k) = crate::chord::alias(&low) else { continue };
            if py::truthy(o.get("mouse")) || py::truthy(o.get("submap")) {
                continue;
            }
            let mask = match o.get("modmask") {
                Some(Value::Number(n)) => n.as_i64()?,
                Some(Value::Bool(b)) => *b as i64,
                None => 0,
                _ => return None,
            };
            let mut mods = 0u8;
            for (bit, m) in [(1i64, 3usize), (4, 1), (8, 2), (64, 0)] {
                if mask & bit != 0 {
                    mods |= 1 << m;
                }
            }
            let c = Chord::new(mods, k);
            let disp = o.get("dispatcher").map(|v| v.as_str().map(str::to_string)).unwrap_or(Some(String::new()))?;
            let arg = o.get("arg").map(|v| v.as_str().map(str::to_string)).unwrap_or(Some(String::new()))?;
            if ours.contains(&(c.to_string(), hypr_sig(&disp, &arg))) {
                continue;
            }
            out.push((Some(c), c.to_string(), strip(&format!("{disp} {arg}")).to_string(), None));
        }
    } else if session == "sway" {
        let owned;
        let text = match input.sway_text {
            Some(t) => t,
            None => {
                owned = sway_config_text(&paths.config);
                &owned
            }
        };
        let mut variables: IndexMap<String, String> = IndexMap::new();
        variables.insert("$mod".to_string(), "Mod4".to_string());
        let mut depth: i64 = 0;
        for line in splitlines(text) {
            let line = strip(line);
            if let Some((k, v)) = match_set(line) {
                variables.insert(k, v);
                continue;
            }
            if line.ends_with('{') {
                depth += 1;
                continue;
            }
            if line == "}" {
                depth = (depth - 1).max(0);
                continue;
            }
            let Some((combo, cmd)) = match_bindsym(line) else { continue };
            if depth != 0 {
                continue;
            }
            let mut combo = combo;
            for (var, val) in &variables {
                combo = combo.replace(var.as_str(), val);
            }
            out.push((parse_loose(&combo), combo.clone(), strip(&cmd).to_string(), None));
        }
    }
    Some(out.into_iter().filter_map(|(c, raw, who, target)| c.map(|chord| Foreign { chord, raw, who, target })).collect())
}

fn agent_stop_binding(target: &Option<Vec<String>>, text: &str) -> bool {
    if let Some(t) = target {
        if !t.is_empty() && t[0] == "kde" {
            return t[1..] == ["kwin".to_string(), "KwickAgentsStop".to_string()];
        }
    }
    text.contains("kwick-agents") && text.contains("control stop")
}

pub fn conflicts(km: &Keymap, session: &str, layout: &str, foreign: &[Foreign], overrides: Option<&Overrides>, only: Option<&str>) -> Vec<Map<String, Value>> {
    let ov = overrides.unwrap_or(&km.overrides);
    let mut table: IndexMap<Chord, Vec<(&Action, Option<&str>)>> = IndexMap::new();
    for (c, a, v) in km.expanded_with(ov, session, layout) {
        table.entry(c).or_default().push((a, v));
    }
    let mut found = Vec::new();
    for (c, users) in &table {
        let mut ids: Vec<(&Action, Option<&str>)> = Vec::new();
        for (a, v) in users {
            if !ids.iter().any(|(x, _)| x.id == a.id) {
                ids.push((a, *v));
            }
        }
        if ids.len() > 1 {
            for (a, _) in &ids {
                if only.is_some_and(|o| a.id != o) {
                    continue;
                }
                for (b, _) in &ids {
                    if b.id != a.id && !shared(a, b) {
                        let mut m = Map::new();
                        m.insert("action".into(), json!(a.id));
                        m.insert("chord".into(), json!(c.to_string()));
                        m.insert("with".into(), json!(b.title));
                        m.insert("withId".into(), json!(b.id));
                        m.insert("kind".into(), json!("kwick"));
                        m.insert("session".into(), json!(session));
                        m.insert("layout".into(), json!(layout));
                        found.push(m);
                    }
                }
            }
        }
    }
    for f in foreign {
        let Some(users) = table.get(&f.chord) else { continue };
        for (a, _) in users {
            if only.is_some_and(|o| a.id != o) {
                continue;
            }
            if (a.id == "agents.stop" || a.shares() == Some("agents.stop")) && agent_stop_binding(&f.target, &f.who) {
                continue;
            }
            let mut m = Map::new();
            m.insert("action".into(), json!(a.id));
            m.insert("chord".into(), json!(f.chord.to_string()));
            m.insert("with".into(), json!(f.who));
            m.insert("kind".into(), json!(session));
            m.insert("native".into(), json!(f.raw));
            m.insert("target".into(), match &f.target {
                Some(t) => json!(t),
                None => Value::Null,
            });
            m.insert("session".into(), json!(session));
            m.insert("layout".into(), json!(layout));
            found.push(m);
        }
    }
    found
}

pub fn all_internal(km: &Keymap, overrides: &Overrides, only: &str, session: &str, layout: &str) -> Vec<Map<String, Value>> {
    let mut out: IndexMap<(String, String), Map<String, Value>> = IndexMap::new();
    for s in SESSIONS {
        for l in LAYOUTS {
            for x in conflicts(km, s, l, &[], Some(overrides), Some(only)) {
                let k = (x["chord"].as_str().unwrap_or("").to_string(), x["withId"].as_str().unwrap_or("").to_string());
                let e = out.entry(k).or_insert_with(|| {
                    let mut m = x.clone();
                    m.insert("where".into(), json!([]));
                    m
                });
                if (s, l) == (session, layout) {
                    e.insert("session".into(), json!(s));
                    e.insert("layout".into(), json!(l));
                    e.insert("here".into(), json!(true));
                }
                let name = session_name(s);
                if let Some(Value::Array(w)) = e.get_mut("where") {
                    if !w.iter().any(|x| x.as_str() == Some(name)) {
                        w.push(json!(name));
                    }
                }
            }
        }
    }
    out.into_values().collect()
}

pub fn describe(x: &Map<String, Value>) -> String {
    let chord = x["chord"].as_str().unwrap_or("");
    let with = x["with"].as_str().unwrap_or("");
    if x.get("kind").and_then(|v| v.as_str()) != Some("kwick") || py::truthy(x.get("here")) {
        return format!("{chord} is used by {with}");
    }
    let w: Vec<&str> = x["where"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
    format!("{chord} is used by {with} in {}", w.join(", "))
}

pub fn runnable(a: &Action, session: &str, layout: &str) -> bool {
    if a.fixed || !a.available(session, layout) {
        return false;
    }
    let t = a.target(session, layout);
    if !a.command.is_empty() {
        return true;
    }
    if session == "kde" {
        return t.as_ref().and_then(|t| t.as_object()).is_some_and(|o| o.contains_key("component"));
    }
    TILING.contains(&session)
}

pub fn each_kind(values: &[String]) -> &'static str {
    if !values.is_empty() && values.iter().all(|v| crate::chord::EACH_ARROWS.contains(&v.as_str())) { "arrows" } else { "digits" }
}

pub fn accent(paths: &Paths, session: &str) -> String {
    if session == "gnome" {
        let name = gvariant_strings(gsettings_get("org.gnome.desktop.interface", "accent-color").as_deref());
        if let Some(n) = name.first() {
            return match n.as_str() {
                "blue" => "#0a84ff",
                "purple" => "#bf5af2",
                "pink" => "#ff375f",
                "red" => "#ff453a",
                "orange" => "#ff9f0a",
                "yellow" => "#ffd60a",
                "green" => "#30d158",
                "slate" => "#98989d",
                "teal" => "#40c8e0",
                _ => "",
            }
            .to_string();
        }
    }
    let Ok(text) = py::read_lossy(&join(&paths.config, "kdeglobals")) else { return String::new() };
    let mut group = String::new();
    for raw in text.split_inclusive('\n') {
        let line = strip(raw);
        if line.starts_with('[') {
            group = line.to_string();
        } else if group == "[General]" && line.starts_with("AccentColor=") {
            let val = partition(line, "=").1;
            let mut rgb = Vec::new();
            for x in val.split(',').take(3) {
                match py::parse_int(x) {
                    Some(n) => rgb.push(n),
                    None => return String::new(),
                }
            }
            if rgb.len() == 3 && rgb.iter().all(|x| (0..=255).contains(x)) {
                return format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
            }
        }
    }
    String::new()
}

pub fn appearance(paths: &Paths) -> &'static str {
    match py::read_text(&join(&join(&paths.config, "kwick"), "appearance")) {
        Ok(t) => if strip(&t) == "light" { "light" } else { "dark" },
        Err(_) => "dark",
    }
}

pub fn payload(km: &Keymap, paths: &Paths, session: &str, layout: &str, foreign: &[Foreign], with_conflicts: bool) -> Value {
    let found = if with_conflicts { conflicts(km, session, layout, foreign, None, None) } else { Vec::new() };
    let mut actions = Vec::new();
    let mut used = HashSet::new();
    for a in &km.actions {
        if !a.available(session, layout) {
            continue;
        }
        let chords = km.chords(a, session, layout);
        let label = a.label();
        used.insert(a.category.clone());
        let mut m = Map::new();
        m.insert("id".into(), json!(a.id));
        m.insert("title".into(), json!(a.title));
        m.insert("subtitle".into(), a.subtitle.clone());
        m.insert("category".into(), json!(a.category));
        m.insert("keywords".into(), a.keywords.clone());
        m.insert("chords".into(), json!(chords.iter().map(|c| c.to_string()).collect::<Vec<_>>()));
        m.insert("defaults".into(), json!(a.defaults(session, layout).iter().map(|c| c.to_string()).collect::<Vec<_>>()));
        m.insert("caps".into(), json!(chords.iter().map(|c| caps(c, layout, label.as_deref())).collect::<Vec<_>>()));
        m.insert("custom".into(), json!(km.custom(a)));
        m.insert("fixed".into(), json!(a.fixed));
        m.insert("each".into(), json!(a.each));
        m.insert("eachKind".into(), json!(if a.each.is_empty() { "" } else { each_kind(&a.each) }));
        m.insert("runnable".into(), json!(runnable(a, session, layout)));
        m.insert("conflicts".into(), Value::Array(found.iter().filter(|x| x["action"].as_str() == Some(a.id.as_str())).map(|x| Value::Object(x.clone())).collect()));
        actions.push(Value::Object(m));
    }
    let cats: Vec<Value> = km.categories.iter().filter(|(c, _)| used.contains(c)).map(|(c, t)| json!({"id": c, "title": t})).collect();
    let mut out = Map::new();
    out.insert("session".into(), json!(session));
    out.insert("layout".into(), json!(layout));
    out.insert("appearance".into(), json!(appearance(paths)));
    out.insert("accent".into(), json!(accent(paths, session)));
    out.insert("categories".into(), Value::Array(cats));
    out.insert("actions".into(), Value::Array(actions));
    Value::Object(out)
}
