use crate::conf::{self, p, py_float, py_int, Conf, Devs, BOOLS, KEYS};
use crate::pyjson::{self, get, str_or, truthy, NULL};
use crate::util::{have, isfile, join, run, sv};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub const ALERTS: [(&str, &str, &str); 14] = [
    ("boop", "Soft Bell", "ocean/stereo/bell.oga"),
    ("chime", "Chime", "ocean/stereo/dialog-information.oga"),
    ("click", "Click", "gnome/default/alerts/click.ogg"),
    ("glass", "Success", "ocean/stereo/completion-success.oga"),
    ("hum", "Hum", "gnome/default/alerts/hum.ogg"),
    ("ping", "Incoming", "ocean/stereo/message-new-instant.oga"),
    ("pop", "Attention", "ocean/stereo/message-attention.oga"),
    ("question", "Question", "ocean/stereo/dialog-question.oga"),
    ("string", "String", "gnome/default/alerts/string.ogg"),
    ("swing", "Swing", "gnome/default/alerts/swing.ogg"),
    ("tink", "Tap", "ocean/stereo/button-pressed.oga"),
    ("warning", "Warning", "ocean/stereo/dialog-warning.oga"),
    ("bell", "Classic Bell", "freedesktop/stereo/bell.oga"),
    ("message", "Message", "freedesktop/stereo/message.oga"),
];
pub const THEME_DEFAULT: [&str; 2] = ["ocean/stereo/bell-window-system.oga", "freedesktop/stereo/bell.oga"];
pub const FEEDBACK: [&str; 2] = ["ocean/stereo/audio-volume-change.oga", "freedesktop/stereo/audio-volume-change.oga"];
pub const STARTUP: [&str; 2] = ["ocean/stereo/desktop-login.oga", "freedesktop/stereo/service-login.oga"];
pub const SELF: &str = "kwick-sound";
const HIDDEN_APPS: [&str; 5] = [SELF, "pipewire", "wireplumber", "WirePlumber", "pipewire-pulse"];

pub fn channel_sound(c: &str) -> Option<&'static str> {
    Some(match c {
        "FL" => "front-left",
        "FR" => "front-right",
        "FC" => "front-center",
        "RL" => "rear-left",
        "RR" => "rear-right",
        "SL" => "side-left",
        "SR" => "side-right",
        "RC" => "rear-center",
        "MONO" => "mono",
        _ => return None,
    })
}

fn format_bits(f: &str) -> i64 {
    match f {
        "U8" | "S8" => 8,
        "S16LE" | "S16BE" | "S16" | "S16P" => 16,
        "S24LE" | "S24BE" | "S24" | "S24_32LE" | "S24_32BE" | "S24_32" => 24,
        "S32LE" | "S32BE" | "S32" | "F32LE" | "F32BE" | "F32" | "F32P" | "S32P" => 32,
        "F64LE" | "F64" => 64,
        _ => 0,
    }
}

pub fn sound_file(rel: &str) -> String {
    let p = join(&p().sounds, rel);
    if isfile(&p) {
        p
    } else {
        String::new()
    }
}

pub fn sound_any(rels: &[&str]) -> String {
    for r in rels {
        let f = sound_file(r);
        if !f.is_empty() {
            return f;
        }
    }
    String::new()
}

pub struct Alert {
    pub id: &'static str,
    pub label: &'static str,
    pub file: String,
}

pub fn alert_catalog() -> Vec<Alert> {
    let mut out = vec![Alert { id: "default", label: "Default", file: sound_any(&THEME_DEFAULT) }];
    for (id, label, rel) in ALERTS {
        let f = sound_file(rel);
        if !f.is_empty() {
            out.push(Alert { id, label, file: f });
        }
    }
    out
}

pub fn alert_file(id: &str) -> String {
    alert_catalog().into_iter().find(|a| a.id == id).map(|a| a.file).unwrap_or_default()
}

pub fn round_even(x: f64) -> f64 {
    x.round_ties_even()
}

pub fn py_round_int(x: f64) -> i64 {
    round_even(x) as i64
}

pub fn round6(x: f64) -> f64 {
    format!("{:.6}", x).parse().unwrap_or(x)
}

pub fn cube_root(x: f64) -> f64 {
    x.abs().powf(1.0 / 3.0).copysign(x)
}

pub fn to_percent(linear: f64) -> i64 {
    py_round_int(cube_root(linear.max(0.0)) * 100.0)
}

pub fn to_linear(percent: f64) -> f64 {
    (percent.max(0.0) / 100.0).powi(3)
}

fn is_left(p: &str) -> bool {
    matches!(p, "FL" | "RL" | "SL")
}

fn is_right(p: &str) -> bool {
    matches!(p, "FR" | "RR" | "SR")
}

fn fmax(v: &[f64]) -> f64 {
    let mut m = v[0];
    for x in &v[1..] {
        if *x > m {
            m = *x;
        }
    }
    m
}

pub fn balance_of(volumes: &[f64], positions: &[String]) -> i64 {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (v, p) in volumes.iter().zip(positions.iter()) {
        if is_left(p) {
            left.push(cube_root(*v));
        } else if is_right(p) {
            right.push(cube_root(*v));
        }
    }
    if left.is_empty() || right.is_empty() {
        return 0;
    }
    let l = fmax(&left);
    let r = fmax(&right);
    if l == r {
        return 0;
    }
    if l > r {
        return if l > 0.0 { -py_round_int((1.0 - r / l) * 100.0) } else { 0 };
    }
    if r > 0.0 {
        py_round_int((1.0 - l / r) * 100.0)
    } else {
        0
    }
}

pub fn channel_volumes(percent: f64, balance: i64, positions: &[String]) -> Vec<f64> {
    let base = percent.max(0.0) / 100.0;
    let b = balance.clamp(-100, 100) as f64 / 100.0;
    positions
        .iter()
        .map(|p| {
            let mut f = 1.0;
            if is_left(p) && b > 0.0 {
                f = 1.0 - b;
            } else if is_right(p) && b < 0.0 {
                f = 1.0 + b;
            }
            round6((base * f).powi(3))
        })
        .collect()
}

pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        _ => pyjson::text(v),
    }
}

pub fn spa_list(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().map(py_str).collect(),
        Value::String(s) => s
            .split(|c: char| c.is_whitespace() || c == ',' || c == '[' || c == ']')
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string())
            .collect(),
        _ => Vec::new(),
    }
}

pub fn param<'a>(info: &'a Value, name: &str) -> &'a [Value] {
    match get(get(info, "params"), name) {
        Value::Array(a) => a.as_slice(),
        _ => &[],
    }
}

fn first_or_empty<'a>(list: &'a [Value]) -> &'a Value {
    match list.first() {
        Some(v) if truthy(v) => v,
        _ => &NULL,
    }
}

pub fn is_int(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.is_i64() || n.is_u64(),
        Value::Bool(_) => true,
        _ => false,
    }
}

pub fn as_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_u64().map(|u| u as i64)),
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

pub fn py_int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i)
            } else if let Some(u) = n.as_u64() {
                Some(u as i64)
            } else {
                let f = n.as_f64()?;
                if f.is_finite() {
                    Some(f.trunc() as i64)
                } else {
                    None
                }
            }
        }
        Value::Bool(b) => Some(*b as i64),
        Value::String(s) => py_int(s),
        _ => None,
    }
}

pub fn num_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if let (Some(i), Some(j)) = (x.as_i64(), y.as_i64()) {
                i == j
            } else {
                x.as_f64() == y.as_f64()
            }
        }
        (Value::Bool(x), Value::Number(_)) => num_eq(&json!(*x as i64), b),
        (Value::Number(_), Value::Bool(y)) => num_eq(a, &json!(*y as i64)),
        _ => a == b,
    }
}

fn int_val(i: Option<i64>) -> Value {
    match i {
        Some(i) => json!(i),
        None => Value::Null,
    }
}

fn is_true_str(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => s == "true",
        Value::Number(n) => n.as_f64() == Some(1.0),
        _ => false,
    }
}

pub struct Graph<'a> {
    pub order: Vec<(i64, &'a Value)>,
    pub index: HashMap<i64, usize>,
    pub devices: HashMap<i64, &'a Value>,
    pub links: Vec<&'a Value>,
    pub clients: HashMap<i64, &'a Value>,
    pub meta: HashMap<String, HashMap<(i64, String), &'a Value>>,
}

const NO_SUBJECT: i64 = i64::MIN;

impl<'a> Graph<'a> {
    pub fn new(objs: &'a [Value]) -> Graph<'a> {
        let mut g = Graph {
            order: Vec::new(),
            index: HashMap::new(),
            devices: HashMap::new(),
            links: Vec::new(),
            clients: HashMap::new(),
            meta: HashMap::new(),
        };
        for o in objs {
            if !o.is_object() {
                continue;
            }
            let id = match get(o, "id") {
                v if is_int(v) => as_int(v).unwrap(),
                _ => continue,
            };
            let t = str_or(get(o, "type"), "");
            let info = get(o, "info");
            if t.ends_with(":Node") {
                if let Some(i) = g.index.get(&id) {
                    g.order[*i].1 = info;
                } else {
                    g.index.insert(id, g.order.len());
                    g.order.push((id, info));
                }
            } else if t.ends_with(":Device") {
                g.devices.insert(id, info);
            } else if t.ends_with(":Link") {
                g.links.push(info);
            } else if t.ends_with(":Client") {
                g.clients.insert(id, info);
            } else if t.ends_with(":Metadata") {
                let name = get(get(o, "props"), "metadata.name");
                if truthy(name) {
                    let m = g.meta.entry(pyjson::text(name)).or_default();
                    if let Value::Array(es) = get(o, "metadata") {
                        for e in es {
                            let subj = py_link(get(e, "subject")).unwrap_or(NO_SUBJECT);
                            let key = py_str(get(e, "key"));
                            m.insert((subj, key), get(e, "value"));
                        }
                    }
                }
            }
        }
        g
    }

    pub fn node(&self, id: i64) -> Option<&'a Value> {
        self.index.get(&id).map(|i| self.order[*i].1)
    }

    pub fn metadata(&self, name: &str, key: &str, subject: i64) -> &'a Value {
        self.meta
            .get(name)
            .and_then(|m| m.get(&(subject, key.to_string())))
            .copied()
            .unwrap_or(&NULL)
    }

    pub fn default_name(&self, kind: &str) -> String {
        let v = self.metadata("default", &format!("default.audio.{}", kind), 0);
        match v {
            Value::Object(_) => str_or(get(v, "name"), ""),
            Value::String(s) => match serde_json::from_str::<Value>(s) {
                Ok(x) => str_or(get(&x, "name"), ""),
                Err(_) => String::new(),
            },
            _ => String::new(),
        }
    }

    pub fn linked(&self, node_id: i64, upstream: bool) -> Vec<Option<i64>> {
        let mut out: Vec<Option<i64>> = Vec::new();
        for l in &self.links {
            let i = py_link(get(l, "input-node-id"));
            let o = py_link(get(l, "output-node-id"));
            if upstream && i == Some(node_id) {
                out.push(o);
            } else if !upstream && o == Some(node_id) {
                out.push(i);
            }
        }
        let mut seen = Vec::new();
        for x in out {
            if !seen.contains(&x) {
                seen.push(x);
            }
        }
        seen
    }
}

fn py_link(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

pub fn split_arrays(buf: &[u8]) -> (usize, usize) {
    let mut count = 0;
    let mut start = 0;
    loop {
        let rest = &buf[start..];
        match find(rest, b"\n]\n") {
            Some(i) => {
                count += 1;
                start += i + 3;
            }
            None => {
                if rest.starts_with(b"[]\n") {
                    count += 1;
                    start += 3;
                    continue;
                }
                return (count, start);
            }
        }
    }
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    if h.len() < n.len() {
        return None;
    }
    h.windows(n.len()).position(|w| w == n)
}

pub fn dump() -> Option<Value> {
    if !have("pw-dump") {
        return None;
    }
    let r = run(&sv(&["pw-dump", "-N"]), 10.0);
    if r.rc != 0 {
        return None;
    }
    serde_json::from_str(&r.out).ok()
}

pub fn objs_of(v: &Option<Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a.as_slice(),
        _ => &[],
    }
}

fn lower_of(props: &Value, k: &str) -> String {
    str_or(get(props, k), "").to_lowercase()
}

fn has_key(props: &Value, k: &str) -> bool {
    props.get(k).is_some()
}

pub fn bus_of(props: &Value, bus_override: Option<&str>) -> &'static str {
    let bus = match bus_override {
        Some(b) => b.to_lowercase(),
        None => lower_of(props, "device.bus"),
    };
    let api = lower_of(props, "device.api");
    if bus == "bluetooth" || api == "bluez5" || has_key(props, "api.bluez5.address") {
        return "bluetooth";
    }
    if bus == "usb" {
        return "usb";
    }
    if matches!(bus.as_str(), "pci" | "isa" | "platform" | "firewire") {
        return if bus != "firewire" { "builtin" } else { "firewire" };
    }
    if !get(props, "api.alsa.card").is_null() || api == "alsa" || truthy(get(props, "api.alsa.path")) {
        return "builtin";
    }
    let name = str_or(get(props, "node.name"), "");
    if name.starts_with("raop_sink") || name.starts_with("raop.") || truthy(get(props, "raop.ip")) {
        return "airplay";
    }
    if ["snapcast", "tunnel", "rtp", "roc", "vban"].iter().any(|p| name.starts_with(p)) || truthy(get(props, "tunnel.mode")) {
        return "network";
    }
    "virtual"
}

pub fn kind_of(props: &Value, ff_override: Option<&str>, direction: &str, port_name: &str, port_label: &str) -> &'static str {
    let ffraw = match ff_override {
        Some(f) => f.to_string(),
        None => str_or(get(props, "device.form-factor"), ""),
    };
    let text = [
        str_or(get(props, "node.name"), ""),
        str_or(get(props, "device.profile.name"), ""),
        port_name.to_string(),
        port_label.to_string(),
        ffraw.clone(),
        str_or(get(props, "device.icon-name"), ""),
    ]
    .join(" ")
    .to_lowercase();
    let ff = ffraw.to_lowercase();
    let bus = bus_of(props, None);
    let has = |s: &str| text.contains(s);
    if direction == "output" {
        if has("hdmi") || has("displayport") || (has("iec958") && has("hdmi")) {
            return "display";
        }
        if matches!(ff.as_str(), "headset" | "hands-free" | "handsfree") || has("headset") {
            return "headset";
        }
        if ff == "headphone" || has("headphone") || (has("a2dp") && bus == "bluetooth" && ff != "speaker") {
            return "headphones";
        }
        if has("spdif") || has("iec958") || (has("digital") && !has("analog")) {
            return "digital";
        }
        if has("line") && has("out") {
            return "line";
        }
        if bus == "airplay" || bus == "network" {
            return "network";
        }
        if bus == "virtual" {
            return "virtual";
        }
        return "speakers";
    }
    if ff == "webcam" || has("webcam") || has("camera") {
        return "webcam";
    }
    if matches!(ff.as_str(), "headset" | "hands-free" | "handsfree") || has("headset") {
        return "headset";
    }
    if has("line") && has("in") {
        return "line";
    }
    if bus == "virtual" {
        return "virtual";
    }
    if bus == "usb" {
        return "usb-mic";
    }
    if ff == "internal" || has("internal") || bus == "builtin" {
        return "internal-mic";
    }
    "microphone"
}

pub fn type_label(bus: &str, kind: &str) -> &'static str {
    if kind == "display" {
        return "HDMI";
    }
    match bus {
        "bluetooth" => "Bluetooth",
        "usb" => "USB",
        "airplay" => "AirPlay",
        "network" => "Network",
        "virtual" => "Virtual",
        _ => match kind {
            "digital" => "Digital Out",
            "line" => "Line",
            _ => "Built-in",
        },
    }
}

struct Format {
    rate: i64,
    format: String,
    bits: i64,
    float: bool,
    channels: i64,
    positions: Vec<String>,
}

fn format_of(info: &Value, props: &Value) -> Format {
    let f = first_or_empty(param(info, "Format"));
    let rate_v = if is_int(get(f, "rate")) { get(f, "rate") } else { get(props, "audio.rate") };
    let fmt_v = if get(f, "format").is_string() { get(f, "format") } else { get(props, "audio.format") };
    let ch_v = if is_int(get(f, "channels")) { get(f, "channels") } else { get(props, "audio.channels") };
    let pos_v = pyjson::or(get(f, "position"), get(props, "audio.position"));
    let positions = spa_list(pos_v);
    let rate = if is_int(rate_v) { as_int(rate_v).unwrap() } else { py_int_of(rate_v).unwrap_or(0) };
    let channels = if is_int(ch_v) { as_int(ch_v).unwrap() } else { py_int_of(ch_v).unwrap_or(positions.len() as i64) };
    let format = match fmt_v {
        Value::String(s) => s.clone(),
        _ => String::new(),
    };
    let up = format.to_uppercase();
    Format {
        rate,
        bits: format_bits(&up),
        float: up.starts_with('F'),
        channels: if channels != 0 { channels } else { positions.len() as i64 },
        positions,
        format,
    }
}

pub fn layout_label(positions: &[String]) -> String {
    let n = positions.len();
    let mut s: Vec<&str> = positions.iter().map(|x| x.as_str()).collect();
    s.sort();
    s.dedup();
    let has_lfe = s.contains(&"LFE");
    if n == 1 {
        return "Mono".into();
    }
    if s == ["FL", "FR"] {
        return "Stereo".into();
    }
    if n == 3 && has_lfe {
        return "2.1".into();
    }
    if n == 4 && s == ["FL", "FR", "RL", "RR"] {
        return "Quadraphonic".into();
    }
    if n == 6 && has_lfe {
        return "5.1 Surround".into();
    }
    if n == 8 && has_lfe {
        return "7.1 Surround".into();
    }
    if n > 0 {
        format!("{} channels", n)
    } else {
        String::new()
    }
}

pub struct Vol {
    pub volume: i64,
    pub mute: bool,
    pub balance: i64,
    pub positions: Vec<String>,
}

fn to_f64(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::Bool(b) => *b as i64 as f64,
        Value::String(s) => py_float(s).unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn node_volume(info: &Value, route_props: &Value) -> Vol {
    let use_route = route_props.is_object() && matches!(get(route_props, "channelVolumes"), Value::Array(a) if !a.is_empty());
    let props = if use_route { route_props } else { first_or_empty(param(info, "Props")) };
    let mut vols: Vec<f64> = match get(props, "channelVolumes") {
        Value::Array(a) if !a.is_empty() => a.iter().map(to_f64).collect(),
        _ => match get(props, "volume") {
            Value::Number(n) => vec![n.as_f64().unwrap_or(1.0)],
            Value::Bool(b) => vec![*b as i64 as f64],
            _ => vec![1.0],
        },
    };
    if vols.is_empty() {
        vols.push(1.0);
    }
    let mut positions = spa_list(pyjson::or(get(props, "channelMap"), &NULL));
    if positions.len() != vols.len() {
        positions = spa_list(get(get(info, "props"), "audio.position"));
    }
    if positions.len() != vols.len() {
        positions = if vols.len() == 2 { vec!["FL".into(), "FR".into()] } else { vec!["MONO".into(); vols.len()] };
    }
    Vol {
        volume: to_percent(fmax(&vols)),
        mute: truthy(get(props, "mute")),
        balance: balance_of(&vols, &positions),
        positions,
    }
}

#[derive(Default)]
struct DevInfo<'a> {
    id: Option<i64>,
    name: String,
    label: String,
    profiles: Vec<Value>,
    profile: Value,
    ports: Vec<Value>,
    port: Value,
    port_name: String,
    port_label: String,
    card_device: Option<i64>,
    route_props: Option<&'a Value>,
    form_factor: String,
    bus: String,
    bluetooth: bool,
}

fn device_info<'a>(g: &Graph<'a>, node_props: &Value, direction: &str) -> Option<DevInfo<'a>> {
    let did = py_int_of(get(node_props, "device.id"))?;
    let dev = *g.devices.get(&did)?;
    let dprops = get(dev, "props");
    let cur = first_or_empty(param(dev, "Profile"));
    let cur_index = get(cur, "index");
    let mut profiles = Vec::new();
    for pr in param(dev, "EnumProfile") {
        if !pr.is_object() || !is_int(get(pr, "index")) {
            continue;
        }
        if get(pr, "available") == "no" && !num_eq(get(pr, "index"), cur_index) {
            continue;
        }
        let mut m = Map::new();
        m.insert("index".into(), get(pr, "index").clone());
        m.insert("name".into(), pyjson::or(get(pr, "name"), &json!("")).clone());
        m.insert("label".into(), pyjson::or(pyjson::or(get(pr, "description"), get(pr, "name")), &json!("")).clone());
        m.insert("available".into(), pyjson::or(get(pr, "available"), &json!("unknown")).clone());
        m.insert("priority".into(), pyjson::or(get(pr, "priority"), &json!(0)).clone());
        profiles.push(Value::Object(m));
    }
    let cpd = py_int_of(get(node_props, "card.profile.device"));
    let want = if direction == "output" { "Output" } else { "Input" };
    let mut ports = Vec::new();
    for r in param(dev, "EnumRoute") {
        if !r.is_object() || get(r, "direction") != want {
            continue;
        }
        let devs = pyjson::or(get(r, "devices"), &NULL);
        let profs = pyjson::or(get(r, "profiles"), &NULL);
        if let Some(c) = cpd {
            if let Value::Array(a) = devs {
                if !a.is_empty() && !a.iter().any(|x| num_eq(x, &json!(c))) {
                    continue;
                }
            }
        }
        if !cur_index.is_null() {
            if let Value::Array(a) = profs {
                if !a.is_empty() && !a.iter().any(|x| num_eq(x, cur_index)) {
                    continue;
                }
            }
        }
        let mut m = Map::new();
        m.insert("index".into(), get(r, "index").clone());
        m.insert("name".into(), pyjson::or(get(r, "name"), &json!("")).clone());
        m.insert("label".into(), pyjson::or(pyjson::or(get(r, "description"), get(r, "name")), &json!("")).clone());
        m.insert("available".into(), pyjson::or(get(r, "available"), &json!("unknown")).clone());
        m.insert("device".into(), int_val(cpd));
        ports.push(Value::Object(m));
    }
    let mut port: Option<&Value> = None;
    for r in param(dev, "Route") {
        if r.is_object() && get(r, "direction") == want && (cpd.is_none() || num_eq(get(r, "device"), &int_val(cpd))) {
            port = Some(r);
            break;
        }
    }
    Some(DevInfo {
        id: Some(did),
        name: str_or(get(dprops, "device.name"), ""),
        label: str_or(pyjson::or(get(dprops, "device.description"), get(dprops, "device.nick")), ""),
        profiles,
        profile: cur_index.clone(),
        ports,
        port: port.map(|p| get(p, "index").clone()).unwrap_or(Value::Null),
        port_name: port.map(|p| str_or(get(p, "name"), "")).unwrap_or_default(),
        port_label: port.map(|p| str_or(get(p, "description"), "")).unwrap_or_default(),
        card_device: cpd,
        route_props: port.map(|p| get(p, "props")),
        form_factor: str_or(get(dprops, "device.form-factor"), ""),
        bus: str_or(get(dprops, "device.bus"), ""),
        bluetooth: has_key(dprops, "api.bluez5.address") || get(dprops, "device.api") == "bluez5",
    })
}

pub fn is_filter(props: &Value) -> bool {
    let name = str_or(get(props, "node.name"), "");
    if name == "auto_null"
        || ["kwick_noise", "kwick_mono", "loopback.sink.role", "input.loopback.sink.role", "kwick_meter"]
            .iter()
            .any(|p| name.starts_with(p))
    {
        return true;
    }
    is_true_str(get(props, "filter.smart")) || is_true_str(get(props, "policy.role-based.target"))
}

fn devices(g: &Graph, direction: &str, names: &Map<String, Value>) -> Vec<Value> {
    let default = g.default_name(if direction == "output" { "sink" } else { "source" });
    let mut out: Vec<(bool, bool, String, i64, Value)> = Vec::new();
    for (nid, info) in &g.order {
        let props = get(info, "props");
        let mc = str_or(get(props, "media.class"), "");
        if direction == "output" && mc != "Audio/Sink" {
            continue;
        }
        if direction == "input" && !matches!(mc.as_str(), "Audio/Source" | "Audio/Source/Virtual" | "Audio/Duplex") {
            continue;
        }
        if is_filter(props) {
            continue;
        }
        let name = str_or(get(props, "node.name"), "");
        let d = device_info(g, props, direction).unwrap_or_default();
        let bus_ov = if !d.bus.is_empty() && !truthy(get(props, "device.bus")) { Some(d.bus.as_str()) } else { None };
        let mut bus = bus_of(props, bus_ov);
        if d.bluetooth {
            bus = "bluetooth";
        }
        let ff_ov = if !d.form_factor.is_empty() && !truthy(get(props, "device.form-factor")) { Some(d.form_factor.as_str()) } else { None };
        let kind = kind_of(props, ff_ov, direction, &d.port_name, &d.port_label);
        let original = str_or(pyjson::or(pyjson::or(get(props, "node.description"), get(props, "node.nick")), &json!(name.clone())), "");
        let renamed_to = names.get(&name).map(|v| str_or(v, "")).unwrap_or_default();
        let mut label = renamed_to.clone();
        if label.is_empty() {
            label = original.clone();
            if bus == "builtin" && !d.port_label.is_empty() && !d.ports.is_empty() {
                label = d.port_label.clone();
            }
        }
        let vol = node_volume(info, d.route_props.unwrap_or(&NULL));
        let fmt = format_of(info, props);
        let codec = str_or(get(props, "api.bluez5.codec"), "");
        let positions = if !fmt.positions.is_empty() { fmt.positions.clone() } else { vol.positions.clone() };
        let is_default = name == default && !name.is_empty();
        let virt = bus == "virtual";
        let mut m = Map::new();
        m.insert("id".into(), json!(nid));
        m.insert("name".into(), json!(name));
        m.insert("label".into(), json!(label));
        m.insert("original".into(), json!(original));
        m.insert("renamed".into(), json!(!renamed_to.is_empty()));
        m.insert("card".into(), json!(if !d.label.is_empty() { d.label.clone() } else { str_or(get(props, "device.description"), "") }));
        m.insert("kind".into(), json!(kind));
        m.insert("bus".into(), json!(bus));
        m.insert("type".into(), json!(type_label(bus, kind)));
        m.insert("default".into(), json!(is_default));
        m.insert("volume".into(), json!(vol.volume));
        m.insert("mute".into(), json!(vol.mute));
        m.insert("balance".into(), json!(vol.balance));
        m.insert("channels".into(), json!(if fmt.channels != 0 { fmt.channels } else { vol.positions.len() as i64 }));
        m.insert("positions".into(), json!(positions));
        m.insert("layout".into(), json!(layout_label(&positions)));
        m.insert("rate".into(), json!(fmt.rate));
        m.insert("format".into(), json!(fmt.format));
        m.insert("bits".into(), json!(fmt.bits));
        m.insert("float".into(), json!(fmt.float));
        m.insert("codec".into(), json!(codec.to_uppercase()));
        m.insert("device".into(), int_val(d.id));
        m.insert("device_name".into(), json!(d.name));
        m.insert("profiles".into(), Value::Array(d.profiles));
        m.insert("profile".into(), d.profile);
        m.insert("ports".into(), Value::Array(d.ports));
        m.insert("port".into(), d.port);
        m.insert("port_label".into(), json!(d.port_label));
        m.insert("card_device".into(), int_val(d.card_device));
        m.insert("monitor".into(), json!(mc == "Audio/Source" && name.ends_with(".monitor")));
        m.insert("virtual".into(), json!(virt));
        out.push((!is_default, virt, label.to_lowercase(), *nid, Value::Object(m)));
    }
    out.sort_by(|a, b| (a.0, a.1, &a.2, a.3).cmp(&(b.0, b.1, &b.2, b.3)));
    out.into_iter().map(|x| x.4).collect()
}

fn stream_target(g: &Graph, nid: i64) -> String {
    let mut v = g.metadata("default", "target.object", nid);
    if v.is_null() {
        v = g.metadata("default", "target.node", nid);
    }
    let s = match v {
        Value::Number(n) => {
            let f = n.as_i64().or_else(|| n.as_u64().map(|u| u as i64)).or_else(|| n.as_f64().map(|f| f.trunc() as i64));
            f.map(|i| i.to_string()).unwrap_or_default()
        }
        Value::Bool(b) => (*b as i64).to_string(),
        Value::String(s) => s.clone(),
        _ => return String::new(),
    };
    if s.is_empty() || s == "-1" {
        return String::new();
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        for (oid, info) in &g.order {
            let p = get(info, "props");
            if py_str(get(p, "object.serial")) == s || oid.to_string() == s {
                return str_or(get(p, "node.name"), "");
            }
        }
        return String::new();
    }
    s
}

fn resolve_device(g: &Graph, nid: i64, upstream: bool, depth: usize) -> Option<String> {
    if depth > 4 {
        return None;
    }
    for other in g.linked(nid, upstream) {
        let other = match other {
            Some(o) => o,
            None => continue,
        };
        let info = match g.node(other) {
            Some(i) => i,
            None => continue,
        };
        let p = get(info, "props");
        let mc = str_or(get(p, "media.class"), "");
        if mc.starts_with("Audio/") && !is_filter(p) {
            return node_name_opt(p);
        }
        let group = get(p, "node.link-group");
        if truthy(group) && depth < 4 {
            for (sid, sinfo) in &g.order {
                let sp = get(sinfo, "props");
                if *sid != other && get(sp, "node.link-group") == group {
                    if let Some(r) = resolve_device(g, *sid, upstream, depth + 1) {
                        if !r.is_empty() {
                            return Some(r);
                        }
                    }
                }
            }
            continue;
        }
        if mc.starts_with("Audio/") {
            return node_name_opt(p);
        }
    }
    None
}

fn node_name_opt(p: &Value) -> Option<String> {
    match get(p, "node.name") {
        Value::Null => None,
        v => Some(pyjson::text(v)),
    }
}

fn streams(g: &Graph, direction: &str) -> Vec<Value> {
    let want = if direction == "output" { "Stream/Output/Audio" } else { "Stream/Input/Audio" };
    let mut out: Vec<(String, i64, Value)> = Vec::new();
    for (nid, info) in &g.order {
        let props = get(info, "props");
        if get(props, "media.class") != want || is_filter(props) || truthy(get(props, "node.link-group")) {
            continue;
        }
        let client = match get(props, "client.id") {
            v if is_int(v) => g.clients.get(&as_int(v).unwrap()).copied(),
            _ => None,
        };
        let cprops = client.map(|c| get(c, "props")).unwrap_or(&NULL);
        let app = str_or(
            pyjson::or(
                pyjson::or(
                    pyjson::or(
                        pyjson::or(pyjson::or(get(props, "application.name"), get(cprops, "application.name")), get(props, "application.process.binary")),
                        get(cprops, "application.process.binary"),
                    ),
                    get(props, "node.name"),
                ),
                &NULL,
            ),
            "Unknown",
        );
        if HIDDEN_APPS.contains(&app.as_str()) || is_true_str(get(props, "stream.monitor")) || get(props, "node.name") == "kwick_meter" {
            continue;
        }
        let binary = str_or(pyjson::or(get(props, "application.process.binary"), get(cprops, "application.process.binary")), "");
        let icon = str_or(pyjson::or(get(props, "application.icon-name"), get(cprops, "application.icon-name")), "");
        let mut media = str_or(get(props, "media.name"), "");
        let ml = media.to_lowercase();
        if matches!(
            ml.as_str(),
            "playback" | "playback stream" | "record" | "recording" | "audio stream" | "audiostream" | "output" | "input"
        ) || ml == app.to_lowercase()
        {
            media = String::new();
        }
        let vol = node_volume(info, &NULL);
        let pid = pyjson::or(pyjson::or(get(props, "application.process.id"), get(cprops, "application.process.id")), &json!("")).clone();
        let mut m = Map::new();
        m.insert("id".into(), json!(nid));
        m.insert("app".into(), json!(app));
        m.insert("binary".into(), json!(binary));
        m.insert("icon".into(), json!(if !icon.is_empty() { icon } else { binary.to_lowercase() }));
        m.insert("media".into(), json!(media));
        m.insert("role".into(), json!(str_or(get(props, "media.role"), "")));
        m.insert("volume".into(), json!(vol.volume));
        m.insert("mute".into(), json!(vol.mute));
        m.insert("target".into(), json!(stream_target(g, *nid)));
        m.insert("device".into(), json!(resolve_device(g, *nid, direction == "input", 0).unwrap_or_default()));
        m.insert("pid".into(), pid);
        m.insert("corked".into(), json!(get(info, "state") != "running"));
        out.push((app.to_lowercase(), *nid, Value::Object(m)));
    }
    out.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    out.into_iter().map(|x| x.2).collect()
}

fn notification_volume(g: &Graph) -> Option<i64> {
    let raw = g.metadata("route-settings", "restore.stream.Output/Audio.media.role:Notification", 0);
    let parsed;
    let v = match raw {
        Value::String(s) => {
            parsed = serde_json::from_str::<Value>(s).unwrap_or(Value::Null);
            &parsed
        }
        other => other,
    };
    if !v.is_object() {
        return None;
    }
    if let Value::Array(a) = get(v, "volumes") {
        if !a.is_empty() {
            let vals: Vec<f64> = a.iter().map(to_f64).collect();
            return Some(to_percent(fmax(&vals)));
        }
    }
    match get(v, "volume") {
        Value::Number(n) => Some(to_percent(n.as_f64().unwrap_or(0.0))),
        Value::Bool(b) => Some(to_percent(*b as i64 as f64)),
        _ => None,
    }
}

fn num_int(v: &Value) -> i64 {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)).unwrap_or(0),
        Value::Bool(b) => *b as i64,
        _ => 0,
    }
}

fn rate_info(g: &Graph) -> Value {
    let allowed: Vec<i64> = spa_list(g.metadata("settings", "clock.allowed-rates", 0))
        .into_iter()
        .filter(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|x| x.parse().ok())
        .collect();
    json!({
        "current": num_int(g.metadata("settings", "clock.rate", 0)),
        "forced": num_int(g.metadata("settings", "clock.force-rate", 0)),
        "allowed": allowed,
    })
}

pub fn noise_available() -> bool {
    let spa = &p().spa;
    if !spa.is_empty() {
        return isfile(&join(&join(spa, "aec"), "libspa-aec-webrtc.so"));
    }
    for d in ["/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/usr/lib/riscv64-linux-gnu", "/usr/lib64", "/usr/lib"] {
        if isfile(&format!("{}/spa-0.2/aec/libspa-aec-webrtc.so", d)) {
            return true;
        }
    }
    false
}

pub fn build_state(objs: &Option<Value>, conf: Option<&Conf>, devs: Option<&Devs>) -> Value {
    let owned_conf;
    let conf = match conf {
        Some(c) => c,
        None => {
            owned_conf = conf::read_conf();
            &owned_conf
        }
    };
    let owned_devs;
    let devs = match devs {
        Some(d) => d,
        None => {
            owned_devs = conf::read_devices();
            &owned_devs
        }
    };
    let available = objs.is_some();
    let list = objs_of(objs);
    let g = Graph::new(list);
    let mut s = Map::new();
    s.insert("available".into(), json!(available));
    let (outputs, inputs, apps, recording, rate) = if available {
        let ins: Vec<Value> = devices(&g, "input", &devs.names).into_iter().filter(|d| get(d, "monitor") != &Value::Bool(true)).collect();
        (devices(&g, "output", &devs.names), ins, streams(&g, "output"), streams(&g, "input"), rate_info(&g))
    } else {
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), json!({"current": 0, "forced": 0, "allowed": []}))
    };
    let dflt = |list: &Vec<Value>| -> String {
        list.iter()
            .find(|d| get(d, "default") == &Value::Bool(true))
            .map(|d| str_or(get(d, "name"), ""))
            .unwrap_or_default()
    };
    let default_output = dflt(&outputs);
    let default_input = dflt(&inputs);
    s.insert("outputs".into(), Value::Array(outputs));
    s.insert("inputs".into(), Value::Array(inputs));
    s.insert("apps".into(), Value::Array(apps));
    s.insert("recording".into(), Value::Array(recording));
    s.insert("rate".into(), rate);
    s.insert("default_output".into(), json!(default_output));
    s.insert("default_input".into(), json!(default_input));
    let nv = if available { notification_volume(&g) } else { None };
    let mut settings = Map::new();
    for k in KEYS {
        if k == "theme" {
            continue;
        }
        if BOOLS.contains(&k) {
            settings.insert(k.into(), json!(conf.on(k)));
        } else if k == "alert_volume" {
            settings.insert(k.into(), json!(nv.unwrap_or(conf.alert_volume)));
        } else if k == "rate" {
            settings.insert(k.into(), json!(py_int(&conf.get("rate")).unwrap_or(0)));
        } else {
            settings.insert(k.into(), json!(conf.get(k)));
        }
    }
    let boost = conf.on("boost");
    settings.insert("max_volume".into(), json!(if boost { 150 } else { 100 }));
    s.insert("settings".into(), Value::Object(settings));
    s.insert("hidden".into(), Value::Array(devs.hidden.clone()));
    let alerts: Vec<Value> = alert_catalog().into_iter().map(|a| json!({"id": a.id, "label": a.label})).collect();
    s.insert("alerts".into(), Value::Array(alerts));
    s.insert("noise_available".into(), json!(noise_available()));
    Value::Object(s)
}

pub fn digest(state: &Value) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(pyjson::dumps_sorted(state).as_bytes());
    h.digest().to_string()[..16].to_string()
}

pub fn current_state() -> Value {
    let mut s = build_state(&dump(), None, None);
    let d = digest(&s);
    if let Value::Object(m) = &mut s {
        m.insert("hash".into(), json!(d));
    }
    s
}
