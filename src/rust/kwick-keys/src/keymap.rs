use crate::chord::{Chord, ChordError, parse};
use crate::paths::Paths;
use crate::py::{self, join, truthy};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub const SESSIONS: [&str; 4] = ["kde", "gnome", "hyprland", "sway"];
pub const LAYOUTS: [&str; 3] = ["macos", "windows", "linux"];
pub const TILING: [&str; 2] = ["hyprland", "sway"];

pub type Overrides = BTreeMap<String, Vec<Chord>>;

pub fn session_group(session: &str) -> &str {
    if TILING.contains(&session) { "tiling" } else { session }
}

pub fn resolve<'a>(table: &'a Map<String, Value>, session: &str, layout: &str) -> Option<&'a Value> {
    let group = session_group(session);
    for k in [format!("{session}/{layout}"), format!("{group}/{layout}"), session.to_string(), group.to_string(), layout.to_string(), "*".to_string()] {
        if let Some(v) = table.get(&k) {
            return Some(v);
        }
    }
    None
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).collect(),
        Some(Value::String(s)) => s.chars().map(|c| c.to_string()).collect(),
        _ => Vec::new(),
    }
}

fn chord_strs(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

pub struct Action {
    pub raw: Map<String, Value>,
    pub id: String,
    pub title: String,
    pub subtitle: Value,
    pub category: String,
    pub keywords: Value,
    pub command: String,
    pub each: Vec<String>,
    pub each_label: String,
    pub fixed: bool,
    pub layouts: Vec<String>,
    pub sessions: Vec<String>,
    pub keys: Map<String, Value>,
    pub data_home: String,
    pub data_dirs: Vec<String>,
    services: RefCell<HashMap<String, bool>>,
}

impl Action {
    fn new(raw: &Map<String, Value>, categories: &[String], paths: &Paths) -> Result<Action, String> {
        let s = |k: &str| raw.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let id = s("id").ok_or("KeyError: 'id'")?;
        let title = s("title").ok_or("KeyError: 'title'")?;
        let category = s("category").unwrap_or_else(|| "system".to_string());
        if !categories.contains(&category) {
            return Err(format!("{id}: unknown category {category}"));
        }
        let mut sessions = Vec::new();
        let sess = if raw.contains_key("sessions") { str_list(raw.get("sessions")) } else { SESSIONS.iter().map(|x| x.to_string()).collect() };
        for x in sess {
            if x == "tiling" {
                sessions.extend(TILING.iter().map(|t| t.to_string()));
            } else {
                sessions.push(x);
            }
        }
        let a = Action {
            raw: raw.clone(),
            id,
            title,
            subtitle: raw.get("subtitle").cloned().unwrap_or(json!("")),
            category,
            keywords: raw.get("keywords").cloned().unwrap_or(json!("")),
            command: s("command").unwrap_or_default(),
            each: str_list(raw.get("each")),
            each_label: s("eachLabel").unwrap_or_default(),
            fixed: truthy(raw.get("fixed")),
            layouts: if raw.contains_key("layouts") { str_list(raw.get("layouts")) } else { LAYOUTS.iter().map(|x| x.to_string()).collect() },
            sessions,
            keys: raw.get("keys").and_then(|v| v.as_object()).cloned().unwrap_or_default(),
            data_home: paths.data_home.clone(),
            data_dirs: paths.data_dirs.clone(),
            services: RefCell::new(HashMap::new()),
        };
        for chords in a.keys.values() {
            for c in chord_strs(Some(chords)) {
                parse(&c, a.each_opt()).map_err(|e| e.0)?;
            }
        }
        Ok(a)
    }

    pub fn each_opt(&self) -> Option<&[String]> {
        if self.each.is_empty() { None } else { Some(&self.each) }
    }

    pub fn label(&self) -> Option<String> {
        if self.each.is_empty() {
            return None;
        }
        if self.each_label == "arrows" {
            return Some(if self.each.iter().all(|v| v == "Left" || v == "Right") { "←→".to_string() } else { "Arrows".to_string() });
        }
        Some(if self.each_label.is_empty() { "#".to_string() } else { self.each_label.clone() })
    }

    pub fn available(&self, session: &str, layout: &str) -> bool {
        if !self.sessions.iter().any(|s| s == session) || !self.layouts.iter().any(|l| l == layout) {
            return false;
        }
        self.fixed || self.target(session, layout).is_some()
    }

    pub fn service_exists(&self, name: &str) -> bool {
        if let Some(v) = self.services.borrow().get(name) {
            return *v;
        }
        let mut dirs = vec![self.data_home.clone()];
        dirs.extend(self.data_dirs.iter().cloned());
        let found = dirs.iter().filter(|d| !d.is_empty()).any(|d| Path::new(&join(&join(d, "applications"), name)).exists());
        self.services.borrow_mut().insert(name.to_string(), found);
        found
    }

    pub fn target(&self, session: &str, layout: &str) -> Option<Value> {
        let mut t: Option<Value> = None;
        for k in [format!("{session}/{layout}"), session.to_string()] {
            if let Some(v) = self.raw.get(&k) {
                t = Some(v.clone());
                break;
            }
        }
        if t.as_ref().is_none_or(|v| v.is_null()) {
            if let Some(v) = self.raw.get(session_group(session)) {
                t = Some(v.clone());
            }
        }
        if t.as_ref().is_some_and(|v| v.is_null()) {
            t = None;
        }
        if let Some(Value::Object(o)) = &t {
            if session == "kde" && o.contains_key("service") && !self.command.is_empty() {
                let name = o.get("service").and_then(|v| v.as_str()).unwrap_or("");
                if !self.service_exists(name) {
                    t = None;
                }
            }
        }
        if t.is_none() && !self.command.is_empty() {
            t = match session {
                "kde" => Some(json!({"service": format!("kwick-keys-{}.desktop", self.id.replace('.', "-")), "own": true})),
                "gnome" => Some(json!({"custom": true})),
                "hyprland" => Some(Value::String(format!("exec, {}", self.command))),
                "sway" => Some(Value::String(format!("exec {}", self.command))),
                _ => None,
            };
        }
        t
    }

    pub fn defaults(&self, session: &str, layout: &str) -> Vec<Chord> {
        chord_strs(resolve(&self.keys, session, layout)).iter().filter_map(|c| parse(c, self.each_opt()).ok()).collect()
    }

    pub fn values(&self) -> Vec<Option<&str>> {
        if self.each.is_empty() { vec![None] } else { self.each.iter().map(|v| Some(v.as_str())).collect() }
    }

    pub fn shares(&self) -> Option<&str> {
        self.raw.get("shares").and_then(|v| v.as_str())
    }
}

pub fn shared(a: &Action, b: &Action) -> bool {
    a.shares() == Some(b.id.as_str()) || b.shares() == Some(a.id.as_str())
}

pub struct Keymap {
    pub categories: Vec<(String, Value)>,
    pub actions: Vec<Action>,
    pub by_id: HashMap<String, usize>,
    pub user_file: String,
    pub overrides: Overrides,
}

impl Keymap {
    pub fn load(paths: &Paths) -> Result<Keymap, String> {
        Self::load_from(&paths.data, &paths.user_file, paths)
    }

    pub fn load_from(data_dir: &str, user_file: &str, paths: &Paths) -> Result<Keymap, String> {
        let raw = py::read_json(&join(data_dir, "defaults.json")).ok_or_else(|| format!("can't read {data_dir}/defaults.json"))?;
        let cats = raw.get("categories").and_then(|v| v.as_array()).ok_or("KeyError: 'categories'")?;
        let mut categories = Vec::new();
        for c in cats {
            let id = c.get("id").and_then(|v| v.as_str()).ok_or("KeyError: 'id'")?.to_string();
            let title = c.get("title").cloned().ok_or("KeyError: 'title'")?;
            categories.push((id, title));
        }
        let cat_ids: Vec<String> = categories.iter().map(|c| c.0.clone()).collect();
        let mut actions = Vec::new();
        for a in raw.get("actions").and_then(|v| v.as_array()).ok_or("KeyError: 'actions'")? {
            let o = a.as_object().ok_or("TypeError: action is not an object")?;
            actions.push(Action::new(o, &cat_ids, paths)?);
        }
        let mut by_id = HashMap::new();
        for (i, a) in actions.iter().enumerate() {
            by_id.insert(a.id.clone(), i);
        }
        let mut km = Keymap { categories, actions, by_id, user_file: user_file.to_string(), overrides: BTreeMap::new() };
        let user = py::read_json(user_file).unwrap_or(json!({}));
        if let Some(Value::Object(b)) = user.as_object().and_then(|u| u.get("bindings")) {
            for (aid, chords) in b {
                let Some(&i) = km.by_id.get(aid) else { continue };
                let a = &km.actions[i];
                let Some(list) = chords.as_array() else { continue };
                if a.fixed || !list.iter().all(|c| c.is_string()) {
                    continue;
                }
                let parsed: Result<Vec<Chord>, ChordError> = list.iter().map(|c| parse(c.as_str().unwrap_or(""), a.each_opt())).collect();
                if let Ok(p) = parsed {
                    km.overrides.insert(aid.clone(), p);
                }
            }
        }
        Ok(km)
    }

    pub fn find(&self, aid: &str) -> Option<&Action> {
        self.by_id.get(aid).map(|i| &self.actions[*i])
    }

    pub fn chords_with(&self, ov: &Overrides, a: &Action, session: &str, layout: &str) -> Vec<Chord> {
        match ov.get(&a.id) {
            Some(c) => c.clone(),
            None => a.defaults(session, layout),
        }
    }

    pub fn chords(&self, a: &Action, session: &str, layout: &str) -> Vec<Chord> {
        self.chords_with(&self.overrides, a, session, layout)
    }

    pub fn custom(&self, a: &Action) -> bool {
        self.overrides.contains_key(&a.id)
    }

    pub fn bindings_json(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in &self.overrides {
            m.insert(k.clone(), Value::Array(v.iter().map(|c| Value::String(c.to_string())).collect()));
        }
        Value::Object(m)
    }

    pub fn save(&self) -> std::io::Result<()> {
        let data = json!({"version": 1, "bindings": self.bindings_json()});
        py::write_atomic(&self.user_file, &(py::indented(&data, 2, false, false) + "\n"))
    }

    pub fn expanded_with<'a>(&'a self, ov: &Overrides, session: &str, layout: &str) -> Vec<(Chord, &'a Action, Option<&'a str>)> {
        let mut out = Vec::new();
        for a in &self.actions {
            if !a.available(session, layout) {
                continue;
            }
            for c in self.chords_with(ov, a, session, layout) {
                for v in a.values() {
                    out.push((c.expand_opt(v), a, v));
                }
            }
        }
        out
    }

    pub fn expanded<'a>(&'a self, session: &str, layout: &str) -> Vec<(Chord, &'a Action, Option<&'a str>)> {
        self.expanded_with(&self.overrides, session, layout)
    }
}
