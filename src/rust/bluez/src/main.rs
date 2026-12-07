#[allow(dead_code)]
mod pyjson;

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::{Flags, Type as MsgType};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value as Z};
use zbus::{MatchRule, Message};

const PROG: &str = "kwick-bluetooth";
const AUDIO_SINK: &str = "0000110b-0000-1000-8000-00805f9b34fb";
const HANDSFREE: &str = "0000111e-0000-1000-8000-00805f9b34fb";
const HEADSET: &str = "00001108-0000-1000-8000-00805f9b34fb";
const HID: &str = "00001124-0000-1000-8000-00805f9b34fb";
const HOGP: &str = "00001812-0000-1000-8000-00805f9b34fb";
const OBEX_PUSH: &str = "00001105-0000-1000-8000-00805f9b34fb";
const LE_AUDIO: &str = "00001850-0000-1000-8000-00805f9b34fb";
const RSSI_ONLY: [&str; 4] = ["RSSI", "ManufacturerData", "ServiceData", "TxPower"];
const DISCOVERABLE_TIMEOUT_SECS: u32 = 180;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

fn die(msg: &str, code: i32) -> ! {
    eprintln!("{}: {}", PROG, msg);
    std::process::exit(code)
}

fn sys_root() -> String {
    std::env::var("KWICK_SYS").unwrap_or_else(|_| "/sys".into())
}

fn runtime() -> PathBuf {
    let base = match std::env::var("XDG_RUNTIME_DIR") {
        Ok(v) if !v.is_empty() => v,
        _ => std::env::temp_dir().to_string_lossy().into_owned(),
    };
    Path::new(&base).join("kwick-bluetooth")
}

fn strip_dollar(s: &str) -> &str {
    s.strip_suffix('\n').unwrap_or(s)
}

fn is_addr(s: &str) -> bool {
    let s = strip_dollar(s);
    let b = s.as_bytes();
    if b.len() != 17 {
        return false;
    }
    b.iter().enumerate().all(|(i, c)| if i % 3 == 2 { *c == b':' } else { c.is_ascii_hexdigit() })
}

fn icon_kind(icon: &str) -> Option<&'static str> {
    Some(match icon {
        "audio-headset" | "audio-headphones" => "headphones",
        "audio-card" | "audio-speakers" | "multimedia-player" => "speaker",
        "input-keyboard" => "keyboard",
        "input-mouse" => "mouse",
        "input-tablet" => "tablet",
        "input-gaming" => "gamepad",
        "phone" | "modem" => "phone",
        "computer" => "computer",
        "video-display" => "display",
        "camera-photo" | "camera-video" => "camera",
        "printer" | "scanner" => "printer",
        "network-wireless" => "network",
        _ => return None,
    })
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "headphones" => "Headphones",
        "speaker" => "Speaker",
        "keyboard" => "Keyboard",
        "mouse" => "Mouse",
        "tablet" => "Drawing Tablet",
        "gamepad" => "Game Controller",
        "phone" => "Phone",
        "computer" => "Computer",
        "display" => "Display",
        "camera" => "Camera",
        "printer" => "Printer",
        "network" => "Network",
        "watch" => "Watch",
        _ => "Device",
    }
}

fn kind_of(icon: &str, cls: i64, appearance: i64) -> &'static str {
    if let Some(k) = icon_kind(icon) {
        return k;
    }
    let major = (cls >> 8) & 0x1F;
    let minor = (cls >> 2) & 0x3F;
    match major {
        0x01 => return "computer",
        0x02 => return "phone",
        0x04 => return if [0x01, 0x02, 0x06].contains(&minor) { "headphones" } else { "speaker" },
        0x05 => {
            let sub = minor & 0x0F;
            if sub == 0x01 || sub == 0x02 {
                return "gamepad";
            }
            if sub == 0x05 {
                return "tablet";
            }
            return match minor & 0x30 {
                0x20 => "mouse",
                _ => "keyboard",
            };
        }
        0x06 => {
            return if minor & 0x20 != 0 {
                "printer"
            } else if minor & 0x08 != 0 {
                "camera"
            } else {
                "display"
            }
        }
        0x07 => return "watch",
        _ => {}
    }
    let cat = appearance >> 6;
    if cat == 0x03 {
        return "watch";
    }
    if cat == 0x0F {
        return match appearance & 0x3F {
            0x02 => "mouse",
            0x03 | 0x04 => "gamepad",
            0x05 => "tablet",
            _ => "keyboard",
        };
    }
    if cat == 0x21 || cat == 0x25 {
        return if cat == 0x25 { "headphones" } else { "speaker" };
    }
    "bluetooth"
}

fn py_int(v: &Value) -> i64 {
    match v {
        Value::Number(n) => n.as_i64().unwrap_or_else(|| n.as_f64().map(|f| f.trunc() as i64).unwrap_or(0)),
        Value::Bool(b) => *b as i64,
        Value::String(s) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn has(v: &Value, k: &str) -> bool {
    v.as_object().map(|m| m.contains_key(k)).unwrap_or(false)
}

fn get_or<'a>(v: &'a Value, k: &str, default: &'a Value) -> &'a Value {
    v.as_object().and_then(|m| m.get(k)).unwrap_or(default)
}

fn profile_label(name: &str, desc: &str) -> String {
    let mut codec = String::new();
    let mut from = 0;
    while let Some(i) = desc[from..].find("codec ") {
        let start = from + i + 6;
        let run: String = desc[start..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
            .collect();
        if !run.is_empty() && desc[start + run.len()..].starts_with(')') {
            codec = run.trim().to_string();
            break;
        }
        from = start;
    }
    let base = if name.starts_with("a2dp") {
        "High Quality (A2DP)".to_string()
    } else if name.starts_with("headset") || name.starts_with("handsfree") || name.contains("hfp") || name.contains("hsp") {
        "Headset with Microphone (HFP)".to_string()
    } else if name.starts_with("bap") || name.contains("le-audio") {
        "LE Audio".to_string()
    } else if !desc.is_empty() {
        desc.to_string()
    } else {
        name.to_string()
    };
    if codec.is_empty() {
        base
    } else {
        format!("{} \u{b7} {}", base, codec)
    }
}

fn parse_cards(dump: &Value) -> Map<String, Value> {
    let mut cards = Map::new();
    let empty = Value::Array(vec![]);
    for o in dump.as_array().unwrap_or(&vec![]) {
        if pyjson::get(o, "type").as_str() != Some("PipeWire:Interface:Device") {
            continue;
        }
        let info = pyjson::get(o, "info");
        let props = pyjson::get(info, "props");
        if pyjson::get(props, "device.api").as_str() != Some("bluez5") {
            continue;
        }
        let addr = pyjson::str_or(pyjson::get(props, "api.bluez5.address"), "").to_uppercase();
        if addr.is_empty() {
            continue;
        }
        let params = pyjson::get(info, "params");
        let profile = pyjson::or(pyjson::get(params, "Profile"), &empty);
        let cur = profile.as_array().and_then(|a| a.first()).cloned().unwrap_or(json!({}));
        let mut profiles = vec![];
        for p in pyjson::or(pyjson::get(params, "EnumProfile"), &empty).as_array().unwrap_or(&vec![]) {
            let name = pyjson::text(get_or(p, "name", &json!("")));
            if name == "off" || name.is_empty() || pyjson::get(p, "available").as_str() == Some("no") {
                continue;
            }
            let desc = pyjson::text(get_or(p, "description", &json!("")));
            profiles.push(json!({"index": get_or(p, "index", &json!(0)).clone(), "name": name, "label": profile_label(&name, &desc)}));
        }
        cards.insert(
            addr,
            json!({"id": pyjson::get(o, "id").clone(), "profile": pyjson::text(get_or(&cur, "name", &json!(""))), "profiles": profiles}),
        );
    }
    cards
}

fn rfkill_blocked() -> (Option<bool>, bool) {
    let base = Path::new(&sys_root()).join("class").join("rfkill");
    let mut names: Vec<String> = match fs::read_dir(&base) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect(),
        Err(_) => return (None, false),
    };
    names.sort();
    let mut blocked: Option<bool> = None;
    let mut hard = false;
    for n in names {
        let d = base.join(&n);
        let read = |k: &str| fs::read_to_string(d.join(k)).map(|s| s.trim().to_string());
        let t = match read("type") {
            Ok(t) => t,
            Err(_) => continue,
        };
        if t != "bluetooth" {
            continue;
        }
        let soft = match read("soft") {
            Ok(s) => s == "1",
            Err(_) => continue,
        };
        match read("hard") {
            Ok(h) => hard = hard || h == "1",
            Err(_) => continue,
        }
        blocked = Some(match blocked {
            None => soft,
            Some(b) => b || soft,
        });
    }
    (blocked, hard)
}

fn which(name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
    path.split(':').any(|d| {
        let p = Path::new(if d.is_empty() { "." } else { d }).join(name);
        fs::metadata(&p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    })
}

fn parse_objects(objs: &Value, cards: &Map<String, Value>, blocked: (bool, bool), audio_profiles: bool) -> Value {
    let empty = Map::new();
    let objs = objs.as_object().unwrap_or(&empty);
    let mut adapters: Vec<Value> = vec![];
    let mut batteries: HashMap<String, i64> = HashMap::new();
    for (path, ifaces) in objs {
        if has(ifaces, "org.bluez.Adapter1") {
            let a = &ifaces["org.bluez.Adapter1"];
            let name = pyjson::text(pyjson::or(pyjson::get(a, "Alias"), get_or(a, "Name", &json!(""))));
            adapters.push(json!({
                "path": path,
                "address": pyjson::text(get_or(a, "Address", &json!(""))),
                "name": name,
                "system_name": pyjson::text(get_or(a, "Name", &json!(""))),
                "powered": pyjson::truthy(pyjson::get(a, "Powered")),
                "discoverable": pyjson::truthy(pyjson::get(a, "Discoverable")),
                "discoverable_timeout": py_int(pyjson::get(a, "DiscoverableTimeout")),
                "discovering": pyjson::truthy(pyjson::get(a, "Discovering")),
                "pairable": pyjson::truthy(pyjson::get(a, "Pairable")),
            }));
        }
        if has(ifaces, "org.bluez.Battery1") {
            batteries.insert(path.clone(), py_int(get_or(&ifaces["org.bluez.Battery1"], "Percentage", &json!(-1))));
        }
    }
    adapters.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let adapter = adapters.first();
    let mut devices: Vec<Value> = vec![];
    for (path, ifaces) in objs {
        let d = match ifaces.get("org.bluez.Device1") {
            Some(d) => d,
            None => continue,
        };
        if let Some(a) = adapter {
            if get_or(d, "Adapter", &a["path"]) != &a["path"] {
                continue;
            }
        }
        let addr = pyjson::text(get_or(d, "Address", &json!("")));
        let uuids: Vec<String> = pyjson::get(d, "UUIDs")
            .as_array()
            .map(|a| a.iter().map(|u| pyjson::text(u).to_lowercase()).collect())
            .unwrap_or_default();
        let name = pyjson::text(get_or(d, "Name", &json!("")));
        let alias = {
            let a = pyjson::text(get_or(d, "Alias", &json!("")));
            if !a.is_empty() {
                a
            } else if !name.is_empty() {
                name.clone()
            } else {
                addr.clone()
            }
        };
        let icon = pyjson::text(get_or(d, "Icon", &json!("")));
        let kind = kind_of(&icon, py_int(pyjson::get(d, "Class")), py_int(pyjson::get(d, "Appearance")));
        let has_uuid = |u: &str| uuids.iter().any(|x| x == u);
        let audio = [AUDIO_SINK, HANDSFREE, HEADSET, LE_AUDIO].iter().any(|u| has_uuid(u)) || kind == "headphones" || kind == "speaker";
        let card = cards.get(&addr.to_uppercase());
        devices.push(json!({
            "path": path,
            "address": addr,
            "name": alias,
            "system_name": name,
            "has_name": !name.is_empty() && name.replace('-', ":").to_uppercase() != addr.to_uppercase(),
            "icon": icon,
            "kind": kind,
            "kind_label": kind_label(kind),
            "paired": pyjson::truthy(pyjson::get(d, "Paired")) || pyjson::truthy(pyjson::get(d, "Bonded")),
            "trusted": pyjson::truthy(pyjson::get(d, "Trusted")),
            "blocked": pyjson::truthy(pyjson::get(d, "Blocked")),
            "connected": pyjson::truthy(pyjson::get(d, "Connected")),
            "rssi": if has(d, "RSSI") { json!(py_int(&d["RSSI"])) } else { Value::Null },
            "battery": batteries.get(path).copied().unwrap_or(-1),
            "audio": audio,
            "input": has_uuid(HID) || has_uuid(HOGP) || ["keyboard", "mouse", "gamepad", "tablet"].contains(&kind),
            "files": has_uuid(OBEX_PUSH) || kind == "phone" || kind == "computer",
            "legacy": pyjson::truthy(pyjson::get(d, "LegacyPairing")),
            "profile": card.map(|c| c["profile"].clone()).unwrap_or(json!("")),
            "profiles": card.map(|c| c["profiles"].clone()).unwrap_or(json!([])),
            "card": card.map(|c| c["id"].clone()).unwrap_or(Value::Null),
        }));
    }
    let lname = |d: &Value| d["name"].as_str().unwrap_or("").to_lowercase();
    let mut paired: Vec<Value> = devices.iter().filter(|d| d["paired"] == true).cloned().collect();
    paired.sort_by_key(|d| (d["connected"] != true, lname(d)));
    let mut nearby: Vec<Value> = devices.iter().filter(|d| d["paired"] != true && d["has_name"] == true).cloned().collect();
    nearby.sort_by_key(|d| (d["has_name"] != true, -(d["rssi"].as_i64().unwrap_or(-999)), lname(d)));
    let (soft, hard) = blocked;
    json!({
        "service": true,
        "available": adapter.is_some(),
        "adapter": adapter.map(|a| a["path"].clone()).unwrap_or(json!("")),
        "address": adapter.map(|a| a["address"].clone()).unwrap_or(json!("")),
        "name": adapter.map(|a| a["name"].clone()).unwrap_or(json!("")),
        "powered": adapter.map(|a| a["powered"] == true).unwrap_or(false),
        "discoverable": adapter.map(|a| a["discoverable"] == true).unwrap_or(false),
        "discoverable_timeout": adapter.map(|a| a["discoverable_timeout"].clone()).unwrap_or(json!(0)),
        "discovering": adapter.map(|a| a["discovering"] == true).unwrap_or(false),
        "blocked": soft,
        "hard_blocked": hard,
        "devices": paired,
        "nearby": nearby,
        "audio_profiles": !cards.is_empty() || audio_profiles,
    })
}

fn to_json(v: &Z) -> Value {
    match v {
        Z::U8(x) => json!(x),
        Z::Bool(x) => json!(x),
        Z::I16(x) => json!(x),
        Z::U16(x) => json!(x),
        Z::I32(x) => json!(x),
        Z::U32(x) => json!(x),
        Z::I64(x) => json!(x),
        Z::U64(x) => json!(x),
        Z::F64(x) => json!(x),
        Z::Str(s) => json!(s.as_str()),
        Z::Signature(s) => json!(s.to_string()),
        Z::ObjectPath(p) => json!(p.as_str()),
        Z::Value(b) => to_json(b),
        Z::Array(a) => {
            let items = a.inner();
            if !items.is_empty() && items.iter().all(|x| matches!(x, Z::U8(_))) {
                let bytes: Vec<u8> = items.iter().map(|x| if let Z::U8(b) = x { *b } else { 0 }).collect();
                json!(String::from_utf8_lossy(&bytes).into_owned())
            } else {
                Value::Array(items.iter().map(to_json).collect())
            }
        }
        Z::Dict(d) => {
            let mut m = Map::new();
            for (k, x) in d.iter() {
                m.insert(pyjson::text(&to_json(k)), to_json(x));
            }
            Value::Object(m)
        }
        Z::Structure(s) => Value::Array(s.fields().iter().map(to_json).collect()),
        #[allow(unreachable_patterns)]
        _ => Value::Null,
    }
}

fn dbus_error_text(e: &zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(name, detail, _) => {
            format!("GDBus.Error:{}: {}", name.as_str(), detail.clone().unwrap_or_default())
        }
        other => other.to_string(),
    }
}

fn call<B>(conn: &Connection, path: &str, iface: &str, method: &str, body: &B, interactive: bool, timeout: Duration) -> Result<Message, String>
where
    B: serde::ser::Serialize + zbus::zvariant::DynamicType,
{
    let mut builder = Message::method_call(path, method).map_err(|e| e.to_string())?;
    builder = builder.destination("org.bluez").map_err(|e| e.to_string())?;
    builder = builder.interface(iface).map_err(|e| e.to_string())?;
    if interactive {
        builder = builder.with_flags(Flags::AllowInteractiveAuth).map_err(|e| e.to_string())?;
    }
    let msg = builder.build(body).map_err(|e| e.to_string())?;
    let serial = msg.primary_header().serial_num();
    let (tx, rx) = mpsc::channel();
    let c = conn.clone();
    thread::spawn(move || {
        let iter = MessageIterator::from(&c);
        if let Err(e) = c.send(&msg) {
            let _ = tx.send(Err(dbus_error_text(&e)));
            return;
        }
        for m in iter {
            match m {
                Ok(m) if m.header().reply_serial() == Some(serial) => {
                    let r = if m.message_type() == MsgType::Error { Err(dbus_error_text(&zbus::Error::from(m))) } else { Ok(m) };
                    let _ = tx.send(r);
                    return;
                }
                Ok(_) => {}
                Err(e) => {
                    let _ = tx.send(Err(dbus_error_text(&e)));
                    return;
                }
            }
        }
    });
    match rx.recv_timeout(timeout) {
        Ok(r) => r,
        Err(_) => Err("Timeout was reached".into()),
    }
}

const T25: Duration = Duration::from_secs(25);

fn set_prop<'a>(conn: &Connection, path: &str, iface: &str, prop: &str, value: Z<'a>) -> Result<(), String> {
    call(conn, path, "org.freedesktop.DBus.Properties", "Set", &(iface, prop, value), true, T25).map(|_| ())
}

type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

fn objects(conn: &Connection) -> Option<Value> {
    let m = call(conn, "/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects", &(), true, T25).ok()?;
    let objs: Objects = m.body().deserialize().ok()?;
    let mut sorted: BTreeMap<String, HashMap<String, HashMap<String, OwnedValue>>> = BTreeMap::new();
    for (path, ifaces) in objs {
        sorted.insert(path.as_str().to_string(), ifaces);
    }
    let mut out = Map::new();
    for (path, ifaces) in sorted {
        let mut im = Map::new();
        let mut names: Vec<&String> = ifaces.keys().collect();
        names.sort();
        for iname in names {
            let props = &ifaces[iname];
            let mut keys: Vec<&String> = props.keys().collect();
            keys.sort();
            let mut pm = Map::new();
            for k in keys {
                pm.insert(k.clone(), to_json(&props[k]));
            }
            im.insert(iname.clone(), Value::Object(pm));
        }
        out.insert(path, Value::Object(im));
    }
    Some(Value::Object(out))
}

fn run_capture(args: &[&str], timeout: Duration) -> Option<(i32, String, String)> {
    let mut child = Command::new(args[0])
        .args(&args[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let mut so = child.stdout.take()?;
    let mut se = child.stderr.take()?;
    let (tx, rx) = mpsc::channel();
    let t2 = tx.clone();
    thread::spawn(move || {
        let mut s = String::new();
        let _ = so.read_to_string(&mut s);
        let _ = tx.send((0, s));
    });
    thread::spawn(move || {
        let mut s = String::new();
        let _ = se.read_to_string(&mut s);
        let _ = t2.send((1, s));
    });
    let end = Instant::now() + timeout;
    let mut out = String::new();
    let mut err = String::new();
    for _ in 0..2 {
        let left = end.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok((0, s)) => out = s,
            Ok((_, s)) => err = s,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let st = child.wait().ok()?;
    Some((st.code().unwrap_or(-1), out, err))
}

fn pw_cards() -> Map<String, Value> {
    if !which("pw-dump") {
        return Map::new();
    }
    match run_capture(&["pw-dump"], Duration::from_secs(5)) {
        Some((_, out, _)) => {
            let text = if out.is_empty() { "[]" } else { out.as_str() };
            match serde_json::from_str::<Value>(text) {
                Ok(v) => parse_cards(&v),
                Err(_) => Map::new(),
            }
        }
        None => Map::new(),
    }
}

fn no_service(reason: &str, blocked: (Option<bool>, bool)) -> Value {
    json!({"service": false, "available": false, "reason": reason, "devices": [], "nearby": [], "blocked": blocked.0.unwrap_or(false), "hard_blocked": blocked.1})
}

fn gather() -> Value {
    let blocked = rfkill_blocked();
    let conn = match Connection::system() {
        Ok(c) => c,
        Err(_) => return no_service("The system message bus is not running", blocked),
    };
    let objs = match objects(&conn) {
        Some(o) => o,
        None => return no_service("The Bluetooth service is not running", blocked),
    };
    let cards = pw_cards();
    parse_objects(&objs, &cards, (blocked.0.unwrap_or(false), blocked.1), which("pw-dump"))
}

fn friendly(msg: &str) -> String {
    let mut m = msg;
    if let Some(rest) = msg.strip_prefix("GDBus.Error:") {
        if let Some(i) = rest.find(' ') {
            if i > 0 {
                m = &rest[i + 1..];
            }
        }
    }
    let m = m.trim();
    let low = m.to_lowercase();
    let any = |xs: &[&str]| xs.iter().any(|x| low.contains(x));
    if any(&["page-timeout", "host is down", "timeout", "timed out"]) {
        return "The device did not answer. Make sure it is on and nearby.".into();
    }
    if any(&["authentication", "rejected", "canceled", "cancelled"]) {
        return "Pairing was declined or cancelled.".into();
    }
    if any(&["already exists", "alreadyexists"]) {
        return "The device is already paired.".into();
    }
    if any(&["in progress"]) {
        return "The device is busy. Try again in a moment.".into();
    }
    if any(&["not ready", "notready"]) {
        return "Bluetooth is off.".into();
    }
    if any(&["blocked"]) {
        return "Bluetooth is blocked by a hardware switch or airplane mode.".into();
    }
    if any(&["profile-unavailable", "protocol not available"]) {
        return "No supported audio or input service is available on this device.".into();
    }
    if any(&["not authorized", "notpermitted"]) {
        return "Not allowed to change Bluetooth.".into();
    }
    if m.is_empty() {
        "Bluetooth reported an error".into()
    } else {
        m.to_string()
    }
}

fn find(conn: &Connection, addr: &str) -> (String, Value) {
    if !is_addr(addr) {
        die(&format!("not a Bluetooth address: {}", addr), 2);
    }
    let objs = objects(conn).unwrap_or(json!({}));
    if let Some(m) = objs.as_object() {
        for (path, ifaces) in m {
            if let Some(d) = ifaces.get("org.bluez.Device1") {
                if pyjson::text(get_or(d, "Address", &json!(""))).to_uppercase() == addr.to_uppercase() {
                    return (path.clone(), d.clone());
                }
            }
        }
    }
    die(&format!("no device {}", addr), 1)
}

fn adapter_path(conn: &Connection) -> String {
    let objs = objects(conn).unwrap_or(json!({}));
    let mut paths: Vec<String> = objs
        .as_object()
        .map(|m| m.iter().filter(|(_, i)| has(i, "org.bluez.Adapter1")).map(|(p, _)| p.clone()).collect())
        .unwrap_or_default();
    paths.sort();
    match paths.into_iter().next() {
        Some(p) => p,
        None => die("no Bluetooth adapter found", 1),
    }
}

fn rfkill_unblock() -> bool {
    if let Ok(mut f) = fs::OpenOptions::new().write(true).open("/dev/rfkill") {
        let mut ev = [0u8; 8];
        ev[..4].copy_from_slice(&0u32.to_ne_bytes());
        ev[4] = 2;
        ev[5] = 3;
        if f.write(&ev).is_ok() {
            return true;
        }
    }
    if which("rfkill") {
        return Command::new("rfkill")
            .args(["unblock", "bluetooth"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    false
}

fn cmd_power(conn: &Connection, on: bool) {
    let path = adapter_path(conn);
    if on && rfkill_blocked().0 == Some(true) {
        rfkill_unblock();
        thread::sleep(Duration::from_millis(400));
    }
    if let Err(e) = set_prop(conn, &path, "org.bluez.Adapter1", "Powered", Z::Bool(on)) {
        if on && e.to_lowercase().contains("blocked") && rfkill_unblock() {
            thread::sleep(Duration::from_millis(400));
            match set_prop(conn, &path, "org.bluez.Adapter1", "Powered", Z::Bool(true)) {
                Ok(()) => return,
                Err(e2) => die(&friendly(&e2), 1),
            }
        }
        die(&friendly(&e), 1);
    }
}

extern "C" fn on_signal(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

fn sleep_interruptible(d: Duration) {
    INTERRUPTED.store(false, Ordering::SeqCst);
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as usize);
        libc::signal(libc::SIGTERM, on_signal as *const () as usize);
    }
    let end = Instant::now() + d;
    while !INTERRUPTED.load(Ordering::SeqCst) {
        let now = Instant::now();
        if now >= end {
            break;
        }
        thread::sleep((end - now).min(Duration::from_millis(100)));
    }
}

fn cmd_scan(conn: &Connection, seconds: i64) {
    let path = adapter_path(conn);
    let mut filter: HashMap<&str, Z> = HashMap::new();
    filter.insert("Transport", Z::from("auto"));
    filter.insert("DuplicateData", Z::Bool(false));
    let _ = call(conn, &path, "org.bluez.Adapter1", "SetDiscoveryFilter", &(filter,), true, T25);
    if let Err(e) = call(conn, &path, "org.bluez.Adapter1", "StartDiscovery", &(), true, T25) {
        if !e.to_lowercase().replace(' ', "").contains("inprogress") {
            die(&friendly(&e), 1);
        }
    }
    sleep_interruptible(Duration::from_secs(seconds.max(1) as u64));
    let _ = call(conn, &path, "org.bluez.Adapter1", "StopDiscovery", &(), true, T25);
    println!("done");
}

struct Files {
    prompt: PathBuf,
    reply: PathBuf,
    done: PathBuf,
}

fn files(addr: &str) -> Files {
    let key = addr.to_uppercase().replace(':', "_");
    let rt = runtime();
    Files {
        prompt: rt.join(format!("{}.prompt", key)),
        reply: rt.join(format!("{}.reply", key)),
        done: rt.join(format!("{}.done", key)),
    }
}

fn ensure_runtime() {
    let _ = fs::DirBuilder::new().recursive(true).mode(0o700).create(runtime());
}

fn write_json(path: &Path, v: &Value) {
    ensure_runtime();
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    if fs::write(&tmp, pyjson::dumps(v)).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

fn take(path: &Path) -> Option<String> {
    let text = fs::read(path).ok()?;
    fs::remove_file(path).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

fn prompt_for(method: &str, args: &[Value]) -> Option<Map<String, Value>> {
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
    let v = match method {
        "RequestPinCode" => json!({"type": "pin", "needs": "pin"}),
        "DisplayPinCode" => json!({"type": "display-pin", "code": pyjson::text(&arg(1))}),
        "RequestPasskey" => json!({"type": "passkey", "needs": "passkey"}),
        "DisplayPasskey" => json!({"type": "display-passkey", "code": format!("{:06}", py_int(&arg(1))), "entered": py_int(&arg(2))}),
        "RequestConfirmation" => json!({"type": "confirm", "code": format!("{:06}", py_int(&arg(1))), "needs": "confirm"}),
        _ => return None,
    };
    v.as_object().cloned()
}

#[derive(Debug, PartialEq)]
enum Answer {
    Unit,
    Str(String),
    U32(u32),
}

fn answer_for(method: &str, reply: &str) -> Option<Answer> {
    let reply = reply.trim();
    if ["", "no", "cancel", "reject"].contains(&reply) {
        return None;
    }
    match method {
        "RequestPinCode" => {
            if reply.len() <= 16 && reply.chars().all(|c| c.is_ascii_alphanumeric()) {
                Some(Answer::Str(reply.to_string()))
            } else {
                None
            }
        }
        "RequestPasskey" => {
            if reply.len() <= 6 && reply.chars().all(|c| c.is_ascii_digit()) {
                reply.parse().ok().map(Answer::U32)
            } else {
                None
            }
        }
        "RequestConfirmation" => {
            if ["yes", "confirm", "ok"].contains(&reply) {
                Some(Answer::Unit)
            } else {
                None
            }
        }
        _ => None,
    }
}

enum Reply {
    Cancel,
    Text(String),
}

type Pending = Arc<Mutex<Option<(String, async_channel::Sender<Reply>)>>>;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

struct Agent {
    pending: Pending,
    addr: String,
    name: String,
    prompt: PathBuf,
}

impl Agent {
    fn show(&self, method: &str, args: &[Value]) {
        if let Some(mut p) = prompt_for(method, args) {
            p.insert("address".into(), json!(self.addr));
            p.insert("name".into(), json!(self.name));
            write_json(&self.prompt, &Value::Object(p));
        }
    }

    async fn ask(&self, method: &str, args: &[Value]) -> Result<Answer, AgentError> {
        self.show(method, args);
        let (tx, rx) = async_channel::bounded(1);
        *self.pending.lock().unwrap() = Some((method.to_string(), tx));
        match rx.recv().await {
            Ok(Reply::Cancel) => Err(AgentError::Canceled("Canceled".into())),
            Ok(Reply::Text(t)) => answer_for(method, &t).ok_or_else(|| AgentError::Rejected("Rejected".into())),
            Err(_) => Err(AgentError::Rejected("Rejected".into())),
        }
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    async fn release(&self) {}

    async fn request_pin_code(&self, device: OwnedObjectPath) -> Result<String, AgentError> {
        match self.ask("RequestPinCode", &[json!(device.as_str())]).await? {
            Answer::Str(s) => Ok(s),
            _ => Err(AgentError::Rejected("Rejected".into())),
        }
    }

    async fn display_pin_code(&self, device: OwnedObjectPath, pincode: String) {
        self.show("DisplayPinCode", &[json!(device.as_str()), json!(pincode)]);
    }

    async fn request_passkey(&self, device: OwnedObjectPath) -> Result<u32, AgentError> {
        match self.ask("RequestPasskey", &[json!(device.as_str())]).await? {
            Answer::U32(n) => Ok(n),
            _ => Err(AgentError::Rejected("Rejected".into())),
        }
    }

    async fn display_passkey(&self, device: OwnedObjectPath, passkey: u32, entered: u16) {
        self.show("DisplayPasskey", &[json!(device.as_str()), json!(passkey), json!(entered)]);
    }

    async fn request_confirmation(&self, device: OwnedObjectPath, passkey: u32) -> Result<(), AgentError> {
        match self.ask("RequestConfirmation", &[json!(device.as_str()), json!(passkey)]).await? {
            Answer::Unit => Ok(()),
            _ => Err(AgentError::Rejected("Rejected".into())),
        }
    }

    async fn request_authorization(&self, _device: OwnedObjectPath) {}

    async fn authorize_service(&self, _device: OwnedObjectPath, _uuid: String) {}

    async fn cancel(&self) {
        if let Some((_, tx)) = self.pending.lock().unwrap().take() {
            let _ = tx.try_send(Reply::Cancel);
        }
        write_json(&self.prompt, &json!({"type": "cancelled"}));
    }
}

enum Event {
    Paired(Result<Message, String>),
    Connected,
}

fn cmd_pair(conn: &Connection, addr: &str, timeout: u64) {
    let (path, d) = find(conn, addr);
    let f = files(addr);
    for p in [&f.prompt, &f.reply, &f.done] {
        let _ = fs::remove_file(p);
    }
    ensure_runtime();
    let pending: Pending = Arc::new(Mutex::new(None));
    let agent_path = format!("/org/kwickos/bluetooth/agent{}", std::process::id());
    let name = {
        let a = pyjson::text(get_or(&d, "Alias", &json!("")));
        let n = pyjson::text(get_or(&d, "Name", &json!("")));
        if !a.is_empty() {
            a
        } else if !n.is_empty() {
            n
        } else {
            addr.to_string()
        }
    };
    let agent = Agent { pending: pending.clone(), addr: addr.to_string(), name, prompt: f.prompt.clone() };
    if let Err(e) = conn.object_server().at(agent_path.as_str(), agent) {
        die(&friendly(&dbus_error_text(&e)), 1);
    }
    let op = ObjectPath::try_from(agent_path.as_str()).unwrap();
    if let Err(e) = call(conn, "/org/bluez", "org.bluez.AgentManager1", "RegisterAgent", &(op.clone(), "KeyboardDisplay"), true, T25) {
        let _ = conn.object_server().remove::<Agent, _>(agent_path.as_str());
        die(&friendly(&e), 1);
    }
    let (tx, rx) = mpsc::channel::<Event>();
    {
        let c = conn.clone();
        let p = path.clone();
        let tx = tx.clone();
        thread::spawn(move || {
            let r = call(&c, &p, "org.bluez.Device1", "Pair", &(), false, Duration::from_secs(timeout));
            let _ = tx.send(Event::Paired(r));
        });
    }
    let mut result: Option<Value> = None;
    let finish = |result: &mut Option<Value>, ok: bool, error: &str| {
        if result.is_none() {
            let r = json!({"done": true, "ok": ok, "error": error, "address": addr});
            write_json(&f.done, &r);
            *result = Some(r);
        }
    };
    let deadline = Instant::now() + Duration::from_secs(timeout + 35);
    let mut last_cancel = Instant::now();
    while result.is_none() {
        let now = Instant::now();
        if now >= deadline {
            finish(&mut result, false, "Pairing timed out.");
            break;
        }
        match rx.recv_timeout((deadline - now).min(Duration::from_millis(150))) {
            Ok(Event::Paired(Err(e))) => {
                if e.to_lowercase().replace(' ', "").contains("alreadyexists") {
                    finish(&mut result, true, "");
                } else {
                    finish(&mut result, false, &friendly(&e));
                }
            }
            Ok(Event::Paired(Ok(_))) => {
                let _ = set_prop(conn, &path, "org.bluez.Device1", "Trusted", Z::Bool(true));
                let c = conn.clone();
                let p = path.clone();
                let tx = tx.clone();
                thread::spawn(move || {
                    let _ = call(&c, &p, "org.bluez.Device1", "Connect", &(), false, Duration::from_secs(30));
                    let _ = tx.send(Event::Connected);
                });
            }
            Ok(Event::Connected) => finish(&mut result, true, ""),
            Err(_) => {}
        }
        if result.is_some() {
            break;
        }
        let mut guard = pending.lock().unwrap();
        if guard.is_some() {
            if let Some(text) = take(&f.reply) {
                let (_, sender) = guard.take().unwrap();
                let reply = if text.trim() == "cancel" { Reply::Cancel } else { Reply::Text(text) };
                let _ = sender.try_send(reply);
            }
        } else if last_cancel.elapsed() >= Duration::from_millis(300) {
            last_cancel = Instant::now();
            drop(guard);
            if let Some(text) = take(&f.reply) {
                if text.trim() == "cancel" {
                    let _ = call(conn, &path, "org.bluez.Device1", "CancelPairing", &(), true, T25);
                }
            }
        }
    }
    let _ = call(conn, "/org/bluez", "org.bluez.AgentManager1", "UnregisterAgent", &(op,), true, T25);
    let _ = conn.object_server().remove::<Agent, _>(agent_path.as_str());
    let r = result.unwrap();
    println!("{}", pyjson::dumps(&r));
    if r["ok"] != true {
        std::process::exit(1);
    }
}

fn cmd_prompt(addr: &str, timeout: i64, since: f64) {
    if !is_addr(addr) {
        die(&format!("not a Bluetooth address: {}", addr), 2);
    }
    let f = files(addr);
    let end = Instant::now() + Duration::from_secs(timeout.max(1) as u64);
    while Instant::now() < end {
        if let Some(text) = take(&f.prompt) {
            if !text.is_empty() {
                println!("{}", text.trim());
                return;
            }
        }
        if let Ok(md) = fs::metadata(&f.done) {
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            if mtime >= since {
                if let Ok(t) = fs::read(&f.done) {
                    println!("{}", String::from_utf8_lossy(&t).trim());
                    return;
                }
            }
        }
        thread::sleep(Duration::from_millis(150));
    }
    println!("{}", pyjson::dumps(&json!({"type": "none"})));
}

fn valid_reply(v: &str) -> bool {
    let v = strip_dollar(v);
    ["yes", "no", "cancel"].contains(&v) || (!v.is_empty() && v.len() <= 16 && v.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn cmd_reply(addr: &str, value: &str) {
    if !is_addr(addr) {
        die(&format!("not a Bluetooth address: {}", addr), 2);
    }
    if !valid_reply(value) {
        die("reply takes yes, no, cancel or a PIN", 2);
    }
    ensure_runtime();
    let p = files(addr).reply;
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    if let Err(e) = fs::write(&tmp, value).and_then(|_| fs::rename(&tmp, &p)) {
        die(&e.to_string(), 1);
    }
    println!("ok");
}

fn wanted(member: &str, body: Option<(String, HashMap<String, OwnedValue>, Vec<String>)>) -> bool {
    if member == "PropertiesChanged" {
        if let Some((iface, changed, invalidated)) = body {
            if iface == "org.bluez.Device1" {
                return changed.keys().any(|k| !RSSI_ONLY.contains(&k.as_str())) || !invalidated.is_empty();
            }
        }
    }
    true
}

fn cmd_watch(timeout: i64) {
    let secs = Duration::from_secs(timeout.max(1) as u64);
    let conn = match Connection::system() {
        Ok(c) => c,
        Err(_) => {
            thread::sleep(secs);
            println!("timeout");
            return;
        }
    };
    let (tx, rx) = mpsc::channel::<String>();
    let rules = [
        MatchRule::builder().msg_type(MsgType::Signal).sender("org.bluez").map(|b| b.build()),
        MatchRule::builder()
            .msg_type(MsgType::Signal)
            .sender("org.freedesktop.DBus")
            .and_then(|b| b.interface("org.freedesktop.DBus"))
            .and_then(|b| b.member("NameOwnerChanged"))
            .and_then(|b| b.path("/org/freedesktop/DBus"))
            .and_then(|b| b.arg(0, "org.bluez"))
            .map(|b| b.build()),
    ];
    for rule in rules.into_iter().flatten() {
        let it = match MessageIterator::for_match_rule(rule, &conn, None) {
            Ok(i) => i,
            Err(_) => continue,
        };
        let tx = tx.clone();
        thread::spawn(move || {
            for m in it.flatten() {
                let h = m.header();
                let member = h.member().map(|x| x.to_string()).unwrap_or_default();
                let body = if member == "PropertiesChanged" { m.body().deserialize().ok() } else { None };
                if wanted(&member, body) && tx.send(member).is_err() {
                    return;
                }
            }
        });
    }
    drop(tx);
    let mut end = Instant::now() + secs;
    let mut event = String::new();
    loop {
        let now = Instant::now();
        if now >= end {
            break;
        }
        match rx.recv_timeout(end - now) {
            Ok(m) => {
                if event.is_empty() {
                    event = m;
                    end = end.min(Instant::now() + Duration::from_millis(350));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => thread::sleep(end - Instant::now()),
        }
    }
    println!("{}", if event.is_empty() { "timeout".to_string() } else { event });
}

fn cmd_profile(addr: &str, profile: &str) {
    let cards = pw_cards();
    let card = match cards.get(&addr.to_uppercase()) {
        Some(c) => c.clone(),
        None => die(&format!("no audio device for {}", addr), 1),
    };
    let p = card["profiles"].as_array().and_then(|a| a.iter().find(|x| x["name"] == profile)).cloned();
    let p = match p {
        Some(p) => p,
        None => die(&format!("unknown profile {}", profile), 2),
    };
    if !which("pw-cli") {
        die("pw-cli is not installed", 1);
    }
    let id = pyjson::text(&card["id"]);
    let body = format!("{{ index: {}, save: true }}", py_int(&p["index"]));
    match run_capture(&["pw-cli", "set-param", &id, "Profile", &body], Duration::from_secs(10)) {
        Some((0, _, _)) => println!("ok"),
        Some((_, out, err)) => {
            let t = if err.is_empty() { out } else { err };
            let t = t.trim();
            die(if t.is_empty() { "could not change the profile" } else { t }, 1)
        }
        None => die("pw-cli timed out", 1),
    }
}

fn is_num(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn options(args: &[String]) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut i = 0;
    while i + 1 < args.len() {
        if args[i].starts_with("--") && is_num(strip_dollar(&args[i + 1])) && !args[i + 1].ends_with("\n\n") {
            out.insert(args[i][2..].to_string(), args[i + 1].clone());
        }
        i += 2;
    }
    out
}

fn opt_int(o: &HashMap<String, String>, k: &str, default: i64) -> i64 {
    match o.get(k) {
        None => default,
        Some(v) => match v.trim().parse::<i64>() {
            Ok(n) => n,
            Err(_) => die(&format!("invalid literal for int() with base 10: '{}'", v), 1),
        },
    }
}

fn fixture(cmd: &str, rest: &[String]) {
    let path = std::env::var("KWICK_BLUEZ_FIXTURE").unwrap_or_default();
    let fx: Value = match fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => die(&e, 1),
    };
    match cmd {
        "state" => {
            let cards = parse_cards(get_or(&fx, "pw-dump", &json!([])));
            let blocked = (pyjson::truthy(get_or(&fx, "blocked", &json!(false))), pyjson::truthy(get_or(&fx, "hard_blocked", &json!(false))));
            let mut st = parse_objects(get_or(&fx, "objects", &json!({})), &cards, blocked, false);
            st["audio_profiles"] = json!(!cards.is_empty());
            println!("{}", pyjson::dumps(&st));
        }
        "watch" | "scan" | "prompt" => {
            let o = if cmd == "prompt" { options(rest.get(1..).unwrap_or(&[])) } else { options(rest) };
            let all = options(rest);
            let mut pick = HashMap::new();
            pick.insert("t".to_string(), o.get("timeout").or(all.get("seconds")).cloned().unwrap_or_else(|| "60".into()));
            let secs = opt_int(&pick, "t", 60);
            thread::sleep(Duration::from_secs(secs.max(0) as u64));
            println!("timeout");
        }
        _ => println!("ok"),
    }
}

fn on_off(rest: &[String], what: &str) -> bool {
    match rest.first().map(|s| s.as_str()) {
        Some("on") => true,
        Some("off") => false,
        _ => die(&format!("{} takes on or off", what), 2),
    }
}

fn bad_name(name: &str) -> bool {
    name.len() > 248 || name.chars().any(|c| (c as u32) < 32)
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        die("missing command", 2);
    }
    let cmd = argv[0].as_str();
    let rest = &argv[1..];
    let arg0 = rest.first().cloned().unwrap_or_default();
    if std::env::var("KWICK_BLUEZ_FIXTURE").map(|v| !v.is_empty()).unwrap_or(false) {
        fixture(cmd, rest);
        return;
    }
    match cmd {
        "state" => {
            println!("{}", pyjson::dumps(&gather()));
            return;
        }
        "watch" => {
            cmd_watch(opt_int(&options(rest), "timeout", 90));
            return;
        }
        "prompt" => {
            let o = options(rest.get(1..).unwrap_or(&[]));
            let since = match o.get("since") {
                None => 0.0,
                Some(v) => v.trim().parse::<f64>().unwrap_or_else(|_| die(&format!("could not convert string to float: '{}'", v), 1)),
            };
            cmd_prompt(&arg0, opt_int(&o, "timeout", 60), since);
            return;
        }
        "reply" => {
            cmd_reply(&arg0, rest.get(1).map(|s| s.as_str()).unwrap_or(""));
            return;
        }
        "cancel" => {
            cmd_reply(&arg0, "cancel");
            return;
        }
        "profile" => {
            if rest.len() < 2 {
                die("profile needs an address and a profile", 2);
            }
            if !is_addr(&rest[0]) {
                die(&format!("not a Bluetooth address: {}", rest[0]), 2);
            }
            cmd_profile(&rest[0], &rest[1]);
            return;
        }
        _ => {}
    }
    let conn = match Connection::system() {
        Ok(c) => c,
        Err(e) => die(&format!("cannot reach the system bus: {}", e), 1),
    };
    let r: Result<(), String> = match cmd {
        "power" => {
            let on = on_off(rest, "power");
            cmd_power(&conn, on);
            Ok(())
        }
        "discoverable" => {
            let on = on_off(rest, "discoverable");
            let path = adapter_path(&conn);
            let first = if on { set_prop(&conn, &path, "org.bluez.Adapter1", "DiscoverableTimeout", Z::U32(DISCOVERABLE_TIMEOUT_SECS)) } else { Ok(()) };
            first.and_then(|_| set_prop(&conn, &path, "org.bluez.Adapter1", "Discoverable", Z::Bool(on)))
        }
        "name" => {
            let name = rest.join(" ").trim().to_string();
            if name.is_empty() || bad_name(&name) {
                die("names are 1 to 248 bytes", 2);
            }
            let path = adapter_path(&conn);
            set_prop(&conn, &path, "org.bluez.Adapter1", "Alias", Z::from(name.as_str()))
        }
        "scan" => {
            cmd_scan(&conn, opt_int(&options(rest), "seconds", 30).min(300));
            return;
        }
        "pair" => {
            cmd_pair(&conn, &arg0, 90);
            return;
        }
        "connect" | "disconnect" => {
            let (path, _) = find(&conn, &arg0);
            let m = if cmd == "connect" { "Connect" } else { "Disconnect" };
            call(&conn, &path, "org.bluez.Device1", m, &(), true, Duration::from_secs(35)).map(|_| ())
        }
        "remove" => {
            let (path, _) = find(&conn, &arg0);
            let ad = adapter_path(&conn);
            let op = ObjectPath::try_from(path.as_str()).map_err(|e| e.to_string());
            op.and_then(|op| call(&conn, &ad, "org.bluez.Adapter1", "RemoveDevice", &(op,), true, T25).map(|_| ()))
        }
        "rename" => {
            if rest.is_empty() {
                die("rename needs an address", 2);
            }
            let (path, _) = find(&conn, &rest[0]);
            let name = rest[1..].join(" ").trim().to_string();
            if bad_name(&name) {
                die("names are at most 248 bytes", 2);
            }
            set_prop(&conn, &path, "org.bluez.Device1", "Alias", Z::from(name.as_str()))
        }
        "trust" => {
            if rest.len() < 2 || !matches!(rest[1].as_str(), "on" | "off") {
                die("trust takes an address and on or off", 2);
            }
            let (path, _) = find(&conn, &rest[0]);
            set_prop(&conn, &path, "org.bluez.Device1", "Trusted", Z::Bool(rest[1] == "on"))
        }
        _ => die(&format!("unknown command {}", cmd), 2),
    };
    if let Err(e) = r {
        die(&friendly(&e), 1);
    }
    println!("ok");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_and_appearance() {
        assert_eq!(kind_of("", 0x240404, 0), "headphones");
        assert_eq!(kind_of("", 0x240414, 0), "speaker");
        assert_eq!(kind_of("", 0x002540, 0), "keyboard");
        assert_eq!(kind_of("", 0x002580, 0), "mouse");
        assert_eq!(kind_of("", 0x002508, 0), "gamepad");
        assert_eq!(kind_of("", 0x5A020C, 0), "phone");
        assert_eq!(kind_of("", 0x1C010C, 0), "computer");
        assert_eq!(kind_of("", 0x000704, 0), "watch");
        assert_eq!(kind_of("", 0, 0x00C1), "watch");
        assert_eq!(kind_of("", 0, 0x03C2), "mouse");
        assert_eq!(kind_of("", 0, 0x0941), "headphones");
        assert_eq!(kind_of("input-gaming", 0, 0), "gamepad");
        assert_eq!(kind_of("something-new", 0, 0), "bluetooth");
    }

    #[test]
    fn prompts() {
        let v = |m: &str, a: Vec<Value>| prompt_for(m, &a).map(Value::Object);
        assert_eq!(v("RequestConfirmation", vec![json!("/d"), json!(4821)]), Some(json!({"type": "confirm", "code": "004821", "needs": "confirm"})));
        assert_eq!(v("DisplayPasskey", vec![json!("/d"), json!(123456), json!(2)]), Some(json!({"type": "display-passkey", "code": "123456", "entered": 2})));
        assert_eq!(v("DisplayPinCode", vec![json!("/d"), json!("0000")]), Some(json!({"type": "display-pin", "code": "0000"})));
        assert_eq!(v("RequestPinCode", vec![json!("/d")]).unwrap()["needs"], "pin");
        assert_eq!(v("Release", vec![]), None);
    }

    #[test]
    fn answers() {
        assert_eq!(answer_for("RequestConfirmation", "yes"), Some(Answer::Unit));
        assert_eq!(answer_for("RequestConfirmation", "no"), None);
        assert_eq!(answer_for("RequestPinCode", "0000\n"), Some(Answer::Str("0000".into())));
        assert_eq!(answer_for("RequestPasskey", "123456"), Some(Answer::U32(123456)));
        assert_eq!(answer_for("RequestPasskey", "1234567"), None);
        assert_eq!(answer_for("RequestPinCode", "00;00"), None);
        assert_eq!(answer_for("RequestPinCode", "cancel"), None);
    }

    fn props(iface: &str, keys: &[&str], invalidated: Vec<String>) -> Option<(String, HashMap<String, OwnedValue>, Vec<String>)> {
        let mut m = HashMap::new();
        for k in keys {
            m.insert(k.to_string(), OwnedValue::from(1u32));
        }
        Some((iface.to_string(), m, invalidated))
    }

    #[test]
    fn signal_filter() {
        assert!(!wanted("PropertiesChanged", props("org.bluez.Device1", &["RSSI"], vec![])));
        assert!(wanted("PropertiesChanged", props("org.bluez.Device1", &["Connected"], vec![])));
        assert!(wanted("PropertiesChanged", props("org.bluez.Device1", &["RSSI"], vec!["Name".into()])));
        assert!(wanted("PropertiesChanged", props("org.bluez.Adapter1", &["Powered"], vec![])));
        assert!(wanted("InterfacesAdded", None));
    }

    #[test]
    fn friendly_errors() {
        assert!(friendly("GDBus.Error:org.bluez.Error.Failed: br-connection-page-timeout").contains("did not answer"));
        assert!(friendly("GDBus.Error:org.bluez.Error.AuthenticationRejected: Authentication Rejected").contains("declined"));
        assert!(friendly("GDBus.Error:org.bluez.Error.Blocked: Blocked through rfkill").contains("hardware switch"));
        assert_eq!(friendly("GDBus.Error:org.bluez.Error.Weird: odd thing"), "odd thing");
        assert!(friendly("Timeout was reached").contains("did not answer"));
        assert_eq!(friendly(""), "Bluetooth reported an error");
    }

    #[test]
    fn option_pairs() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let o = options(&s(&["--seconds", "120", "--tag", "kwickset5"]));
        assert_eq!(o.len(), 1);
        assert_eq!(o["seconds"], "120");
        let o = options(&s(&["--timeout", "100", "--since", "1796200000"]));
        assert_eq!((o["timeout"].as_str(), o["since"].as_str()), ("100", "1796200000"));
        assert!(options(&s(&["x", "--timeout", "5"])).is_empty());
    }

    #[test]
    fn addresses_and_replies() {
        assert!(is_addr("AC:80:0A:12:34:56"));
        assert!(is_addr("ac:80:0a:12:34:56\n"));
        assert!(!is_addr("not-an-address"));
        assert!(!is_addr("AC:80:0A:12:34"));
        assert!(valid_reply("0000"));
        assert!(valid_reply("cancel"));
        assert!(!valid_reply("bad;value"));
        assert!(!valid_reply(""));
        assert!(!valid_reply("12345678901234567"));
    }

    #[test]
    fn profile_labels() {
        assert_eq!(profile_label("a2dp-sink-ldac", "High Fidelity Playback (A2DP Sink, codec LDAC)"), "High Quality (A2DP) \u{b7} LDAC");
        assert_eq!(profile_label("headset-head-unit", "Headset Head Unit (HSP/HFP, codec mSBC)"), "Headset with Microphone (HFP) \u{b7} mSBC");
        assert_eq!(profile_label("odd", "Odd thing"), "Odd thing");
        assert_eq!(profile_label("odd", ""), "odd");
        assert_eq!(profile_label("bap-sink", "codec x, codec LC3)"), "LE Audio \u{b7} LC3");
    }

    #[test]
    fn rfkill_from_sysfs() {
        let d = std::env::temp_dir().join(format!("kwick-bluez-rfkill-{}", std::process::id()));
        for (n, typ, soft, hard) in [("rfkill0", "wlan", "0", "0"), ("rfkill1", "bluetooth", "1", "0")] {
            let p = d.join("class").join("rfkill").join(n);
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("type"), format!("{}\n", typ)).unwrap();
            fs::write(p.join("soft"), format!("{}\n", soft)).unwrap();
            fs::write(p.join("hard"), format!("{}\n", hard)).unwrap();
        }
        std::env::set_var("KWICK_SYS", &d);
        assert_eq!(rfkill_blocked(), (Some(true), false));
        std::env::set_var("KWICK_SYS", d.join("missing"));
        assert_eq!(rfkill_blocked(), (None, false));
        std::env::remove_var("KWICK_SYS");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn variants_become_json() {
        let v = Z::from(vec![104u8, 105]);
        assert_eq!(to_json(&v), json!("hi"));
        assert_eq!(to_json(&Z::from("x")), json!("x"));
        assert_eq!(to_json(&Z::I16(-40)), json!(-40));
    }

    #[test]
    fn discoverable_timeout_is_finite() {
        assert_eq!(DISCOVERABLE_TIMEOUT_SECS, 180);
    }

    #[test]
    fn sleep_interruptible_traps_sigterm() {
        let start = Instant::now();
        let handle = thread::spawn(|| {
            thread::sleep(Duration::from_millis(80));
            unsafe {
                libc::kill(libc::getpid(), libc::SIGTERM);
            }
        });
        sleep_interruptible(Duration::from_secs(5));
        handle.join().unwrap();
        assert!(INTERRUPTED.load(Ordering::SeqCst));
        assert!(start.elapsed() < Duration::from_secs(2));
        INTERRUPTED.store(false, Ordering::SeqCst);
    }
}
