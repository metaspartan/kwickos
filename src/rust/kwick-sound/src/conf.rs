use crate::pyjson;
use crate::util::{join, read_text, write_text};
use serde_json::{Map, Value};
use std::sync::OnceLock;

pub struct Paths {
    pub config: String,
    pub data_home: String,
    pub runtime: String,
    pub sounds: String,
    pub spa: String,
    pub session: String,
    pub conf: String,
    pub devices: String,
    pub filters: String,
    pub wp_devices: String,
    pub wp_ducking: String,
    pub level: String,
    pub wait_pid: String,
    pub meter_pid: String,
    pub filters_pid: String,
    pub recording: String,
}

fn env_or(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(v) if !v.is_empty() => Some(v),
        _ => None,
    }
}

fn home() -> String {
    if let Ok(h) = std::env::var("HOME") {
        return h;
    }
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if !pw.is_null() && !(*pw).pw_dir.is_null() {
            return std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned();
        }
    }
    "~".into()
}

fn tempdir() -> String {
    for k in ["TMPDIR", "TEMP", "TMP"] {
        if let Some(v) = env_or(k) {
            if std::fs::metadata(&v).map(|m| m.is_dir()).unwrap_or(false) {
                return v;
            }
        }
    }
    "/tmp".into()
}

pub fn p() -> &'static Paths {
    static P: OnceLock<Paths> = OnceLock::new();
    P.get_or_init(|| {
        let h = home();
        let config = env_or("XDG_CONFIG_HOME").unwrap_or_else(|| join(&h, ".config"));
        let data_home = env_or("XDG_DATA_HOME").unwrap_or_else(|| join(&join(&h, ".local"), "share"));
        let runtime = env_or("XDG_RUNTIME_DIR").unwrap_or_else(tempdir);
        let sounds = std::env::var("KWICK_SOUND_SOUNDS").unwrap_or_else(|_| "/usr/share/sounds".into());
        let spa = std::env::var("KWICK_SOUND_SPA").unwrap_or_default();
        let session = std::env::var("KWICK_SOUND_SESSION").unwrap_or_else(|_| "/usr/lib/kwick/pipewire-session".into());
        let kw = join(&config, "kwick");
        let wp_dir = join(&join(&config, "wireplumber"), "wireplumber.conf.d");
        Paths {
            conf: join(&kw, "sound"),
            devices: join(&kw, "sound-devices.json"),
            filters: join(&kw, "sound-filters.conf"),
            wp_devices: join(&wp_dir, "60-kwick-devices.conf"),
            wp_ducking: join(&wp_dir, "60-kwick-ducking.conf"),
            level: join(&runtime, "kwick-sound-level"),
            wait_pid: join(&runtime, "kwick-sound-wait.pid"),
            meter_pid: join(&runtime, "kwick-sound-meter.pid"),
            filters_pid: join(&runtime, "kwick-sound-filters.pid"),
            recording: join(&runtime, "kwick-sound-test.wav"),
            config,
            data_home,
            runtime,
            sounds,
            spa,
            session,
        }
    })
}

pub const KEYS: [&str; 12] = [
    "alert", "alert_volume", "ui_sounds", "feedback", "startup", "boost", "mono", "noise", "ducking", "upmix", "rate", "theme",
];
pub const DEFAULTS: [&str; 12] = ["default", "100", "on", "on", "off", "off", "off", "off", "off", "off", "0", ""];
pub const BOOLS: [&str; 8] = ["ui_sounds", "feedback", "startup", "boost", "mono", "noise", "ducking", "upmix"];

#[derive(Clone)]
pub struct Conf {
    vals: Vec<String>,
    pub alert_volume: i64,
}

fn idx(k: &str) -> Option<usize> {
    KEYS.iter().position(|x| *x == k)
}

impl Conf {
    pub fn get(&self, k: &str) -> String {
        if k == "alert_volume" {
            return self.alert_volume.to_string();
        }
        idx(k).map(|i| self.vals[i].clone()).unwrap_or_default()
    }

    pub fn set(&mut self, k: &str, v: &str) {
        if let Some(i) = idx(k) {
            self.vals[i] = v.to_string();
        }
    }

    pub fn on(&self, k: &str) -> bool {
        self.get(k) == "on"
    }
}

pub fn read_conf() -> Conf {
    read_conf_at(&p().conf)
}

pub fn read_conf_at(path: &str) -> Conf {
    let mut vals: Vec<String> = DEFAULTS.iter().map(|s| s.to_string()).collect();
    for line in read_text(path).lines() {
        if line.contains('=') && !line.trim_start().starts_with('#') {
            let (k, v) = line.split_once('=').unwrap();
            if let Some(i) = idx(k.trim()) {
                vals[i] = v.trim().to_string();
            }
        }
    }
    for k in BOOLS {
        let i = idx(k).unwrap();
        vals[i] = if matches!(vals[i].as_str(), "on" | "true" | "1" | "yes") { "on".into() } else { "off".into() };
    }
    let av = match py_float(&vals[1]) {
        Some(f) if f.is_finite() => (f.trunc() as i64).clamp(0, 100),
        _ => 100,
    };
    Conf { vals, alert_volume: av }
}

pub fn write_conf(c: &Conf) -> std::io::Result<()> {
    let mut lines = Vec::new();
    for k in KEYS {
        lines.push(format!("{}={}", k, c.get(k)));
    }
    write_text(&p().conf, &(lines.join("\n") + "\n"))
}

pub fn py_float(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let low = t.to_ascii_lowercase();
    let body = low.trim_start_matches(['+', '-']);
    if matches!(body, "inf" | "infinity" | "nan") {
        return t.parse::<f64>().ok().or_else(|| {
            let neg = t.starts_with('-');
            let v = if body == "nan" { f64::NAN } else { f64::INFINITY };
            Some(if neg { -v } else { v })
        });
    }
    if !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-' | '_')) {
        return None;
    }
    let cleaned: String = if t.contains('_') {
        let b = t.as_bytes();
        for (i, ch) in b.iter().enumerate() {
            if *ch == b'_' && (i == 0 || i + 1 == b.len() || !b[i - 1].is_ascii_digit() || !b[i + 1].is_ascii_digit()) {
                return None;
            }
        }
        t.replace('_', "")
    } else {
        t.to_string()
    };
    cleaned.parse::<f64>().ok()
}

pub fn py_int(s: &str) -> Option<i64> {
    let t = s.trim();
    let b = t.strip_prefix(['+', '-']).unwrap_or(t);
    if b.is_empty() || !b.chars().all(|c| c.is_ascii_digit() || c == '_') || b.starts_with('_') || b.ends_with('_') || b.contains("__") {
        return None;
    }
    t.replace('_', "").parse::<i64>().ok()
}

pub struct Devs {
    pub names: Map<String, Value>,
    pub hidden: Vec<Value>,
}

pub fn read_devices() -> Devs {
    let text = read_text(&p().devices);
    let d: Value = if text.is_empty() {
        Value::Object(Map::new())
    } else {
        serde_json::from_str(&text).unwrap_or(Value::Object(Map::new()))
    };
    let mut names = Map::new();
    if let Some(Value::Object(m)) = d.get("names") {
        for (k, v) in m {
            if v.is_string() {
                names.insert(k.clone(), v.clone());
            }
        }
    }
    let mut hidden = Vec::new();
    if let Some(Value::Array(a)) = d.get("hidden") {
        for h in a {
            if h.is_object() && h.get("name").map(|n| n.is_string()).unwrap_or(false) {
                hidden.push(h.clone());
            }
        }
    }
    Devs { names, hidden }
}

pub fn write_devices(d: &Devs) -> std::io::Result<()> {
    let mut m = Map::new();
    m.insert("names".into(), Value::Object(d.names.clone()));
    m.insert("hidden".into(), Value::Array(d.hidden.clone()));
    write_text(&p().devices, &(pyjson::dumps_indent_sorted(&Value::Object(m), 1) + "\n"))
}
