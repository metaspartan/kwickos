mod dbus;
#[allow(dead_code)]
mod pyjson;
mod qr;

use dbus::Var;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PROG: &str = "kwick-network";

const USAGE: &str = "usage: kwick-network <command> [args]

  status [--json]                 Wi-Fi, hotspot and connectivity summary
  state                           everything the Network settings page shows, as JSON
  watch [--timeout S]             wait until NetworkManager reports a change
  scan                            ask the Wi-Fi devices for a fresh scan
  wifi on|off                     switch Wi-Fi
  connect <ssid|uuid>             join a known or open network
  join --ssid S [options]         join a network with a password or 802.1X login
       --security open|owe|wep|psk|sae|eap  --hidden  --device D
       --eap peap|ttls|tls|pwd  --phase2 mschapv2|pap|gtc|md5
       --identity U  --anonymous A  --ca-cert PATH  --secret-file F
  disconnect <device>             disconnect a device
  up <uuid> | down <uuid>         activate or deactivate a connection
  forget <uuid>                   delete a saved network
  apply <uuid> <json>             several set changes at once, one reconnect
  set <uuid> <key> <value...>     autoconnect on|off, priority N, metered yes|no|auto,
                                  mac permanent|stable|random|default, ipv4 auto|manual|off ADDR/P GW,
                                  ipv6 auto|manual|link-local|off ADDR/P GW, dns auto|LIST,
                                  dot default|on|opportunistic|off, rename NAME
  password <uuid>                 print the saved Wi-Fi password
  share <uuid> [--json]           Wi-Fi QR code for a saved network
  hotspot on|off|status|configure [--ssid S] [--band auto|2.4|5] [--secret-file F]
  proxy [none|auto|pac URL|manual HOST:PORT [BYPASS]]
  qr <text>                       QR code rows for any text
";

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn home() -> String {
    env_nonempty("HOME").unwrap_or_else(|| "/".into())
}

fn config() -> String {
    env_nonempty("XDG_CONFIG_HOME").unwrap_or_else(|| format!("{}/.config", home()))
}

fn sys() -> String {
    env_or("KWICK_SYS", "/sys")
}

fn etc() -> String {
    env_or("KWICK_ETC", "/etc")
}

fn run_dir() -> String {
    env_or("KWICK_RUN", "/run")
}

fn nmcli() -> String {
    env_or("KWICK_NMCLI", "nmcli")
}

fn join(a: &str, b: &[&str]) -> String {
    let mut p = std::path::PathBuf::from(a);
    for x in b {
        p.push(x);
    }
    p.to_string_lossy().into_owned()
}

fn die(msg: &str, code: i32) -> ! {
    eprintln!("{}: {}", PROG, msg);
    std::process::exit(code)
}

fn is_ws(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn strip(s: &str) -> &str {
    s.trim_matches(is_ws)
}

fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let b: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < b.len() {
        let (pos, c) = b[i];
        let brk = matches!(c, '\n' | '\r' | '\u{0b}' | '\u{0c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if brk {
            out.push(&s[start..pos]);
            let mut next = pos + c.len_utf8();
            if c == '\r' && i + 1 < b.len() && b[i + 1].1 == '\n' {
                next += 1;
                i += 1;
            }
            start = next;
        }
        i += 1;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn split_ws(s: &str) -> Vec<&str> {
    s.split(is_ws).filter(|x| !x.is_empty()).collect()
}

fn decode(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    if s.contains('\r') {
        s.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        s.into_owned()
    }
}

fn which(name: &str) -> Option<String> {
    if name.contains('/') {
        return if is_exec(Path::new(name)) { Some(name.to_string()) } else { None };
    }
    let path = std::env::var("PATH").unwrap_or_else(|_| "/bin:/usr/bin".into());
    for d in path.split(':') {
        let p = Path::new(if d.is_empty() { "." } else { d }).join(name);
        if is_exec(&p) {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::metadata(p) {
        Ok(m) => m.is_file() && m.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

fn run(args: &[String], timeout: f64) -> (i32, String, String) {
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..]).env("LC_ALL", "C").env("LANG", "C").stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (127, String::new(), format!("{} is not installed", args[0])),
        Err(e) => return (127, String::new(), e.to_string()),
    };
    let (tx, rx) = mpsc::channel::<(u8, Vec<u8>)>();
    if let Some(mut o) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = o.read_to_end(&mut b);
            let _ = tx.send((0, b));
        });
    }
    if let Some(mut e) = child.stderr.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = e.read_to_end(&mut b);
            let _ = tx.send((1, b));
        });
    }
    drop(tx);
    let deadline = Instant::now() + Duration::from_secs_f64(timeout);
    let mut out = Vec::new();
    let mut err = Vec::new();
    for _ in 0..2 {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok((0, b)) => out = b,
            Ok((_, b)) => err = b,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let _ = child.kill();
                let _ = child.wait();
                return (124, String::new(), "timed out".into());
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let code = match child.wait() {
        Ok(s) => s.code().unwrap_or_else(|| -s.signal().unwrap_or(1)),
        Err(_) => 1,
    };
    (code, decode(&out), decode(&err))
}

fn nm(args: &[&str]) -> (i32, String, String) {
    nm_t(args, 30.0)
}

fn nm_t(args: &[&str], timeout: f64) -> (i32, String, String) {
    let mut v = vec![nmcli()];
    v.extend(args.iter().map(|s| s.to_string()));
    run(&v, timeout)
}

fn nm_v(args: &[String], timeout: f64) -> (i32, String, String) {
    let mut v = vec![nmcli()];
    v.extend(args.iter().cloned());
    run(&v, timeout)
}

fn split_terse(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut esc = false;
    for ch in line.chars() {
        if esc {
            cur.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == ':' {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
    }
    out.push(cur);
    out
}

fn unescape(v: &str) -> String {
    if !v.contains("\\:") && !v.contains("\\\\") {
        return v.to_string();
    }
    let mut out = String::new();
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.peek() {
                Some(&n) if n != '\n' => {
                    out.push(n);
                    it.next();
                }
                _ => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

type Row = HashMap<&'static str, String>;

fn rows(text: &str, fields: &[&'static str]) -> Vec<Row> {
    let mut out = Vec::new();
    for line in splitlines(text) {
        if strip(line).is_empty() {
            continue;
        }
        let mut parts = split_terse(line);
        while parts.len() < fields.len() {
            parts.push(String::new());
        }
        let mut r = HashMap::new();
        for (f, p) in fields.iter().zip(parts) {
            r.insert(*f, p);
        }
        out.push(r);
    }
    out
}

fn rf<'a>(r: &'a Row, k: &str) -> &'a str {
    r.get(k).map(|s| s.as_str()).unwrap_or("")
}

type Rec = Map<String, Value>;

fn records(text: &str, first: &str) -> Vec<Rec> {
    let mut out: Vec<Rec> = Vec::new();
    for line in splitlines(text) {
        let Some((key, val)) = line.split_once(':') else { continue };
        let key = strip(key);
        let raw = matches!(
            key,
            "802-11-wireless.ssid" | "802-11-wireless-security.psk" | "802-11-wireless-security.wep-key0"
        );
        let mut val = if raw {
            unescape(val.trim_end_matches(|c| c == '\r' || c == '\n'))
        } else {
            unescape(strip(val))
        };
        if val == "--" && key != "802-11-wireless.ssid" {
            val = String::new();
        }
        if key == first || out.is_empty() {
            out.push(Map::new());
        }
        let cur = out.last_mut().unwrap();
        let idx = key.strip_suffix(']').and_then(|k| {
            let b = k.rfind('[')?;
            let d = &k[b + 1..];
            if !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()) {
                Some(k[..b].to_string())
            } else {
                None
            }
        });
        match idx {
            Some(base) => {
                let e = cur.entry(base).or_insert_with(|| Value::Array(vec![]));
                if let Value::Array(a) = e {
                    a.push(Value::String(val));
                }
            }
            None => {
                cur.insert(key.to_string(), Value::String(val));
            }
        }
    }
    out
}

fn rs(r: &Rec, k: &str, default: &str) -> String {
    match r.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(v) => pyjson::text(v),
        None => default.to_string(),
    }
}

fn rl(r: &Rec, k: &str) -> Vec<String> {
    match r.get(k) {
        Some(Value::Array(a)) => a.iter().map(pyjson::text).collect(),
        Some(Value::String(s)) => s.chars().map(|c| c.to_string()).collect(),
        _ => vec![],
    }
}

fn rraw(r: &Rec, k: &str) -> Value {
    r.get(k).cloned().unwrap_or_else(|| json!([]))
}

fn first_word(v: &str) -> String {
    let v = strip(v);
    v.split(' ').next().unwrap_or("").to_string()
}

fn num_opt(v: &str) -> Option<i64> {
    let t = v.trim_start_matches(is_ws);
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if d.is_empty() {
        return None;
    }
    let n: i64 = d.parse().unwrap_or(i64::MAX);
    Some(if neg { -n } else { n })
}

fn num(v: &str, default: i64) -> i64 {
    num_opt(v).unwrap_or(default)
}

fn yes(v: &str) -> bool {
    matches!(strip(v).to_lowercase().as_str(), "yes" | "true" | "on" | "1" | "enabled")
}

fn band_of(freq: &str) -> &'static str {
    let f = num(freq, 0);
    if f <= 0 {
        ""
    } else if f < 3000 {
        "2.4 GHz"
    } else if f < 5925 {
        "5 GHz"
    } else {
        "6 GHz"
    }
}

fn security_info(sec: &str) -> (String, String, bool, bool) {
    let r = sec.replace("--", "");
    let toks: Vec<&str> = split_ws(&r);
    let has = |t: &str| toks.contains(&t);
    let enterprise = has("802.1X");
    let (label, mgmt) = if has("WPA3") && (has("WPA2") || has("WPA1")) && !enterprise {
        ("WPA2/WPA3 Personal", "psk")
    } else if has("WPA3") {
        if enterprise { ("WPA3 Enterprise", "eap") } else { ("WPA3 Personal", "sae") }
    } else if has("WPA2") {
        if enterprise { ("WPA2 Enterprise", "eap") } else { ("WPA2 Personal", "psk") }
    } else if has("WPA1") {
        if enterprise { ("WPA Enterprise", "eap") } else { ("WPA Personal", "psk") }
    } else if has("WEP") {
        ("WEP", "wep")
    } else if has("OWE") || has("OWE-TM") {
        ("Enhanced Open", "owe")
    } else if enterprise {
        ("802.1X", "eap")
    } else {
        ("None", "open")
    };
    (label.into(), mgmt.into(), mgmt != "open" && mgmt != "owe", mgmt == "eap")
}

fn keymgmt_security(km: &str) -> (String, String) {
    let km = strip(km);
    match km {
        "" | "none" => ("None".into(), "open".into()),
        "owe" => ("Enhanced Open".into(), "owe".into()),
        "sae" => ("WPA3 Personal".into(), "sae".into()),
        "wpa-psk" => ("WPA2 Personal".into(), "psk".into()),
        "wpa-eap" => ("WPA2 Enterprise".into(), "eap".into()),
        "wpa-eap-suite-b-192" => ("WPA3 Enterprise".into(), "eap".into()),
        "ieee8021x" => ("Dynamic WEP".into(), "eap".into()),
        _ => (km.into(), km.into()),
    }
}

fn parse_general(text: &str) -> Value {
    let r = rows(text, &["running", "state", "connectivity", "networking", "wifi_hw", "wifi"]);
    let Some(g) = r.first() else { return json!({"running": false}) };
    json!({
        "running": rf(g, "running") == "running",
        "state": rf(g, "state"),
        "connectivity": rf(g, "connectivity"),
        "networking": yes(rf(g, "networking")),
        "wifi_hw": yes(rf(g, "wifi_hw")),
        "wifi": yes(rf(g, "wifi")),
    })
}

const DEV_FIELDS: [&str; 5] = ["device", "type", "state", "connection", "uuid"];
const SKIP_TYPES: [&str; 18] = [
    "loopback", "bridge", "tun", "wireguard", "veth", "dummy", "wifi-p2p", "macvlan", "vlan", "ip-tunnel", "vrf", "team", "bond",
    "ovs-interface", "ovs-bridge", "ovs-port", "vxlan", "ppp",
];
const USB_DRIVERS: [&str; 13] = [
    "rndis_host", "cdc_ether", "cdc_ncm", "ipheth", "cdc_eem", "cdc_mbim", "r8152", "ax88179_178a", "asix", "smsc95xx", "lan78xx",
    "cdc_subset", "aqc111",
];
const TETHER_DRIVERS: [&str; 4] = ["rndis_host", "ipheth", "cdc_ncm", "cdc_eem"];

fn kind_of(t: &str, drv: &str) -> String {
    match t {
        "wifi" => "wifi".into(),
        "bt" => "bluetooth".into(),
        "gsm" | "cdma" | "modem" | "wwan" => "mobile".into(),
        "ethernet" => {
            if drv == "thunderbolt-net" || drv == "thunderbolt_net" {
                "thunderbolt".into()
            } else if TETHER_DRIVERS.contains(&drv) {
                "tether".into()
            } else if USB_DRIVERS.contains(&drv) {
                "usb".into()
            } else {
                "ethernet".into()
            }
        }
        "" => "other".into(),
        _ => t.into(),
    }
}

fn label_of(kind: &str, driver: &str, device: &str) -> String {
    match kind {
        "wifi" => "Wi-Fi".into(),
        "ethernet" => "Ethernet".into(),
        "usb" => "USB Ethernet".into(),
        "tether" => if driver == "ipheth" { "iPhone USB".into() } else { "USB Tethering".into() },
        "thunderbolt" => "Thunderbolt Bridge".into(),
        "bluetooth" => "Bluetooth PAN".into(),
        "mobile" => "Mobile Broadband".into(),
        _ => device.into(),
    }
}

fn state_word(s: &str) -> &'static str {
    let s = strip(s);
    if s.starts_with("connected") {
        "connected"
    } else if s.starts_with("connecting") {
        "connecting"
    } else if s.starts_with("deactivating") {
        "disconnecting"
    } else if s == "unavailable" {
        "unavailable"
    } else if s.starts_with("unmanaged") {
        "unmanaged"
    } else {
        "disconnected"
    }
}

fn prefix_mask(p: &str) -> String {
    let t = strip(p);
    let Ok(p) = t.parse::<i64>() else { return String::new() };
    if !(0..=32).contains(&p) {
        return String::new();
    }
    let m: u64 = if p > 0 { (0xFFFF_FFFFu64 << (32 - p)) & 0xFFFF_FFFF } else { 0 };
    [24, 16, 8, 0].iter().map(|s| ((m >> s) & 255).to_string()).collect::<Vec<_>>().join(".")
}

fn read_int(path: &str) -> i64 {
    match std::fs::read_to_string(path) {
        Ok(s) => {
            let t = strip(&s);
            if t.is_empty() {
                0
            } else {
                t.parse::<i64>().unwrap_or(0)
            }
        }
        Err(_) => 0,
    }
}

fn parse_devices(status_text: &str, show_text: &str) -> Vec<Value> {
    let mut details: HashMap<String, Rec> = HashMap::new();
    for r in records(show_text, "GENERAL.DEVICE") {
        let name = rs(&r, "GENERAL.DEVICE", "");
        if !name.is_empty() {
            details.insert(name, r);
        }
    }
    let empty = Map::new();
    let mut out: Vec<Value> = Vec::new();
    for d in rows(status_text, &DEV_FIELDS) {
        let dtype = rf(&d, "type");
        let device = rf(&d, "device");
        if SKIP_TYPES.contains(&dtype) || device.is_empty() {
            continue;
        }
        let r = details.get(device).unwrap_or(&empty);
        let ip4 = rl(r, "IP4.ADDRESS");
        let ip6 = rl(r, "IP6.ADDRESS");
        let speed = rs(r, "CAPABILITIES.SPEED", "");
        let driver = rs(r, "GENERAL.DRIVER", "");
        let kind = kind_of(dtype, &driver);
        let label = label_of(&kind, &driver, device);
        let mask = match ip4.first() {
            Some(a) if a.contains('/') => prefix_mask(a.split_once('/').unwrap().1),
            _ => String::new(),
        };
        let dev = json!({
            "device": device,
            "type": dtype,
            "state": state_word(rf(&d, "state")),
            "raw_state": rf(&d, "state"),
            "connection": rf(&d, "connection"),
            "uuid": rf(&d, "uuid"),
            "driver": driver,
            "path": rs(r, "GENERAL.DBUS-PATH", ""),
            "reason": num(&first_word(&rs(r, "GENERAL.REASON", "")), 0),
            "vendor": rs(r, "GENERAL.VENDOR", ""),
            "product": rs(r, "GENERAL.PRODUCT", ""),
            "hwaddr": rs(r, "GENERAL.HWADDR", ""),
            "mtu": num(&rs(r, "GENERAL.MTU", ""), 0),
            "speed": if speed == "unknown" || speed.is_empty() { String::new() } else { speed },
            "metered": first_word(&rs(r, "GENERAL.METERED", "")),
            "ip4": ip4.clone(),
            "address": ip4.first().map(|a| a.split('/').next().unwrap_or("").to_string()).unwrap_or_default(),
            "mask": mask,
            "gateway": rs(r, "IP4.GATEWAY", ""),
            "dns": rraw(r, "IP4.DNS"),
            "domains": rraw(r, "IP4.DOMAIN"),
            "ip6": ip6,
            "gateway6": rs(r, "IP6.GATEWAY", ""),
            "dns6": rraw(r, "IP6.DNS"),
            "kind": kind,
            "label": label,
            "rx": read_int(&join(&sys(), &["class", "net", device, "statistics", "rx_bytes"])),
            "tx": read_int(&join(&sys(), &["class", "net", device, "statistics", "tx_bytes"])),
        });
        out.push(dev);
    }
    let order = |k: &str| match k {
        "ethernet" => 0,
        "wifi" => 1,
        "usb" => 2,
        "tether" => 3,
        "thunderbolt" => 4,
        "bluetooth" => 5,
        "mobile" => 6,
        _ => 9,
    };
    out.sort_by(|a, b| {
        let ka = (if gs(a, "state") == "connected" { 0 } else { 1 }, order(gs(a, "kind")), gs(a, "device").to_string());
        let kb = (if gs(b, "state") == "connected" { 0 } else { 1 }, order(gs(b, "kind")), gs(b, "device").to_string());
        ka.cmp(&kb)
    });
    out
}

fn gs<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn gb(v: &Value, k: &str) -> bool {
    v.get(k).map(pyjson::truthy).unwrap_or(false)
}

fn gi(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64()).unwrap_or(0)
}

const CON_FIELDS: [&str; 8] = ["name", "uuid", "type", "device", "active", "autoconnect", "priority", "timestamp"];
const CON_F: &str = "NAME,UUID,TYPE,DEVICE,ACTIVE,AUTOCONNECT,AUTOCONNECT-PRIORITY,TIMESTAMP";
const AP_F: &str = "IN-USE,SSID,BSSID,MODE,CHAN,FREQ,RATE,SIGNAL,SECURITY,DEVICE";

fn norm_type(t: &str) -> String {
    match t {
        "802-11-wireless" => "wifi".into(),
        "802-3-ethernet" => "ethernet".into(),
        _ => t.into(),
    }
}

fn parse_connections(text: &str) -> Vec<Value> {
    let mut out = Vec::new();
    for c in rows(text, &CON_FIELDS) {
        if rf(&c, "uuid").is_empty() {
            continue;
        }
        out.push(json!({
            "name": rf(&c, "name"),
            "uuid": rf(&c, "uuid"),
            "type": norm_type(rf(&c, "type")),
            "device": rf(&c, "device"),
            "active": yes(rf(&c, "active")),
            "autoconnect": yes(rf(&c, "autoconnect")),
            "priority": num(rf(&c, "priority"), 0),
            "timestamp": num(rf(&c, "timestamp"), 0),
        }));
    }
    out
}

fn split_list_str(v: &str) -> Vec<String> {
    v.split(|c: char| c == ',' || is_ws(c)).map(strip).filter(|x| !x.is_empty()).map(|x| x.to_string()).collect()
}

fn split_list_rec(r: &Rec, k: &str) -> Vec<String> {
    match r.get(k) {
        Some(Value::Array(a)) => a.iter().map(pyjson::text).filter(|x| !x.is_empty()).collect(),
        Some(Value::String(s)) => split_list_str(s),
        _ => vec![],
    }
}

fn mac_mode(v: &str) -> String {
    let v = strip(v);
    match v {
        "" | "default" | "preserve" => "default".into(),
        "permanent" | "stable" | "random" => v.into(),
        _ => "fixed".into(),
    }
}

fn parse_profiles(text: &str) -> Map<String, Value> {
    let mut out = Map::new();
    for r in records(text, "connection.id") {
        let u = rs(&r, "connection.uuid", "");
        if u.is_empty() {
            continue;
        }
        let (label, kind) = keymgmt_security(&rs(&r, "802-11-wireless-security.key-mgmt", ""));
        let mode = {
            let m = rs(&r, "802-11-wireless.mode", "");
            if !m.is_empty() {
                m
            } else if r.contains_key("802-11-wireless.ssid") {
                "infrastructure".into()
            } else {
                String::new()
            }
        };
        let mac_src = if r.contains_key("802-11-wireless.cloned-mac-address") {
            rs(&r, "802-11-wireless.cloned-mac-address", "")
        } else {
            rs(&r, "802-3-ethernet.cloned-mac-address", "")
        };
        let ip = |fam: &str| {
            let method = rs(&r, &format!("{}.method", fam), "auto");
            json!({
                "method": if method.is_empty() { "auto".to_string() } else { method },
                "addresses": split_list_rec(&r, &format!("{}.addresses", fam)),
                "gateway": rs(&r, &format!("{}.gateway", fam), ""),
                "dns": split_list_rec(&r, &format!("{}.dns", fam)),
                "ignore_auto_dns": yes(&rs(&r, &format!("{}.ignore-auto-dns", fam), "no")),
            })
        };
        let metered = first_word(&rs(&r, "connection.metered", ""));
        let dot = first_word(&rs(&r, "connection.dns-over-tls", ""));
        let p = json!({
            "uuid": u,
            "name": rs(&r, "connection.id", ""),
            "type": norm_type(&rs(&r, "connection.type", "")),
            "autoconnect": yes(&rs(&r, "connection.autoconnect", "yes")),
            "priority": num(&rs(&r, "connection.autoconnect-priority", "0"), 0),
            "metered": if metered.is_empty() { "unknown".to_string() } else { metered },
            "dot": if dot.is_empty() { "-1".to_string() } else { dot },
            "timestamp": num(&rs(&r, "connection.timestamp", "0"), 0),
            "ssid": rs(&r, "802-11-wireless.ssid", ""),
            "mode": mode,
            "hidden": yes(&rs(&r, "802-11-wireless.hidden", "no")),
            "band": rs(&r, "802-11-wireless.band", ""),
            "mac": mac_mode(&mac_src),
            "security": label,
            "security_kind": kind,
            "eap": split_list_rec(&r, "802-1x.eap"),
            "identity": rs(&r, "802-1x.identity", ""),
            "ipv4": ip("ipv4"),
            "ipv6": ip("ipv6"),
        });
        out.insert(u, p);
    }
    out
}

const AP_FIELDS: [&str; 10] = ["inuse", "ssid", "bssid", "mode", "chan", "freq", "rate", "signal", "security", "device"];

fn parse_aps(text: &str) -> Vec<Value> {
    rows(text, &AP_FIELDS)
        .iter()
        .map(|a| {
            json!({
                "inuse": strip(rf(a, "inuse")) == "*",
                "ssid": rf(a, "ssid"),
                "bssid": rf(a, "bssid"),
                "mode": rf(a, "mode"),
                "channel": num(rf(a, "chan"), 0),
                "freq": num(rf(a, "freq"), 0),
                "band": band_of(rf(a, "freq")),
                "rate": rf(a, "rate"),
                "signal": num(rf(a, "signal"), 0),
                "security": strip(&rf(a, "security").replace("--", "")),
                "device": rf(a, "device"),
            })
        })
        .collect()
}

fn bars(signal: i64) -> i64 {
    if signal >= 75 {
        3
    } else if signal >= 50 {
        2
    } else if signal >= 25 {
        1
    } else {
        0
    }
}

fn group_networks(aps: &[Value], known_by_ssid: &HashMap<String, String>) -> Vec<Value> {
    let mut by: Map<String, Value> = Map::new();
    for a in aps {
        let ssid = gs(a, "ssid");
        let mode = gs(a, "mode");
        if ssid.is_empty() || !(mode.is_empty() || mode == "Infra" || mode == "infrastructure") {
            continue;
        }
        if !by.contains_key(ssid) {
            let (label, kind, secure, ent) = security_info(gs(a, "security"));
            by.insert(
                ssid.to_string(),
                json!({"ssid": ssid, "signal": a["signal"], "security": label, "security_kind": kind, "secure": secure, "enterprise": ent,
                       "bands": [], "active": false, "bssid": a["bssid"], "channel": a["channel"], "band": a["band"], "rate": a["rate"], "device": a["device"]}),
            );
        }
        let g = by.get_mut(ssid).unwrap();
        let band = gs(a, "band").to_string();
        if !band.is_empty() {
            let bands = g["bands"].as_array_mut().unwrap();
            if !bands.iter().any(|b| b.as_str() == Some(&band)) {
                bands.push(json!(band));
            }
        }
        let inuse = gb(a, "inuse");
        if inuse || (gi(a, "signal") > gi(g, "signal") && !gb(g, "active")) {
            for k in ["signal", "bssid", "channel", "band", "rate", "device"] {
                g[k] = a[k].clone();
            }
        }
        if inuse {
            g["active"] = json!(true);
        }
    }
    let mut out: Vec<Value> = Vec::new();
    for (_, mut g) in by {
        let k = known_by_ssid.get(gs(&g, "ssid")).cloned();
        g["known"] = json!(k.is_some());
        g["uuid"] = json!(k.unwrap_or_default());
        let b = bars(gi(&g, "signal"));
        g["bars"] = json!(b);
        let mut bands: Vec<String> = g["bands"].as_array().unwrap().iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
        bands.sort();
        g["bands"] = json!(bands);
        out.push(g);
    }
    out.sort_by(|a, b| {
        let ka = (!gb(a, "active"), !gb(a, "known"), -gi(a, "signal"), gs(a, "ssid").to_lowercase());
        let kb = (!gb(b, "active"), !gb(b, "known"), -gi(b, "signal"), gs(b, "ssid").to_lowercase());
        ka.cmp(&kb)
    });
    out
}

fn resolved_active() -> bool {
    let r = run_dir();
    Path::new(&join(&r, &["systemd", "resolve", "io.systemd.Resolve"])).exists()
        || Path::new(&join(&r, &["systemd", "resolve", "stub-resolv.conf"])).exists()
}

fn resolv_servers() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(t) = std::fs::read_to_string(join(&etc(), &["resolv.conf"])) {
        for line in t.split_inclusive('\n') {
            let p = split_ws(line);
            if p.len() >= 2 && p[0] == "nameserver" {
                out.push(p[1].to_string());
            }
        }
    }
    out
}

fn ufw_enabled(line: &str) -> bool {
    let t = line.trim_start_matches(is_ws);
    if !t.get(..7).map(|x| x.eq_ignore_ascii_case("ENABLED")).unwrap_or(false) {
        return false;
    }
    let t = t[7..].trim_start_matches(is_ws);
    let Some(t) = t.strip_prefix('=') else { return false };
    let t = t.trim_start_matches(is_ws);
    t.get(..3).map(|x| x.eq_ignore_ascii_case("yes")).unwrap_or(false)
}

fn firewall() -> Value {
    let app = |n: &str| if which(n).is_some() { n.to_string() } else { String::new() };
    if which("firewall-cmd").is_some() {
        let (rc, out, _) = run(&["firewall-cmd".to_string(), "--state".to_string()], 5.0);
        return json!({"kind": "firewalld", "name": "firewalld", "active": rc == 0 && strip(&out) == "running", "app": app("firewall-config")});
    }
    let ufw = join(&etc(), &["ufw", "ufw.conf"]);
    if Path::new(&ufw).exists() {
        let on = std::fs::read_to_string(&ufw).map(|t| t.split_inclusive('\n').any(ufw_enabled)).unwrap_or(false);
        return json!({"kind": "ufw", "name": "UFW", "active": on, "app": app("gufw")});
    }
    if which("opensnitchd").is_some() {
        let (rc, _, _) = run(&["pgrep".to_string(), "-x".to_string(), "opensnitchd".to_string()], 5.0);
        return json!({"kind": "opensnitch", "name": "OpenSnitch", "active": rc == 0, "app": app("opensnitch-ui")});
    }
    json!({"kind": "none", "name": "", "active": false, "app": ""})
}

fn ini_group(line: &str) -> Option<&str> {
    let t = line.trim_end_matches(is_ws);
    if t.len() >= 2 && t.starts_with('[') && t.ends_with(']') && !t[1..t.len() - 1].contains('\n') {
        Some(&t[1..t.len() - 1])
    } else {
        None
    }
}

fn read_lines(path: &str) -> Option<Vec<String>> {
    let t = std::fs::read(path).ok()?;
    let t = decode(&t);
    Some(t.split_inclusive('\n').map(|l| l.strip_suffix('\n').unwrap_or(l).to_string()).collect())
}

fn ini_read(path: &str) -> HashMap<String, HashMap<String, String>> {
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut group = String::new();
    for line in read_lines(path).unwrap_or_default() {
        if let Some(g) = ini_group(&line) {
            group = g.to_string();
            continue;
        }
        if line.contains('=') && !line.trim_start_matches(is_ws).starts_with('#') {
            let (k, v) = line.split_once('=').unwrap();
            out.entry(group.clone()).or_default().insert(strip(k).to_string(), v.to_string());
        }
    }
    out
}

fn ini_write(path: &str, group: &str, values: &[(String, String)]) {
    let lines: Vec<String> = std::fs::read(path).map(|b| splitlines(&decode(&b)).iter().map(|s| s.to_string()).collect()).unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    let mut cur: Option<String> = None;
    let mut done: Vec<String> = Vec::new();
    let get = |k: &str| values.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
    for line in &lines {
        if let Some(g) = ini_group(line) {
            if cur.as_deref() == Some(group) {
                for (k, v) in values {
                    if !done.contains(k) {
                        out.push(format!("{}={}", k, v));
                        done.push(k.clone());
                    }
                }
            }
            cur = Some(g.to_string());
            out.push(line.clone());
            continue;
        }
        if cur.as_deref() == Some(group) && line.contains('=') {
            let k = strip(line.split_once('=').unwrap().0).to_string();
            if let Some(v) = get(&k) {
                if !done.contains(&k) {
                    out.push(format!("{}={}", k, v));
                    done.push(k);
                }
                continue;
            }
        }
        out.push(line.clone());
    }
    if cur.as_deref() == Some(group) {
        for (k, v) in values {
            if !done.contains(k) {
                out.push(format!("{}={}", k, v));
                done.push(k.clone());
            }
        }
    }
    if done.len() < values.len() {
        if out.last().map(|l| !l.is_empty()).unwrap_or(false) {
            out.push(String::new());
        }
        out.push(format!("[{}]", group));
        for (k, v) in values {
            if !done.contains(k) {
                out.push(format!("{}={}", k, v));
            }
        }
    }
    if let Some(d) = Path::new(path).parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = format!("{}.kwick-network", path);
    if let Err(e) = std::fs::write(&tmp, out.join("\n") + "\n").and_then(|_| std::fs::rename(&tmp, path)) {
        die(&e.to_string(), 1);
    }
}

fn kde_proxy_value(host: &str, port: &str) -> String {
    if host.is_empty() {
        return String::new();
    }
    let h = if host.contains("://") { host.to_string() } else { format!("http://{}", host) };
    if port.is_empty() {
        h
    } else {
        format!("{} {}", h, port)
    }
}

fn parse_kde_proxy(v: &str) -> (String, String) {
    let v = strip(v);
    if v.is_empty() {
        return (String::new(), String::new());
    }
    match kde_proxy_match(v) {
        Some((h, p2, p3)) => (h, if !p3.is_empty() { p3 } else { p2 }),
        None => (v.to_string(), String::new()),
    }
}

fn kde_proxy_match(v: &str) -> Option<(String, String, String)> {
    let mut s = v;
    if let Some(i) = s.find("://") {
        if i > 0 && s[..i].chars().all(|c| c.is_ascii_lowercase()) {
            s = &s[i + 3..];
        }
    }
    let host: String;
    if s.starts_with('[') {
        let e = s.find(']')?;
        if e < 2 {
            return None;
        }
        host = s[..=e].to_string();
        s = &s[e + 1..];
    } else {
        let n: usize = s.char_indices().find(|(_, c)| is_ws(*c) || *c == ':' || *c == '/').map(|(i, _)| i).unwrap_or(s.len());
        if n == 0 {
            return None;
        }
        host = s[..n].to_string();
        s = &s[n..];
    }
    let mut p2 = String::new();
    if let Some(r) = s.strip_prefix(':') {
        let d: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
        if d.is_empty() {
            return None;
        }
        s = &r[d.len()..];
        p2 = d;
    }
    if s.starts_with('/') {
        let n = s.char_indices().find(|(_, c)| is_ws(*c)).map(|(i, _)| i).unwrap_or(s.len());
        s = &s[n..];
    }
    let mut p3 = String::new();
    if !s.is_empty() {
        let t = s.trim_start_matches(is_ws);
        if t.len() == s.len() || t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        p3 = t.to_string();
    }
    Some((host, p2, p3))
}

fn proxy_get() -> Value {
    let all = ini_read(&join(&config(), &["kioslaverc"]));
    let empty = HashMap::new();
    let p = all.get("Proxy Settings").unwrap_or(&empty);
    let g = |k: &str, d: &str| p.get(k).cloned().unwrap_or_else(|| d.to_string());
    let mode = match num(&g("ProxyType", "0"), 0) {
        1 => "manual",
        2 => "pac",
        3 => "auto",
        4 => "env",
        _ => "none",
    };
    let (host, port) = parse_kde_proxy(&g("httpProxy", ""));
    json!({"mode": mode, "pac": g("Proxy Config Script", ""), "host": host, "port": port, "bypass": g("NoProxyFor", "")})
}

fn pac_ok(arg: &str) -> bool {
    let rest = arg.strip_prefix("https://").or_else(|| arg.strip_prefix("http://")).or_else(|| arg.strip_prefix("file://"));
    match rest {
        Some(r) => !r.is_empty() && !r.chars().any(is_ws),
        None => false,
    }
}

fn manual_match(arg: &str) -> Option<(String, String)> {
    let (host, port) = if arg.starts_with('[') {
        let e = arg.find(']')?;
        let inner = &arg[1..e];
        if inner.is_empty() || !inner.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
            return None;
        }
        let rest = arg[e + 1..].strip_prefix(':')?;
        (&arg[..=e], rest)
    } else {
        let (h, p) = arg.split_once(':')?;
        if h.is_empty() || !h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
            return None;
        }
        (h, p)
    };
    if port.is_empty() || port.len() > 5 || !port.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((host.to_string(), port.to_string()))
}

fn gsettings_ignore_hosts(bypass: &str) -> String {
    let hosts: Vec<String> = bypass.split(',').map(strip).filter(|x| !x.is_empty()).map(|h| format!("'{}'", h)).collect();
    if hosts.is_empty() {
        "@as []".to_string()
    } else {
        format!("[{}]", hosts.join(", "))
    }
}

fn proxy_set(mode: &str, arg: &str, bypass: &str) {
    let path = join(&config(), &["kioslaverc"]);
    let mut vals: Vec<(String, String)> = Vec::new();
    let mut set = |k: &str, v: &str| {
        if let Some(e) = vals.iter_mut().find(|(a, _)| a == k) {
            e.1 = v.to_string();
        } else {
            vals.push((k.to_string(), v.to_string()));
        }
    };
    match mode {
        "none" => set("ProxyType", "0"),
        "auto" => set("ProxyType", "3"),
        "pac" => {
            if !pac_ok(arg) {
                die("pac needs an http://, https:// or file:// URL", 1);
            }
            set("ProxyType", "2");
            set("Proxy Config Script", arg);
        }
        "manual" => {
            let m = manual_match(arg);
            let Some((h, p)) = m.filter(|(_, p)| {
                let n: u32 = p.parse().unwrap_or(0);
                n > 0 && n < 65536
            }) else {
                die("manual needs HOST:PORT", 1)
            };
            let v = kde_proxy_value(&h, &p);
            set("ProxyType", "1");
            set("httpProxy", &v);
            set("httpsProxy", &v);
            set("ftpProxy", &v);
            if !bypass.is_empty() && !bypass.chars().all(|c| c.is_ascii_alphanumeric() || ".,*:/-[]".contains(c) || is_ws(c)) {
                die("bypass list may only hold host names, addresses and *", 1);
            }
            let b: Vec<&str> = bypass.split(',').map(strip).filter(|x| !x.is_empty()).collect();
            set("NoProxyFor", &b.join(","));
        }
        _ => die(&format!("unknown proxy mode {}", mode), 2),
    }
    ini_write(&path, "Proxy Settings", &vals);
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    if which("dbus-send").is_some() {
        run(&s(&["dbus-send", "--type=signal", "/KIO/Scheduler", "org.kde.KIO.Scheduler.reparseSlaveConfiguration", "string:"]), 5.0);
    }
    if which("gsettings").is_some() {
        let (rc, out, _) = run(&s(&["gsettings", "list-schemas"]), 5.0);
        if rc == 0 && split_ws(&out).contains(&"org.gnome.system.proxy") {
            let gmode = match mode {
                "pac" => "auto",
                m => m,
            };
            run(&s(&["gsettings", "set", "org.gnome.system.proxy", "mode", gmode]), 5.0);
            if mode == "pac" {
                run(&s(&["gsettings", "set", "org.gnome.system.proxy", "autoconfig-url", arg]), 5.0);
            }
            if mode == "auto" {
                run(&s(&["gsettings", "set", "org.gnome.system.proxy", "autoconfig-url", ""]), 5.0);
            }
            if mode == "manual" {
                let (host, port) = arg.rsplit_once(':').unwrap();
                let host = host.trim_matches(|c| c == '[' || c == ']');
                for sch in ["http", "https", "ftp"] {
                    let schema = format!("org.gnome.system.proxy.{}", sch);
                    run(&s(&["gsettings", "set", &schema, "host", host]), 5.0);
                    run(&s(&["gsettings", "set", &schema, "port", port]), 5.0);
                }
                let ignore_val = gsettings_ignore_hosts(bypass);
                run(&s(&["gsettings", "set", "org.gnome.system.proxy", "ignore-hosts", &ignore_val]), 5.0);
            }
        }
    }
}

fn hostname() -> String {
    let mut buf = [0u8; 256];
    let r = unsafe { libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) };
    if r != 0 {
        return String::new();
    }
    let n = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

fn gather() -> Value {
    let fw = std::thread::spawn(firewall);
    let (rc, out, _) = nm(&["-t", "-f", "RUNNING,STATE,CONNECTIVITY,NETWORKING,WIFI-HW,WIFI", "general", "status"]);
    let gen = if rc == 0 { parse_general(&out) } else { json!({"running": false}) };
    let running = gb(&gen, "running");
    let mut st = json!({"nm": running, "installed": rc != 127, "general": gen.clone()});
    let m = st.as_object_mut().unwrap();
    if !running {
        m.insert("devices".into(), json!([]));
        m.insert("wifi".into(), json!({"available": false, "enabled": false, "hw": false, "devices": [], "current": null, "networks": [], "known": []}));
        m.insert("hotspot".into(), json!({"supported": false, "active": false}));
        m.insert("vpn".into(), json!([]));
        m.insert("other".into(), json!([]));
    } else {
        let (sout, dout, cout) = std::thread::scope(|s| {
            let a = s.spawn(|| nm(&["-t", "-f", "DEVICE,TYPE,STATE,CONNECTION,CON-UUID", "device", "status"]).1);
            let b = s.spawn(|| nm(&["-t", "-f", "GENERAL,CAPABILITIES,IP4,IP6", "device", "show"]).1);
            let c = s.spawn(|| nm(&["-t", "-f", CON_F, "connection", "show"]).1);
            (a.join().unwrap(), b.join().unwrap(), c.join().unwrap())
        });
        let cons = parse_connections(&cout);
        let want: Vec<String> = cons
            .iter()
            .filter(|c| matches!(gs(c, "type"), "wifi" | "ethernet") || gb(c, "active"))
            .map(|c| gs(c, "uuid").to_string())
            .collect();
        let has_wifi = rows(&sout, &DEV_FIELDS).iter().any(|d| {
            let t = rf(d, "type");
            t == "wifi" && !rf(d, "device").is_empty()
        });
        let (devices, pout, aout) = std::thread::scope(|s| {
            let p = s.spawn(|| {
                if want.is_empty() {
                    return None;
                }
                let mut args: Vec<String> = ["-t", "-f", "connection,802-11-wireless,802-11-wireless-security,802-1x,802-3-ethernet,ipv4,ipv6", "connection", "show"]
                    .iter()
                    .map(|x| x.to_string())
                    .collect();
                for u in &want {
                    args.push("uuid".into());
                    args.push(u.clone());
                }
                Some(nm_v(&args, 30.0).1)
            });
            let a = s.spawn(|| if has_wifi { Some(nm(&["-t", "-f", AP_F, "device", "wifi", "list", "--rescan", "no"]).1) } else { None });
            let devices = parse_devices(&sout, &dout);
            (devices, p.join().unwrap(), a.join().unwrap())
        });
        let profiles = pout.map(|p| parse_profiles(&p)).unwrap_or_default();
        let aps = aout.map(|a| parse_aps(&a)).unwrap_or_default();
        let wifi_paths: Vec<String> = devices.iter().filter(|d| gs(d, "type") == "wifi").map(|d| gs(d, "path").to_string()).filter(|p| !p.is_empty()).collect();
        for (k, v) in assemble(&gen, devices, &cons, &profiles, &aps) {
            m.insert(k, v);
        }
        let text = failures_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        if let Some(w) = m.get_mut("wifi").and_then(|w| w.as_object_mut()) {
            w.insert("failures".into(), Value::Array(recent_failures(&text, now_secs(), &wifi_paths)));
        }
    }
    m.insert("dns".into(), json!({"resolved": resolved_active(), "servers": resolv_servers()}));
    m.insert("firewall".into(), fw.join().unwrap_or_else(|_| json!({})));
    m.insert("proxy".into(), proxy_get());
    m.insert("hostname".into(), json!(hostname()));
    st
}

fn assemble(gen: &Value, mut devices: Vec<Value>, cons: &[Value], profiles: &Map<String, Value>, aps: &[Value]) -> Map<String, Value> {
    let active: Vec<&str> = cons.iter().filter(|c| gb(c, "active")).map(|c| gs(c, "uuid")).collect();
    let mut known: Vec<Value> = Vec::new();
    let mut hotspot = json!({"supported": devices.iter().any(|d| gs(d, "kind") == "wifi"), "active": false, "uuid": "", "ssid": "", "band": "", "device": "", "security": ""});
    for c in cons {
        let Some(p) = profiles.get(gs(c, "uuid")) else { continue };
        if gs(c, "type") != "wifi" || !pyjson::truthy(p) {
            continue;
        }
        if gs(p, "mode") == "ap" {
            if gs(&hotspot, "uuid").is_empty() || gb(c, "active") {
                hotspot["uuid"] = c["uuid"].clone();
                hotspot["ssid"] = p["ssid"].clone();
                hotspot["band"] = json!(match gs(p, "band") {
                    "a" => "5",
                    "bg" => "2.4",
                    _ => "auto",
                });
                hotspot["active"] = c["active"].clone();
                hotspot["device"] = c["device"].clone();
                hotspot["security"] = p["security"].clone();
            }
            continue;
        }
        if !matches!(gs(p, "mode"), "" | "infrastructure") {
            continue;
        }
        let mut k = p.clone();
        k["active"] = json!(active.contains(&gs(c, "uuid")));
        k["device"] = c["device"].clone();
        known.push(k);
    }
    known.sort_by(|a, b| {
        let ka = (-gi(a, "priority"), -gi(a, "timestamp"), gs(a, "ssid").to_lowercase());
        let kb = (-gi(b, "priority"), -gi(b, "timestamp"), gs(b, "ssid").to_lowercase());
        ka.cmp(&kb)
    });
    let mut known_by_ssid: HashMap<String, String> = HashMap::new();
    for k in &known {
        known_by_ssid.entry(gs(k, "ssid").to_string()).or_insert_with(|| gs(k, "uuid").to_string());
    }
    let networks = group_networks(aps, &known_by_ssid);
    for k in known.iter_mut() {
        let ir = networks.iter().any(|n| gs(n, "ssid") == gs(k, "ssid"));
        k["in_range"] = json!(ir);
    }
    let wdevs: Vec<&Value> = devices.iter().filter(|d| gs(d, "kind") == "wifi").collect();
    let mut current = Value::Null;
    let empty = json!({});
    for d in &wdevs {
        let state = gs(d, "state");
        let uuid = gs(d, "uuid");
        if matches!(state, "connected" | "connecting") && !uuid.is_empty() && uuid != gs(&hotspot, "uuid") {
            let p = profiles.get(uuid).unwrap_or(&empty);
            let pssid = p.get("ssid");
            let ap = networks
                .iter()
                .find(|n| gb(n, "active") && gs(n, "device") == gs(d, "device"))
                .or_else(|| networks.iter().find(|n| Some(&n["ssid"]) == pssid));
            let ssid = match pssid {
                Some(v) if pyjson::truthy(v) => v.clone(),
                _ => d["connection"].clone(),
            };
            current = json!({
                "device": d["device"],
                "uuid": d["uuid"],
                "ssid": ssid,
                "state": d["state"],
                "signal": ap.map(|a| a["signal"].clone()).unwrap_or(json!(0)),
                "bars": ap.map(|a| a["bars"].clone()).unwrap_or(json!(0)),
                "security": ap.map(|a| a["security"].clone()).unwrap_or_else(|| p.get("security").cloned().unwrap_or(json!(""))),
                "band": ap.map(|a| a["band"].clone()).unwrap_or(json!("")),
                "channel": ap.map(|a| a["channel"].clone()).unwrap_or(json!(0)),
                "bssid": ap.map(|a| a["bssid"].clone()).unwrap_or(json!("")),
                "rate": ap.map(|a| a["rate"].clone()).unwrap_or(json!("")),
            });
            break;
        }
    }
    let wifi_hw = gb(gen, "wifi_hw");
    let nets: Vec<Value> = if current.is_null() {
        networks.clone()
    } else {
        networks.iter().filter(|n| n["ssid"] != current["ssid"]).cloned().collect()
    };
    let wifi = json!({
        "available": !wdevs.is_empty(),
        "hw": wifi_hw,
        "enabled": gb(gen, "wifi") && wifi_hw,
        "devices": wdevs.iter().map(|d| d["device"].clone()).collect::<Vec<_>>(),
        "current": current,
        "networks": nets,
        "known": known,
    });
    let vpn: Vec<Value> = cons
        .iter()
        .filter(|c| matches!(gs(c, "type"), "vpn" | "wireguard"))
        .map(|c| json!({"name": c["name"], "uuid": c["uuid"], "type": c["type"], "active": c["active"]}))
        .collect();
    for d in devices.iter_mut() {
        let p = profiles.get(gs(d, "uuid")).filter(|p| pyjson::truthy(p)).cloned().unwrap_or(Value::Null);
        d["profile"] = p;
    }
    let mut out = Map::new();
    out.insert("devices".into(), Value::Array(devices));
    out.insert("wifi".into(), wifi);
    out.insert("hotspot".into(), hotspot);
    out.insert("vpn".into(), Value::Array(vpn));
    out.insert("connectivity".into(), gen.get("connectivity").cloned().unwrap_or(json!("")));
    out
}

fn status_of(st: &Value) -> Value {
    let empty = json!({});
    let w = st.get("wifi").unwrap_or(&empty);
    let cur = w.get("current").filter(|c| pyjson::truthy(c)).unwrap_or(&empty);
    let known: Vec<Value> = w.get("known").and_then(|k| k.as_array()).map(|a| a.iter().map(|k| k["ssid"].clone()).collect()).unwrap_or_default();
    json!({
        "running": st.get("nm").cloned().unwrap_or(json!(false)),
        "connectivity": st.get("connectivity").cloned().unwrap_or(json!("")),
        "wifi": {
            "available": w.get("available").cloned().unwrap_or(json!(false)),
            "enabled": w.get("enabled").cloned().unwrap_or(json!(false)),
            "ssid": cur.get("ssid").cloned().unwrap_or(json!("")),
            "signal": cur.get("signal").cloned().unwrap_or(json!(0)),
            "known": known,
        },
        "hotspot": st.get("hotspot").and_then(|h| h.get("active")).cloned().unwrap_or(json!(false)),
        "wired": st.get("devices").and_then(|d| d.as_array()).map(|a| a.iter().any(|d| d.get("kind") == Some(&json!("ethernet")) && d.get("state") == Some(&json!("connected")))).unwrap_or(false),
    })
}

fn wifi_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if matches!(c, '\\' | ';' | ',' | ':' | '"') {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

fn wifi_payload(ssid: &str, password: &str, kind: &str, hidden: bool) -> String {
    let t = match kind {
        "open" | "owe" => "nopass",
        "wep" => "WEP",
        "sae" => "SAE",
        _ => "WPA",
    };
    let mut p = format!("WIFI:T:{};S:{};", t, wifi_escape(ssid));
    if t != "nopass" {
        p += &format!("P:{};", wifi_escape(password));
    }
    if hidden {
        p += "H:true;";
    }
    p + ";"
}

fn qr_json(text: &str) -> Map<String, Value> {
    let q = match qr::Qr::new(text.as_bytes(), -1) {
        Ok(q) => q,
        Err(e) => die(&e, 1),
    };
    let mut m = Map::new();
    m.insert("size".into(), json!(q.size));
    m.insert("version".into(), json!(q.version));
    m.insert("rows".into(), json!(q.rows()));
    m
}

fn from_hex(v: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let b: Vec<char> = v.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if i + 1 >= b.len() {
            return None;
        }
        let h = b[i].to_digit(16)?;
        let l = b[i + 1].to_digit(16)?;
        out.push((h * 16 + l) as u8);
        i += 2;
    }
    Some(out)
}

fn read_secret(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let r = std::fs::read(path);
    let _ = std::fs::remove_file(path);
    let text = match r {
        Ok(b) => decode(&b),
        Err(_) => die("cannot read the secret file", 1),
    };
    for line in splitlines(&text) {
        let (k, v) = line.split_once('=').unwrap_or((line, ""));
        if strip(k) == "secret" {
            let v = strip(v).trim_matches('"');
            return match from_hex(v).and_then(|b| String::from_utf8(b).ok()) {
                Some(s) => s,
                None => die("the secret file is not valid", 1),
            };
        }
    }
    text.trim_end_matches('\n').to_string()
}

fn urandom(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let _ = f.read_exact(&mut b);
    }
    b
}

fn uuid4() -> String {
    let mut b = urandom(16);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

struct JoinOpts {
    hidden: bool,
    eap: String,
    phase2: String,
    identity: String,
    anonymous: String,
    ca_cert: String,
    mode: String,
    band: String,
    con_name: Option<String>,
}

impl Default for JoinOpts {
    fn default() -> Self {
        JoinOpts {
            hidden: false,
            eap: "peap".into(),
            phase2: "mschapv2".into(),
            identity: String::new(),
            anonymous: String::new(),
            ca_cert: String::new(),
            mode: "infrastructure".into(),
            band: String::new(),
            con_name: None,
        }
    }
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn wifi_settings(ssid: &str, kind: &str, secret: &str, o: &JoinOpts) -> dbus::Settings {
    let cid = uuid4();
    let ap = o.mode == "ap";
    let connection = vec![
        ("id".to_string(), Var::S(o.con_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| ssid.to_string()))),
        ("uuid".to_string(), Var::S(cid)),
        ("type".to_string(), Var::S("802-11-wireless".into())),
        ("autoconnect".to_string(), Var::B(!ap)),
    ];
    let mut wireless = vec![("ssid".to_string(), Var::Ay(ssid.as_bytes().to_vec())), ("mode".to_string(), Var::S(o.mode.clone()))];
    if o.hidden {
        wireless.push(("hidden".into(), Var::B(true)));
    }
    if o.band == "a" || o.band == "bg" {
        wireless.push(("band".into(), Var::S(o.band.clone())));
    }
    let ipv4 = vec![("method".to_string(), Var::S(if ap { "shared" } else { "auto" }.into()))];
    let ipv6 = vec![("method".to_string(), Var::S(if ap { "ignore" } else { "auto" }.into()))];
    let mut s: dbus::Settings = vec![("connection".into(), connection), ("802-11-wireless".into(), wireless), ("ipv4".into(), ipv4), ("ipv6".into(), ipv6)];
    if kind == "open" {
        return s;
    }
    let mut sec: Vec<(String, Var)> = Vec::new();
    match kind {
        "owe" => sec.push(("key-mgmt".into(), Var::S("owe".into()))),
        "wep" => {
            sec.push(("key-mgmt".into(), Var::S("none".into())));
            sec.push(("wep-key0".into(), Var::S(secret.into())));
            sec.push(("wep-key-flags".into(), Var::U(0)));
            let n = secret.chars().count();
            sec.push(("wep-key-type".into(), Var::U(if (n == 10 || n == 26) && is_hex(secret) { 1 } else { 2 })));
        }
        "psk" | "sae" => {
            sec.push(("key-mgmt".into(), Var::S(if kind == "sae" { "sae" } else { "wpa-psk" }.into())));
            sec.push(("psk".into(), Var::S(secret.into())));
            sec.push(("psk-flags".into(), Var::U(0)));
            if ap {
                sec.push(("proto".into(), Var::As(vec!["rsn".into()])));
                sec.push(("pairwise".into(), Var::As(vec!["ccmp".into()])));
                sec.push(("group".into(), Var::As(vec!["ccmp".into()])));
            }
        }
        "eap" => {
            sec.push(("key-mgmt".into(), Var::S("wpa-eap".into())));
            let mut x = vec![("eap".to_string(), Var::As(vec![o.eap.clone()])), ("identity".to_string(), Var::S(o.identity.clone()))];
            if !o.anonymous.is_empty() {
                x.push(("anonymous-identity".into(), Var::S(o.anonymous.clone())));
            }
            if !o.ca_cert.is_empty() {
                let mut b = b"file://".to_vec();
                b.extend_from_slice(o.ca_cert.as_bytes());
                b.push(0);
                x.push(("ca-cert".into(), Var::Ay(b)));
            }
            if o.eap == "peap" || o.eap == "ttls" {
                x.push(("phase2-auth".into(), Var::S(o.phase2.clone())));
            }
            if o.eap != "tls" {
                x.push(("password".into(), Var::S(secret.into())));
                x.push(("password-flags".into(), Var::U(0)));
            }
            s.push(("802-1x".into(), x));
        }
        _ => die(&format!("unknown security {}", kind), 2),
    }
    s.push(("802-11-wireless-security".into(), sec));
    if let Some((_, w)) = s.iter_mut().find(|(k, _)| k == "802-11-wireless") {
        w.push(("security".into(), Var::S("802-11-wireless-security".into())));
    }
    s
}

fn setting<'a>(s: &'a dbus::Settings, name: &str, key: &str) -> Option<&'a Var> {
    s.iter().find(|(k, _)| k == name).and_then(|(_, p)| p.iter().find(|(k, _)| k == key).map(|(_, v)| v))
}

fn var_str(v: Option<&Var>) -> String {
    match v {
        Some(Var::S(s)) => s.clone(),
        Some(Var::Ay(b)) => String::from_utf8_lossy(b).into_owned(),
        _ => String::new(),
    }
}

fn nmcli_add_args(s: &dbus::Settings) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "connection".into(),
        "add".into(),
        "type".into(),
        "wifi".into(),
        "con-name".into(),
        var_str(setting(s, "connection", "id")),
        "ssid".into(),
        var_str(setting(s, "802-11-wireless", "ssid")),
    ];
    for (name, props) in s {
        for (k, v) in props {
            let key = match (name.as_str(), k.as_str()) {
                ("connection", "id") => Some("connection.id".to_string()),
                ("connection", "uuid") | ("connection", "type") => None,
                ("connection", "autoconnect") => Some("connection.autoconnect".into()),
                ("802-11-wireless", "ssid") => None,
                ("802-11-wireless", "security") => None,
                _ => Some(format!("{}.{}", name, k)),
            };
            let Some(key) = key else { continue };
            let val = match v {
                Var::B(b) => if *b { "yes".into() } else { "no".into() },
                Var::As(a) => a.join(","),
                Var::Ay(b) => {
                    let mut e = b.len();
                    while e > 0 && b[e - 1] == 0 {
                        e -= 1;
                    }
                    let s = String::from_utf8_lossy(&b[..e]).into_owned();
                    s.strip_prefix("file://").map(|x| x.to_string()).unwrap_or(s)
                }
                Var::U(u) => u.to_string(),
                Var::S(x) => x.clone(),
            };
            args.push(key);
            args.push(val);
        }
    }
    args
}

fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn parse_added_uuid(out: &str) -> Option<String> {
    for line in splitlines(out) {
        if !line.contains("successfully added") {
            continue;
        }
        let prefix = line.split("successfully added").next().unwrap_or("");
        if let (Some(l), Some(r)) = (prefix.rfind('('), prefix.rfind(')')) {
            if l < r {
                let cand = strip(&prefix[l + 1..r]);
                if is_uuid(cand) {
                    return Some(cand.to_string());
                }
            }
        }
    }
    None
}

fn add_connection(s: &dbus::Settings) -> String {
    match dbus::add(s) {
        Some(Ok(())) => {}
        Some(Err(msg)) => {
            if msg.contains("NotAuthorized") || msg.to_lowercase().contains("not authorized") || msg.contains("Insufficient privileges") {
                die("not allowed to add networks", 1);
            }
            let m = match msg.strip_prefix("GDBus.Error:") {
                Some(rest) => match rest.find(' ') {
                    Some(i) if i > 0 => rest[i + 1..].to_string(),
                    _ => msg.clone(),
                },
                None => msg.clone(),
            };
            die(&m, 1);
        }
        None => {
            let (rc, out, err) = nm_v(&nmcli_add_args(s), 60.0);
            if rc != 0 {
                die(&nm_error(if err.is_empty() { &out } else { &err }), 1);
            }
            if let Some(u) = parse_added_uuid(&out) {
                return u;
            }
        }
    }
    var_str(setting(s, "connection", "uuid"))
}

fn nm_error(text: &str) -> String {
    let lines: Vec<&str> = splitlines(strip(text)).into_iter().filter(|l| !strip(l).is_empty() && !strip(l).starts_with("Hint:")).collect();
    let msg = lines.last().map(|s| s.to_string()).unwrap_or_else(|| "NetworkManager reported an error".into());
    let msg = match msg.strip_prefix("Error:") {
        Some(r) => r.trim_start_matches(is_ws).to_string(),
        None => msg,
    };
    let low = lines.join("\n").to_lowercase();
    if let Some(m) = failure_message(&low) {
        return m.into();
    }
    if low.contains("no suitable device") {
        return "No Wi-Fi device is free to join this network.".into();
    }
    if low.contains("not authorized") || low.contains("insufficient privileges") {
        return "Not allowed to change this network.".into();
    }
    msg
}

const WRONG_PASSWORD: &str = "The password is incorrect or the network refused the login.";

fn failure_message(low: &str) -> Option<&'static str> {
    let has = |s: &str| low.contains(s);
    if has("took too long to authenticate") || has("supplicant-timeout") {
        return Some("The Wi-Fi login timed out: check the password and move closer to the router.");
    }
    if has("supplicant configuration failed") {
        return Some("The Wi-Fi security settings were rejected: forget the network and join it again.");
    }
    if has("secrets were required") || has("no valid secrets") || has("invalid secrets") || has("no secrets") || has("802.1x supplicant") || has("(7)") {
        return Some(WRONG_PASSWORD);
    }
    if has("ip configuration could not be reserved") || has("dhcp client") || has("ip config") {
        return Some("Joined the network, but it gave no IP address (DHCP did not answer).");
    }
    if has("no network with ssid") || has("wi-fi network could not be found") {
        return Some("The network is out of range.");
    }
    if has("firmware for the device may be missing") || has("firmware missing") {
        return Some("The Wi-Fi firmware is missing: open the Wi-Fi check in Settings > Network.");
    }
    if has("timeout") || has("timed out") {
        return Some("The network did not answer in time.");
    }
    None
}

pub fn reason_message(code: u32) -> Option<(&'static str, &'static str)> {
    Some(match code {
        7 | 8 | 10 => ("wrong-password", WRONG_PASSWORD),
        9 => ("bad-settings", "The Wi-Fi security settings were rejected: forget the network and join it again."),
        11 => ("auth-timeout", "The Wi-Fi login timed out: check the password and move closer to the router."),
        5 | 15 | 16 | 17 => ("no-dhcp", "Joined the network, but it gave no IP address (DHCP did not answer)."),
        53 => ("out-of-range", "The network is out of range."),
        35 => ("firmware", "The Wi-Fi firmware is missing: open the Wi-Fi check in Settings > Network."),
        36 => ("removed", "The Wi-Fi device disappeared: its driver stopped."),
        _ => return None,
    })
}

const FAILURE_WINDOW: u64 = 900;

fn failures_path() -> Option<String> {
    env_nonempty("KWICK_NETWORK_FAILURES").or_else(|| env_nonempty("XDG_RUNTIME_DIR").map(|d| format!("{}/kwick-network-failures", d)))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn record_failure(path: &str, reason: u32) {
    let Some(f) = failures_path() else { return };
    if path.is_empty() || path.contains(char::is_whitespace) {
        return;
    }
    let old = std::fs::read_to_string(&f).unwrap_or_default();
    let mut lines: Vec<String> = old.lines().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect();
    lines.push(format!("{} {} {}", now_secs(), path, reason));
    let keep = lines.len().saturating_sub(20);
    let body: String = lines[keep..].iter().map(|l| format!("{}\n", l)).collect();
    let tmp = format!("{}.new", f);
    if std::fs::write(&tmp, body).is_ok() {
        let _ = std::fs::rename(&tmp, &f);
    }
}

fn recent_failures(text: &str, now: u64, paths: &[String]) -> Vec<Value> {
    let mut out = Vec::new();
    for l in text.lines() {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() != 3 || !paths.iter().any(|x| x == p[1]) {
            continue;
        }
        let (Ok(t), Ok(code)) = (p[0].parse::<u64>(), p[2].parse::<u32>()) else { continue };
        if t > now || now - t > FAILURE_WINDOW {
            continue;
        }
        let (id, text) = reason_message(code).unwrap_or(("other", "The connection failed."));
        out.push(json!({"time": t, "reason": code, "id": id, "text": text}));
    }
    out
}

fn die_nm(out: &str, err: &str) -> ! {
    die(&nm_error(if err.is_empty() { out } else { err }), 1)
}

fn wifi_device(prefer: &str) -> String {
    if !prefer.is_empty() {
        return prefer.into();
    }
    let (_, out, _) = nm(&["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"]);
    let r = rows(&out, &["device", "type", "state"]);
    for d in &r {
        if rf(d, "type") == "wifi" && !rf(d, "state").starts_with("unavailable") {
            return rf(d, "device").into();
        }
    }
    for d in &r {
        if rf(d, "type") == "wifi" {
            return rf(d, "device").into();
        }
    }
    String::new()
}

fn activate(cid: &str, device: &str, fresh: bool) {
    let mut args: Vec<String> = ["-w", "45", "connection", "up", "uuid", cid].iter().map(|s| s.to_string()).collect();
    if !device.is_empty() {
        args.push("ifname".into());
        args.push(device.into());
    }
    let (rc, out, err) = nm_v(&args, 60.0);
    if rc != 0 {
        if fresh {
            nm_t(&["connection", "delete", "uuid", cid], 20.0);
        }
        die_nm(&out, &err);
    }
    println!("connected");
}

fn wifi_cons() -> Vec<Value> {
    let (_, cout, _) = nm(&["-t", "-f", CON_F, "connection", "show"]);
    parse_connections(&cout).into_iter().filter(|c| gs(c, "type") == "wifi").collect()
}

fn profiles_of(cons: &[Value], fields: &str) -> Map<String, Value> {
    let mut args: Vec<String> = ["-t", "-f", fields, "connection", "show"].iter().map(|s| s.to_string()).collect();
    for c in cons {
        args.push("uuid".into());
        args.push(gs(c, "uuid").into());
    }
    parse_profiles(&nm_v(&args, 30.0).1)
}

fn find_known(r: &str) -> String {
    let cons = wifi_cons();
    if let Some(c) = cons.iter().find(|c| gs(c, "uuid") == r) {
        return gs(c, "uuid").into();
    }
    if cons.is_empty() {
        return String::new();
    }
    let mut best: Option<&Value> = None;
    let profs = profiles_of(&cons, "connection,802-11-wireless");
    for p in profs.values() {
        if gs(p, "ssid") == r && matches!(gs(p, "mode"), "" | "infrastructure") {
            if best.map(|b| (gi(p, "priority"), gi(p, "timestamp")) > (gi(b, "priority"), gi(b, "timestamp"))).unwrap_or(true) {
                best = Some(p);
            }
        }
    }
    best.map(|b| gs(b, "uuid").to_string()).unwrap_or_default()
}

fn cmd_connect(r: &str, device: &str) {
    let cid = find_known(r);
    let dev = wifi_device(device);
    if !cid.is_empty() {
        return activate(&cid, &dev, false);
    }
    nm_t(&["device", "wifi", "rescan"], 15.0);
    let (_, aout, _) = nm(&["-t", "-f", AP_F, "device", "wifi", "list"]);
    let nets = group_networks(&parse_aps(&aout), &HashMap::new());
    let Some(n) = nets.iter().find(|x| gs(x, "ssid") == r) else { die(&format!("no network called {} is in range", r), 1) };
    if gb(n, "secure") {
        die(&format!("{} needs a password; join it once in Settings > Network", r), 1);
    }
    let cid = add_connection(&wifi_settings(r, gs(n, "security_kind"), "", &JoinOpts::default()));
    let d = if dev.is_empty() { gs(n, "device").to_string() } else { dev };
    activate(&cid, &d, true);
}

fn find_known_all(ssid: &str) -> Vec<Value> {
    let cons = wifi_cons();
    if cons.is_empty() {
        return Vec::new();
    }
    let profs = profiles_of(&cons, "connection,802-11-wireless");
    let mut matches: Vec<Value> = profs
        .into_values()
        .filter(|p| gs(p, "ssid") == ssid && matches!(gs(p, "mode"), "" | "infrastructure"))
        .collect();
    matches.sort_by(|a, b| (gi(b, "priority"), gi(b, "timestamp")).cmp(&(gi(a, "priority"), gi(a, "timestamp"))));
    matches
}

fn valid_wifi_secret(kind: &str, secret: &str) -> Result<(), &'static str> {
    match kind {
        "psk" => {
            let n = secret.len();
            if (8..=63).contains(&n) || (n == 64 && is_hex(secret)) {
                Ok(())
            } else {
                Err("Wi-Fi passwords are 8 to 63 bytes, or 64 hex digits")
            }
        }
        "sae" => {
            if !secret.is_empty() {
                Ok(())
            } else {
                Err("enter a Wi-Fi password")
            }
        }
        "wep" => {
            let n = secret.len();
            if [5, 13].contains(&n) || ([10, 26].contains(&n) && is_hex(secret)) {
                Ok(())
            } else {
                Err("WEP keys are 5 or 13 characters, or 10 or 26 hex digits")
            }
        }
        _ => Ok(()),
    }
}

fn resolve_join_security(ssid: &str, explicit: Option<&str>, aps_out: &str) -> String {
    if let Some(s) = explicit {
        return s.to_string();
    }
    let nets = group_networks(&parse_aps(aps_out), &HashMap::new());
    if let Some(n) = nets.iter().find(|x| gs(x, "ssid") == ssid) {
        let kind = gs(n, "security_kind");
        if ["open", "owe", "wep", "psk", "sae", "eap"].contains(&kind) {
            return kind.to_string();
        }
    }
    "psk".to_string()
}

fn preserve_profile_args(old: &Value) -> Vec<String> {
    let mut args = Vec::new();
    if !gb(old, "autoconnect") {
        args.push("connection.autoconnect".into());
        args.push("no".into());
    }
    let prio = gi(old, "priority");
    if prio != 0 {
        args.push("connection.autoconnect-priority".into());
        args.push(prio.to_string());
    }
    let met = gs(old, "metered");
    if matches!(met, "yes" | "no") {
        args.push("connection.metered".into());
        args.push(met.into());
    }
    let dot = gs(old, "dot");
    if !dot.is_empty() && dot != "-1" {
        args.push("connection.dns-over-tls".into());
        args.push(dot.into());
    }
    let mac = gs(old, "mac");
    if matches!(mac, "permanent" | "stable" | "random") {
        args.push("802-11-wireless.cloned-mac-address".into());
        args.push(mac.into());
    }
    for fam in ["ipv4", "ipv6"] {
        let Some(ip) = old.get(fam) else { continue };
        let method = gs(ip, "method");
        if !method.is_empty() && method != "auto" {
            args.push(format!("{}.method", fam));
            args.push(method.into());
            if method == "manual" {
                let addrs: Vec<String> = ip
                    .get("addresses")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect())
                    .unwrap_or_default();
                if !addrs.is_empty() {
                    args.push(format!("{}.addresses", fam));
                    args.push(addrs.join(","));
                }
                let gw = gs(ip, "gateway");
                if !gw.is_empty() {
                    args.push(format!("{}.gateway", fam));
                    args.push(gw.into());
                }
            }
        }
        let dns: Vec<String> = ip
            .get("dns")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()).collect())
            .unwrap_or_default();
        if !dns.is_empty() {
            args.push(format!("{}.dns", fam));
            args.push(dns.join(","));
        }
        if gb(ip, "ignore_auto_dns") {
            args.push(format!("{}.ignore-auto-dns", fam));
            args.push("yes".into());
        }
    }
    args
}

fn cmd_join(argv: &[String]) {
    let keys = ["security", "hidden", "device", "eap", "phase2", "identity", "anonymous", "ca_cert", "secret_file", "ssid"];
    let mut opts: HashMap<&str, String> = HashMap::new();
    opts.insert("eap", "peap".into());
    opts.insert("phase2", "mschapv2".into());
    let mut hidden = false;
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        let k = a.get(2..).map(|x| x.replace('-', "_")).unwrap_or_default();
        if a == "--hidden" {
            hidden = true;
        } else if a.starts_with("--") && keys.contains(&k.as_str()) && i + 1 < argv.len() {
            let key = *keys.iter().find(|x| **x == k).unwrap();
            opts.insert(key, argv[i + 1].clone());
            i += 1;
        } else {
            die(&format!("unknown option {}", a), 2);
        }
        i += 1;
    }
    let o = |k: &str| opts.get(k).cloned().unwrap_or_default();
    let ssid = o("ssid");
    if ssid.is_empty() || ssid.len() > 32 {
        die("the network name must be 1 to 32 bytes", 1);
    }
    let k = if let Some(sec) = opts.get("security") {
        sec.clone()
    } else {
        let (_, aout, _) = nm(&["-t", "-f", AP_F, "device", "wifi", "list", "--rescan", "no"]);
        resolve_join_security(&ssid, None, &aout)
    };
    if !["open", "owe", "wep", "psk", "sae", "eap"].contains(&k.as_str()) {
        die(&format!("unknown security {}", k), 2);
    }
    if !["peap", "ttls", "tls", "pwd"].contains(&o("eap").as_str()) {
        die(&format!("unknown EAP method {}", o("eap")), 2);
    }
    if !["mschapv2", "pap", "gtc", "md5", "chap", "mschap"].contains(&o("phase2").as_str()) {
        die(&format!("unknown inner authentication {}", o("phase2")), 2);
    }
    let secret = read_secret(&o("secret_file"));
    if let Err(msg) = valid_wifi_secret(&k, &secret) {
        die(msg, 1);
    }
    if k == "eap" && o("identity").is_empty() {
        die("enter a user name", 1);
    }
    let old_matches = find_known_all(&ssid);
    let preserved = if let Some(primary) = old_matches.first() {
        let pu = gs(primary, "uuid");
        let full = if !pu.is_empty() {
            let (_, pout, _) = nm_t(&["-t", "-f", "connection,802-11-wireless,ipv4,ipv6", "connection", "show", "uuid", pu], 15.0);
            parse_profiles(&pout).remove(pu).unwrap_or_else(|| primary.clone())
        } else {
            primary.clone()
        };
        preserve_profile_args(&full)
    } else {
        Vec::new()
    };
    let jo = JoinOpts { hidden, eap: o("eap"), phase2: o("phase2"), identity: o("identity"), anonymous: o("anonymous"), ca_cert: o("ca_cert"), ..Default::default() };
    let s = wifi_settings(&ssid, &k, &secret, &jo);
    let cid = add_connection(&s);
    if !preserved.is_empty() {
        let mut margs: Vec<String> = sv(&["connection", "modify", "uuid", &cid]);
        margs.extend(preserved);
        let _ = nm_v(&margs, 30.0);
    }
    let dev = wifi_device(&o("device"));
    let mut args: Vec<String> = ["-w", "45", "connection", "up", "uuid", &cid].iter().map(|s| s.to_string()).collect();
    if !dev.is_empty() {
        args.push("ifname".into());
        args.push(dev);
    }
    let (rc, out, err) = nm_v(&args, 60.0);
    if rc != 0 {
        nm_t(&["connection", "delete", "uuid", &cid], 20.0);
        die_nm(&out, &err);
    }
    for old in &old_matches {
        let ou = gs(old, "uuid");
        if !ou.is_empty() && ou != cid {
            nm_t(&["connection", "delete", "uuid", ou], 20.0);
        }
    }
    println!("connected");
}

fn octet_ok(p: &str) -> bool {
    let b = p.as_bytes();
    if b.is_empty() || b.len() > 3 || !b.iter().all(|c| c.is_ascii_digit()) {
        return false;
    }
    match b.len() {
        1 | 2 => true,
        _ => b[0] == b'1' || (b[0] == b'2' && (b[1] <= b'4' || (b[1] == b'5' && b[2] <= b'5'))),
    }
}

fn valid_ip(a: &str, six: bool) -> bool {
    if six {
        let (addr, zone) = match a.split_once('%') {
            Some((x, z)) => (x, Some(z)),
            None => (a, None),
        };
        if addr.is_empty() || !addr.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
            return false;
        }
        if let Some(z) = zone {
            if z.is_empty() || !z.chars().all(|c| c.is_ascii_alphanumeric()) {
                return false;
            }
        }
        return a.contains(':');
    }
    let parts: Vec<&str> = a.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| octet_ok(p))
}

fn valid_cidr(a: &str, six: bool) -> bool {
    let Some((ip, p)) = a.split_once('/') else { return false };
    if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let n: u64 = p.parse().unwrap_or(u64::MAX);
    valid_ip(ip, six) && n <= if six { 128 } else { 32 }
}

fn sv(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn set_args(key: &str, vals: &[String]) -> (Vec<String>, bool) {
    let v = vals.first().cloned().unwrap_or_default();
    match key {
        "autoconnect" => {
            if !["on", "off", "yes", "no"].contains(&v.as_str()) {
                die("autoconnect takes on or off", 2);
            }
            (sv(&["connection.autoconnect", if v == "on" || v == "yes" { "yes" } else { "no" }]), false)
        }
        "priority" => {
            let d = v.strip_prefix('-').unwrap_or(&v);
            if d.is_empty() || d.len() > 3 || !d.chars().all(|c| c.is_ascii_digit()) {
                die("priority is a number from -999 to 999", 2);
            }
            (sv(&["connection.autoconnect-priority", &v]), false)
        }
        "metered" => {
            let m = match v.as_str() {
                "yes" | "on" => "yes",
                "no" | "off" => "no",
                "auto" | "unknown" => "unknown",
                _ => die("metered takes yes, no or auto", 2),
            };
            (sv(&["connection.metered", m]), false)
        }
        "mac" => {
            if !["permanent", "stable", "random", "default"].contains(&v.as_str()) {
                die("mac takes permanent, stable, random or default", 2);
            }
            (sv(&["802-11-wireless.cloned-mac-address", if v == "default" { "" } else { &v }]), true)
        }
        "rename" => {
            let joined = vals.join(" ");
            let name = strip(&joined);
            if name.is_empty() || name.chars().count() > 64 || name.chars().any(|c| (c as u32) < 32) {
                die("names are 1 to 64 characters", 2);
            }
            (sv(&["connection.id", name]), false)
        }
        "ipv4" | "ipv6" => {
            let six = key == "ipv6";
            let method = match v.as_str() {
                "auto" | "dhcp" => Some("auto"),
                "manual" => Some("manual"),
                "off" => Some("disabled"),
                "link-local" => Some("link-local"),
                _ => None,
            };
            if method.is_none() || (v == "link-local" && !six) {
                die(&format!("{} takes auto, manual{} or off", key, if six { ", link-local" } else { "" }), 2);
            }
            if v == "manual" {
                if vals.len() < 2 || !valid_cidr(&vals[1], six) {
                    die("manual needs ADDRESS/PREFIX", 2);
                }
                let gw = vals.get(2).cloned().unwrap_or_default();
                if !gw.is_empty() && !valid_ip(&gw, six) {
                    die("the router address is not valid", 2);
                }
                return (
                    vec![format!("{}.method", key), "manual".into(), format!("{}.addresses", key), vals[1].clone(), format!("{}.gateway", key), gw],
                    true,
                );
            }
            (vec![format!("{}.method", key), method.unwrap().into(), format!("{}.addresses", key), String::new(), format!("{}.gateway", key), String::new()], true)
        }
        "dns" => {
            if v == "auto" || vals.is_empty() {
                return (sv(&["ipv4.dns", "", "ipv4.ignore-auto-dns", "no", "ipv6.dns", "", "ipv6.ignore-auto-dns", "no"]), true);
            }
            let servers = split_list_str(&vals.join(" "));
            let four: Vec<String> = servers.iter().filter(|s| valid_ip(s, false)).cloned().collect();
            let six: Vec<String> = servers.iter().filter(|s| valid_ip(s, true)).cloned().collect();
            if four.len() + six.len() != servers.len() || servers.is_empty() {
                die("DNS servers must be IP addresses", 2);
            }
            (
                vec![
                    "ipv4.dns".into(),
                    four.join(","),
                    "ipv4.ignore-auto-dns".into(),
                    "yes".into(),
                    "ipv6.dns".into(),
                    six.join(","),
                    "ipv6.ignore-auto-dns".into(),
                    "yes".into(),
                ],
                true,
            )
        }
        "dot" => {
            let m = match v.as_str() {
                "default" => "-1",
                "off" | "no" => "no",
                "opportunistic" => "opportunistic",
                "on" | "yes" => "yes",
                _ => die("dot takes default, on, opportunistic or off", 2),
            };
            (sv(&["connection.dns-over-tls", m]), true)
        }
        _ => die(&format!("unknown setting {}", key), 2),
    }
}

fn cmd_apply(cid: &str, items: &Value) {
    let Some(list) = items.as_array().filter(|l| !l.is_empty()) else { die("apply needs a list of changes", 2) };
    let mut args: Vec<String> = sv(&["connection", "modify", "uuid", cid]);
    let mut reapply = false;
    for it in list {
        let Some(parts) = it.as_array().filter(|p| !p.is_empty() && p.iter().all(|x| x.is_string())) else {
            die("each change is a list of strings", 2)
        };
        let parts: Vec<String> = parts.iter().map(|x| x.as_str().unwrap().to_string()).collect();
        if parts[0] == "dot" && !resolved_active() {
            die("DNS over TLS needs systemd-resolved, which is not running", 1);
        }
        let (a, r) = set_args(&parts[0], &parts[1..]);
        args.extend(a);
        reapply = reapply || r;
    }
    let (rc, out, err) = nm_v(&args, 30.0);
    if rc != 0 {
        die_nm(&out, &err);
    }
    if reapply {
        let (_, cout, _) = nm(&["-t", "-f", CON_F, "connection", "show", "--active"]);
        if parse_connections(&cout).iter().any(|c| gs(c, "uuid") == cid) {
            let (rc, out, err) = nm_t(&["-w", "30", "connection", "up", "uuid", cid], 45.0);
            if rc != 0 {
                die_nm(&out, &err);
            }
        }
    }
    println!("ok");
}

fn saved_password(cid: &str) -> Result<Rec, ()> {
    let (rc, out, err) = nm(&[
        "-s",
        "-t",
        "-f",
        "802-11-wireless-security.psk,802-11-wireless-security.wep-key0,802-11-wireless-security.key-mgmt,802-11-wireless.ssid,802-11-wireless.hidden",
        "connection",
        "show",
        "uuid",
        cid,
    ]);
    if rc != 0 {
        eprintln!("{}: {}", PROG, nm_error(if err.is_empty() { &out } else { &err }));
        return Err(());
    }
    let mut d = Map::new();
    for x in records(&out, "802-11-wireless-security.psk") {
        for (k, v) in x {
            d.insert(k, v);
        }
    }
    Ok(d)
}

fn saved_or_die(cid: &str) -> Rec {
    saved_password(cid).unwrap_or_else(|_| std::process::exit(1))
}

fn cmd_share(cid: &str) -> Map<String, Value> {
    let d = saved_or_die(cid);
    let ssid = rs(&d, "802-11-wireless.ssid", "");
    if ssid.is_empty() {
        die("not a Wi-Fi network", 1);
    }
    let (label, kind) = keymgmt_security(&rs(&d, "802-11-wireless-security.key-mgmt", ""));
    let psk = rs(&d, "802-11-wireless-security.psk", "");
    let pw = if psk.is_empty() { rs(&d, "802-11-wireless-security.wep-key0", "") } else { psk };
    if kind == "eap" {
        die("enterprise networks cannot be shared with a code", 1);
    }
    if kind != "open" && kind != "owe" && pw.is_empty() {
        die("the password is not stored on this computer", 1);
    }
    let payload = wifi_payload(&ssid, &pw, &kind, yes(&rs(&d, "802-11-wireless.hidden", "no")));
    let mut out = qr_json(&payload);
    out.insert("ssid".into(), json!(ssid));
    out.insert("password".into(), json!(pw));
    out.insert("security".into(), json!(label));
    out
}

fn hotspot_find() -> Option<Value> {
    let cons = wifi_cons();
    if cons.is_empty() {
        return None;
    }
    let profs = profiles_of(&cons, "connection,802-11-wireless,802-11-wireless-security");
    let act = |u: &str| cons.iter().rev().find(|c| gs(c, "uuid") == u).map(|c| gb(c, "active"));
    let mut aps: Vec<Value> = profs.values().filter(|p| gs(p, "mode") == "ap").cloned().collect();
    aps.sort_by_key(|p| (!act(gs(p, "uuid")).unwrap_or(false), gs(p, "name") != "Hotspot"));
    let mut p = aps.into_iter().next()?;
    let a = act(gs(&p, "uuid")).unwrap_or(false);
    p["active"] = json!(a);
    Some(p)
}

fn gen_password() -> String {
    let alpha = b"abcdefghijkmnpqrstuvwxyz23456789";
    let r = urandom(12);
    let chars: Vec<char> = r.iter().map(|b| alpha[(*b as usize) % 32] as char).collect();
    chars.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

fn default_ssid() -> String {
    let hn = hostname();
    let h = hn.split('.').next().unwrap_or("");
    let h = if h.is_empty() { "KwickOS" } else { h };
    let h = if h.to_lowercase() != "localhost" { h } else { "KwickOS" };
    let t: String = h.chars().take(24).collect();
    format!("{} Hotspot", t)
}

fn band_label(b: &str) -> &'static str {
    match b {
        "a" => "5",
        "bg" => "2.4",
        _ => "auto",
    }
}

fn cmd_hotspot(argv: &[String]) {
    let sub = argv.first().map(|s| s.as_str()).unwrap_or("status");
    let mut opts: HashMap<&str, String> = HashMap::new();
    let keys = ["ssid", "band", "secret_file", "device"];
    let mut i = 1;
    while i < argv.len() {
        let k = if argv[i].starts_with("--") { argv[i][2..].replace('-', "_") } else { String::new() };
        if let Some(key) = keys.iter().find(|x| **x == k) {
            if i + 1 < argv.len() {
                opts.insert(key, argv[i + 1].clone());
                i += 2;
                continue;
            }
        }
        die(&format!("unknown option {}", argv[i]), 2);
    }
    let o = |k: &str| opts.get(k).cloned().unwrap_or_default();
    if !o("band").is_empty() && !["auto", "2.4", "5"].contains(&o("band").as_str()) {
        die("band is auto, 2.4 or 5", 2);
    }
    let mut h = hotspot_find();
    if sub == "status" {
        let mut out = Map::new();
        out.insert("exists".into(), json!(h.is_some()));
        out.insert("active".into(), json!(h.as_ref().map(|h| gb(h, "active")).unwrap_or(false)));
        out.insert("ssid".into(), json!(h.as_ref().map(|h| gs(h, "ssid").to_string()).unwrap_or_else(default_ssid)));
        out.insert("uuid".into(), json!(h.as_ref().map(|h| gs(h, "uuid")).unwrap_or("")));
        out.insert("band".into(), json!(h.as_ref().map(|h| band_label(gs(h, "band"))).unwrap_or("auto")));
        if let Some(h) = &h {
            match saved_password(gs(h, "uuid")) {
                Ok(d) => {
                    let pw = rs(&d, "802-11-wireless-security.psk", "");
                    out.insert("password".into(), json!(pw));
                    for (k, v) in qr_json(&wifi_payload(gs(h, "ssid"), &pw, "psk", false)) {
                        out.insert(k, v);
                    }
                }
                Err(_) => {
                    out.insert("password".into(), json!(""));
                }
            }
        }
        println!("{}", pyjson::dumps(&Value::Object(out)));
        return;
    }
    if sub == "off" {
        if let Some(h) = &h {
            if gb(h, "active") {
                let (rc, out, err) = nm(&["connection", "down", "uuid", gs(h, "uuid")]);
                if rc != 0 {
                    die_nm(&out, &err);
                }
            }
        }
        println!("off");
        return;
    }
    if sub == "on" || sub == "configure" {
        let mut secret = read_secret(&o("secret_file"));
        let n = secret.chars().count();
        if !secret.is_empty() && !(8..=63).contains(&n) {
            die("hotspot passwords are 8 to 63 characters", 1);
        }
        let ssid = if !o("ssid").is_empty() { o("ssid") } else { h.as_ref().map(|h| gs(h, "ssid").to_string()).unwrap_or_else(default_ssid) };
        if ssid.len() > 32 || ssid.is_empty() {
            die("the network name must be 1 to 32 bytes", 1);
        }
        let band = if !o("band").is_empty() { o("band") } else { h.as_ref().map(|h| band_label(gs(h, "band"))).unwrap_or("auto").to_string() };
        let was = h.as_ref().map(|h| gb(h, "active")).unwrap_or(false);
        if let Some(hh) = &h {
            if !o("ssid").is_empty() || !o("band").is_empty() || !secret.is_empty() {
                if secret.is_empty() {
                    secret = saved_password(gs(hh, "uuid")).map(|d| rs(&d, "802-11-wireless-security.psk", "")).unwrap_or_default();
                }
                nm_t(&["connection", "delete", "uuid", gs(hh, "uuid")], 20.0);
                h = None;
            }
        }
        let cid = match &h {
            None => {
                let pw = if secret.is_empty() { gen_password() } else { secret };
                let b = match band.as_str() {
                    "5" => "a",
                    "2.4" => "bg",
                    _ => "",
                };
                let jo = JoinOpts { mode: "ap".into(), band: b.into(), con_name: Some("Hotspot".into()), ..Default::default() };
                add_connection(&wifi_settings(&ssid, "psk", &pw, &jo))
            }
            Some(h) => gs(h, "uuid").to_string(),
        };
        if sub == "on" || was {
            let dev = wifi_device(&o("device"));
            if dev.is_empty() {
                die("no Wi-Fi device can host a hotspot", 1);
            }
            let (rc, out, err) = nm_t(&["-w", "30", "connection", "up", "uuid", &cid, "ifname", &dev], 45.0);
            if rc != 0 {
                die_nm(&out, &err);
            }
        }
        println!("{}", if sub == "on" || was { "on" } else { "saved" });
        return;
    }
    die("hotspot takes on, off, status or configure", 2);
}

fn watch(timeout: i64) {
    match dbus::watch(timeout) {
        Some(ev) => println!("{}", ev),
        None => watch_nmcli(timeout),
    }
}

fn watch_nmcli(timeout: i64) {
    let t = Duration::from_secs(std::cmp::max(1, timeout) as u64);
    let mut child = match Command::new(nmcli()).arg("monitor").env("LC_ALL", "C").env("LANG", "C").stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
        Ok(c) => c,
        Err(_) => {
            std::thread::sleep(t);
            println!("timeout");
            return;
        }
    };
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        let mut r = BufReader::new(out);
        loop {
            let mut buf = Vec::new();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => {
                    let _ = tx.send(None);
                    break;
                }
                Ok(_) => {
                    if tx.send(Some(decode(&buf))).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut end = Instant::now() + t;
    let mut event = String::new();
    while Instant::now() < end {
        let wait = std::cmp::max(Duration::from_millis(50), end.saturating_duration_since(Instant::now()));
        match rx.recv_timeout(wait) {
            Err(_) => break,
            Ok(None) => {
                let left = end.saturating_duration_since(Instant::now());
                std::thread::sleep(std::cmp::min(left, Duration::from_secs(5)));
                break;
            }
            Ok(Some(line)) => {
                let l = strip(&line);
                if !l.is_empty() {
                    event = l.to_string();
                    end = std::cmp::min(end, Instant::now() + Duration::from_millis(400));
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    println!("{}", if event.is_empty() { "timeout" } else { &event });
}

fn fixture(cmd: &str, rest: &[String]) {
    let path = std::env::var("KWICK_NETWORK_FIXTURE").unwrap_or_default();
    let fx: Value = match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => die(&e, 1),
    };
    let empty = json!({});
    let st = fx.get("state").unwrap_or(&empty);
    let secrets = fx.get("secrets").unwrap_or(&empty);
    match cmd {
        "state" => println!("{}", pyjson::dumps(st)),
        "status" => println!("{}", pyjson::dumps(&status_of(st))),
        "watch" => {
            let n = if rest.len() > 1 { num(&rest[1], 90) } else { 90 };
            if n > 0 {
                std::thread::sleep(Duration::from_secs(n as u64));
            }
            println!("timeout");
        }
        "password" | "share" => {
            let want = rest.first().map(|s| s.as_str()).unwrap_or("");
            let known = st.get("wifi").and_then(|w| w.get("known")).and_then(|k| k.as_array()).cloned().unwrap_or_default();
            let Some(k) = known.iter().find(|k| gs(k, "uuid") == want) else { die("no such network", 1) };
            let pw = secrets.get(gs(k, "uuid")).map(pyjson::text).unwrap_or_default();
            if cmd == "password" {
                println!("{}", pw);
            } else {
                let kind = k.get("security_kind").map(pyjson::text).unwrap_or_else(|| "psk".into());
                let hidden = k.get("hidden").map(pyjson::truthy).unwrap_or(false);
                let mut out = qr_json(&wifi_payload(gs(k, "ssid"), &pw, &kind, hidden));
                out.insert("ssid".into(), k["ssid"].clone());
                out.insert("password".into(), json!(pw));
                out.insert("security".into(), k.get("security").cloned().unwrap_or(json!("")));
                println!("{}", pyjson::dumps(&Value::Object(out)));
            }
        }
        "hotspot" if rest.is_empty() || rest[0] == "status" => {
            let mut h = fx.get("hotspot").and_then(|h| h.as_object()).cloned().unwrap_or_default();
            if !h.is_empty() {
                let ssid = h.get("ssid").map(pyjson::text).unwrap_or_default();
                let pw = h.get("password").map(pyjson::text).unwrap_or_default();
                for (k, v) in qr_json(&wifi_payload(&ssid, &pw, "psk", false)) {
                    h.insert(k, v);
                }
            }
            println!("{}", pyjson::dumps(&Value::Object(h)));
        }
        "proxy" if rest.is_empty() => println!("{}", pyjson::dumps(st.get("proxy").unwrap_or(&empty))),
        "qr" => println!("{}", pyjson::dumps(&Value::Object(qr_json(&rest.join(" "))))),
        _ => println!("ok"),
    }
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if argv.is_empty() || ["-h", "--help", "help"].contains(&argv[0].as_str()) {
        print!("{}", USAGE);
        return;
    }
    let cmd = argv[0].as_str();
    let rest = &argv[1..];
    if env_nonempty("KWICK_NETWORK_FIXTURE").is_some() {
        return fixture(cmd, rest);
    }
    match cmd {
        "state" => println!("{}", pyjson::dumps(&gather())),
        "status" => {
            let s = status_of(&gather());
            if rest.first().map(|x| x == "--json").unwrap_or(false) {
                println!("{}", pyjson::dumps(&s));
            } else {
                println!("wifi {}", if gb(&s["wifi"], "enabled") { "on" } else { "off" });
                let ssid = gs(&s["wifi"], "ssid");
                println!("network {}", if ssid.is_empty() { "-" } else { ssid });
                println!("hotspot {}", if gb(&s, "hotspot") { "on" } else { "off" });
            }
        }
        "watch" => {
            let mut t = 90;
            if rest.len() >= 2 && rest[0] == "--timeout" {
                t = num(&rest[1], 90);
            }
            watch(t);
        }
        "scan" => {
            nm_t(&["device", "wifi", "rescan"], 20.0);
            println!("ok");
        }
        "wifi" => {
            if rest.is_empty() || (rest[0] != "on" && rest[0] != "off") {
                die("wifi takes on or off", 2);
            }
            let (rc, out, err) = nm(&["radio", "wifi", &rest[0]]);
            if rc != 0 {
                die_nm(&out, &err);
            }
            println!("{}", rest[0]);
        }
        "connect" => {
            if rest.is_empty() {
                die("connect needs a network name", 2);
            }
            let dev = if rest.len() > 2 && rest[1] == "--device" { rest[2].as_str() } else { "" };
            cmd_connect(&rest[0], dev);
        }
        "join" => cmd_join(rest),
        "disconnect" => {
            if rest.is_empty() {
                die("disconnect needs a device", 2);
            }
            let (rc, out, err) = nm(&["device", "disconnect", &rest[0]]);
            if rc != 0 {
                die_nm(&out, &err);
            }
            println!("ok");
        }
        "up" | "down" => {
            if rest.is_empty() {
                die(&format!("{} needs a connection", cmd), 2);
            }
            if cmd == "up" {
                activate(&rest[0], rest.get(1).map(|s| s.as_str()).unwrap_or(""), false);
            } else {
                let (rc, out, err) = nm(&["connection", "down", "uuid", &rest[0]]);
                if rc != 0 {
                    die_nm(&out, &err);
                }
                println!("ok");
            }
        }
        "forget" => {
            if rest.is_empty() {
                die("forget needs a connection", 2);
            }
            let (rc, out, err) = nm(&["connection", "delete", "uuid", &rest[0]]);
            if rc != 0 {
                die_nm(&out, &err);
            }
            println!("ok");
        }
        "set" => {
            if rest.len() < 2 {
                die("set needs a connection and a key", 2);
            }
            let item: Vec<Value> = rest[1..].iter().map(|s| json!(s)).collect();
            cmd_apply(&rest[0], &json!([item]));
        }
        "apply" => {
            if rest.len() < 2 {
                die("apply needs a connection and a JSON list of changes", 2);
            }
            let items: Value = match serde_json::from_str(&rest[1]) {
                Ok(v) => v,
                Err(_) => die("apply needs a JSON list of changes", 2),
            };
            cmd_apply(&rest[0], &items);
        }
        "password" => {
            if rest.is_empty() {
                die("password needs a connection", 2);
            }
            let d = saved_or_die(&rest[0]);
            let psk = rs(&d, "802-11-wireless-security.psk", "");
            println!("{}", if psk.is_empty() { rs(&d, "802-11-wireless-security.wep-key0", "") } else { psk });
        }
        "share" => {
            if rest.is_empty() {
                die("share needs a connection", 2);
            }
            println!("{}", pyjson::dumps(&Value::Object(cmd_share(&rest[0]))));
        }
        "hotspot" => cmd_hotspot(rest),
        "proxy" => {
            if rest.is_empty() {
                println!("{}", pyjson::dumps(&proxy_get()));
            } else {
                proxy_set(&rest[0], rest.get(1).map(|s| s.as_str()).unwrap_or(""), rest.get(2).map(|s| s.as_str()).unwrap_or(""));
                println!("ok");
            }
        }
        "qr" => println!("{}", pyjson::dumps(&Value::Object(qr_json(&rest.join(" "))))),
        _ => {
            eprint!("{}", USAGE);
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terse_split_keeps_escaped_colons() {
        assert_eq!(split_terse("Home\\: 5G:AA\\:BB:a\\\\b:"), vec!["Home: 5G", "AA:BB", "a\\b", ""]);
    }

    #[test]
    fn security_labels() {
        let cases = [
            ("WPA2 WPA3", "WPA2/WPA3 Personal", "psk", true),
            ("WPA3", "WPA3 Personal", "sae", true),
            ("WPA2", "WPA2 Personal", "psk", true),
            ("WPA1 WPA2", "WPA2 Personal", "psk", true),
            ("WPA2 802.1X", "WPA2 Enterprise", "eap", true),
            ("WPA3 802.1X", "WPA3 Enterprise", "eap", true),
            ("WEP", "WEP", "wep", true),
            ("OWE", "Enhanced Open", "owe", false),
            ("", "None", "open", false),
            ("--", "None", "open", false),
        ];
        for (sec, label, kind, secure) in cases {
            let s = security_info(sec);
            assert_eq!((s.0.as_str(), s.1.as_str(), s.2), (label, kind, secure), "{}", sec);
        }
    }

    #[test]
    fn netmask_and_kinds() {
        assert_eq!(prefix_mask("24"), "255.255.255.0");
        assert_eq!(prefix_mask("20"), "255.255.240.0");
        assert_eq!(prefix_mask("0"), "0.0.0.0");
        assert_eq!(prefix_mask("40"), "");
        assert_eq!(kind_of("ethernet", "thunderbolt-net"), "thunderbolt");
        assert_eq!(kind_of("ethernet", "rndis_host"), "tether");
        assert_eq!(kind_of("ethernet", "r8152"), "usb");
        assert_eq!(kind_of("gsm", ""), "mobile");
        assert_eq!(kind_of("bt", ""), "bluetooth");
    }

    #[test]
    fn wifi_payloads() {
        assert_eq!(wifi_payload("Home", "pass;word", "psk", false), "WIFI:T:WPA;S:Home;P:pass\\;word;;");
        assert_eq!(wifi_payload("a:b,c\"d\\", "x", "sae", true), "WIFI:T:SAE;S:a\\:b\\,c\\\"d\\\\;P:x;H:true;;");
        assert_eq!(wifi_payload("Cafe", "", "open", false), "WIFI:T:nopass;S:Cafe;;");
    }

    #[test]
    fn settings_shape() {
        let s = wifi_settings("Home", "psk", "secret123", &JoinOpts::default());
        assert!(matches!(setting(&s, "802-11-wireless", "ssid"), Some(Var::Ay(b)) if b == b"Home"));
        assert_eq!(var_str(setting(&s, "802-11-wireless-security", "key-mgmt")), "wpa-psk");
        assert_eq!(var_str(setting(&s, "802-11-wireless-security", "psk")), "secret123");
        assert!(matches!(setting(&s, "802-11-wireless-security", "psk-flags"), Some(Var::U(0))));
        assert!(setting(&s, "connection", "permissions").is_none());
        assert!(setting(&wifi_settings("Cafe", "open", "", &JoinOpts::default()), "802-11-wireless-security", "key-mgmt").is_none());
        let jo = JoinOpts { hidden: true, eap: "ttls".into(), phase2: "pap".into(), identity: "me".into(), anonymous: "anon".into(), ca_cert: "/etc/ca.pem".into(), ..Default::default() };
        let h = wifi_settings("Lab", "eap", "pw", &jo);
        assert!(matches!(setting(&h, "802-11-wireless", "hidden"), Some(Var::B(true))));
        assert_eq!(var_str(setting(&h, "802-1x", "phase2-auth")), "pap");
        assert_eq!(var_str(setting(&h, "802-1x", "anonymous-identity")), "anon");
        assert!(matches!(setting(&h, "802-1x", "ca-cert"), Some(Var::Ay(b)) if b == b"file:///etc/ca.pem\0"));
        let ap = wifi_settings("Share", "psk", "secret123", &JoinOpts { mode: "ap".into(), band: "bg".into(), con_name: Some("Hotspot".into()), ..Default::default() });
        assert_eq!(var_str(setting(&ap, "ipv4", "method")), "shared");
        assert_eq!(var_str(setting(&ap, "802-11-wireless", "band")), "bg");
        assert!(matches!(setting(&ap, "connection", "autoconnect"), Some(Var::B(false))));
        assert_eq!(var_str(setting(&ap, "connection", "id")), "Hotspot");
        let wep = wifi_settings("Old", "wep", "abcde", &JoinOpts::default());
        assert!(matches!(setting(&wep, "802-11-wireless-security", "wep-key-type"), Some(Var::U(2))));
        let args = nmcli_add_args(&wifi_settings("Home: 5G", "psk", "secret123", &JoinOpts { hidden: true, ..Default::default() }));
        assert_eq!(&args[..8], &["connection", "add", "type", "wifi", "con-name", "Home: 5G", "ssid", "Home: 5G"]);
        let joined = args.join(" ");
        assert!(joined.contains("802-11-wireless-security.psk secret123"));
        assert!(joined.contains("802-11-wireless.hidden yes"));
        assert!(!joined.contains("connection.uuid"));
    }

    #[test]
    fn kde_proxy_values() {
        assert_eq!(parse_kde_proxy("http://proxy 8080"), ("proxy".into(), "8080".into()));
        assert_eq!(parse_kde_proxy("http://proxy:3128/"), ("proxy".into(), "3128".into()));
        assert_eq!(parse_kde_proxy(""), ("".into(), "".into()));
        assert_eq!(parse_kde_proxy("http://[::1]:80"), ("[::1]".into(), "80".into()));
        assert_eq!(parse_kde_proxy("http://a:b"), ("http://a:b".into(), "".into()));
    }

    #[test]
    fn ips() {
        assert!(valid_ip("10.0.0.255", false));
        assert!(!valid_ip("10.0.0.300", false));
        assert!(!valid_ip("10.0.0.099", false));
        assert!(valid_ip("10.0.0.09", false));
        assert!(valid_cidr("2001:db8::5/64", true));
        assert!(!valid_cidr("2001:db8::5", true));
        assert!(valid_ip("fe80::1%eth0", true));
    }

    #[test]
    fn signal_filter() {
        let p = "org.freedesktop.DBus.Properties";
        let k = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!dbus::wanted_signal(p, "PropertiesChanged", Some("org.freedesktop.NetworkManager.AccessPoint"), Some(&k(&["Strength"]))));
        assert!(!dbus::wanted_signal(p, "PropertiesChanged", Some("org.freedesktop.NetworkManager.Device.Statistics"), Some(&k(&["RxBytes"]))));
        assert!(dbus::wanted_signal(p, "PropertiesChanged", Some("org.freedesktop.NetworkManager.Device"), Some(&k(&["State"]))));
        assert!(!dbus::wanted_signal(p, "PropertiesChanged", Some("org.freedesktop.NetworkManager.Device"), Some(&k(&["LastSeen", "Bitrate"]))));
        assert!(dbus::wanted_signal("org.freedesktop.NetworkManager.Device.Wireless", "AccessPointAdded", None, None));
        assert!(!dbus::wanted_signal("org.freedesktop.NetworkManager.AccessPoint", "PropertiesChanged", None, Some(&k(&["Strength"]))));
        assert!(dbus::wanted_signal("org.freedesktop.NetworkManager", "PropertiesChanged", None, None));
    }

    #[test]
    fn errors_are_friendly() {
        assert_eq!(nm_error("Error: Connection activation failed: Secrets were required, but not provided."), "The password is incorrect or the network refused the login.");
        assert_eq!(nm_error("Error: No network with SSID 'x' found."), "The network is out of range.");
        assert_eq!(nm_error("Error: something odd"), "something odd");
        let hint = "Error: Connection activation failed: Secrets were required, but not provided\nHint: use 'journalctl -xe NM_CONNECTION=1 + NM_DEVICE=wlan0' to get more details.\n";
        assert_eq!(nm_error(hint), WRONG_PASSWORD);
        assert_eq!(
            nm_error("Error: Connection activation failed: 802.1X supplicant took too long to authenticate\nHint: use 'journalctl -xe' to get more details."),
            "The Wi-Fi login timed out: check the password and move closer to the router."
        );
        assert_eq!(
            nm_error("Error: Connection activation failed: IP configuration could not be reserved (no available address, timeout, etc.)"),
            "Joined the network, but it gave no IP address (DHCP did not answer)."
        );
        assert_eq!(nm_error("Error: Connection activation failed: The Wi-Fi network could not be found"), "The network is out of range.");
        assert_eq!(nm_error("Error: Connection activation failed: The connection attempt timed out"), "The network did not answer in time.");
        assert_eq!(nm_error("Error: Connection activation failed: 802.1X supplicant configuration failed"), "The Wi-Fi security settings were rejected: forget the network and join it again.");
        assert_eq!(nm_error("Error: Connection activation failed: No valid secrets"), WRONG_PASSWORD);
        assert_eq!(reason_message(8).unwrap().0, "wrong-password");
        assert_eq!(reason_message(11).unwrap().0, "auth-timeout");
        assert_eq!(reason_message(16).unwrap().0, "no-dhcp");
        assert!(reason_message(0).is_none());
    }

    #[test]
    fn recent_wifi_failures() {
        let w = "/org/freedesktop/NetworkManager/Devices/3".to_string();
        let text = "1000 /org/freedesktop/NetworkManager/Devices/3 7\n1500 /org/freedesktop/NetworkManager/Devices/3 11\n1600 /org/freedesktop/NetworkManager/Devices/2 17\nbad line\n1700 /org/freedesktop/NetworkManager/Devices/3 99\n";
        let f = recent_failures(text, 1800, &[w.clone()]);
        assert_eq!(f.len(), 3);
        assert_eq!((gs(&f[1], "id"), gi(&f[1], "reason")), ("auth-timeout", 11));
        assert_eq!(gs(&f[2], "id"), "other");
        assert_eq!(recent_failures(text, 2450, &[w.clone()]).len(), 1);
        assert!(recent_failures(text, 1800, &[]).is_empty());
        assert_eq!(dbus::failed_transition("org.freedesktop.NetworkManager.Device", "StateChanged", 120, 8), Some(8));
        assert_eq!(dbus::failed_transition("org.freedesktop.NetworkManager.Device", "StateChanged", 30, 8), None);
        assert_eq!(dbus::failed_transition("org.freedesktop.NetworkManager.Device", "StateChanged", 120, 0), None);
    }

    #[test]
    fn uuid_and_password_shapes() {
        let u = uuid4();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        let p = gen_password();
        assert_eq!(p.len(), 14);
        assert_eq!(p.matches('-').count(), 2);
    }

    #[test]
    fn nmcli_added_uuid_parsing() {
        let line = "Connection 'Cafe (Guest)' (223d4af3-66d9-4755-922d-3b73793183d9) successfully added.\n";
        assert_eq!(parse_added_uuid(line).as_deref(), Some("223d4af3-66d9-4755-922d-3b73793183d9"));
        assert_eq!(parse_added_uuid("Error: failed\n"), None);
        assert_eq!(parse_added_uuid("Connection 'X' (not-a-uuid) successfully added.\n"), None);
    }

    #[test]
    fn records_preserve_edge_spaces_and_dash_ssid() {
        let txt = concat!(
            "connection.id:spaced\n",
            "connection.uuid:11111111-2222-4333-8444-555555555555\n",
            "802-11-wireless.ssid:  Cafe  \n",
            "802-11-wireless-security.psk:  pass word \r\n",
            "802-11-wireless-security.wep-key0: ab cd \n",
            "ipv4.gateway:--\n",
            "connection.id:dashes\n",
            "connection.uuid:22222222-2222-4333-8444-555555555555\n",
            "802-11-wireless.ssid:--\n",
            "802-11-wireless-security.psk:--\n",
        );
        let recs = records(txt, "connection.id");
        assert_eq!(recs.len(), 2);
        assert_eq!(rs(&recs[0], "802-11-wireless.ssid", ""), "  Cafe  ");
        assert_eq!(rs(&recs[0], "802-11-wireless-security.psk", ""), "  pass word ");
        assert_eq!(rs(&recs[0], "802-11-wireless-security.wep-key0", ""), " ab cd ");
        assert_eq!(rs(&recs[0], "ipv4.gateway", ""), "");
        assert_eq!(rs(&recs[1], "802-11-wireless.ssid", ""), "--");
        assert_eq!(rs(&recs[1], "802-11-wireless-security.psk", ""), "");
    }

    #[test]
    fn dual_stack_dns_ignores_auto_dns_on_both_families() {
        let (v4_args, reapply) = set_args("dns", &["1.1.1.1".into()]);
        assert!(reapply);
        assert_eq!(
            v4_args,
            sv(&["ipv4.dns", "1.1.1.1", "ipv4.ignore-auto-dns", "yes", "ipv6.dns", "", "ipv6.ignore-auto-dns", "yes"])
        );
        let (v6_args, _) = set_args("dns", &["2606:4700:4700::1111".into()]);
        assert_eq!(
            v6_args,
            sv(&["ipv4.dns", "", "ipv4.ignore-auto-dns", "yes", "ipv6.dns", "2606:4700:4700::1111", "ipv6.ignore-auto-dns", "yes"])
        );
        let (auto_args, _) = set_args("dns", &["auto".into()]);
        assert_eq!(
            auto_args,
            sv(&["ipv4.dns", "", "ipv4.ignore-auto-dns", "no", "ipv6.dns", "", "ipv6.ignore-auto-dns", "no"])
        );
    }

    #[test]
    fn wpa2_and_wpa3_secret_validation() {
        assert!(valid_wifi_secret("psk", "12345678").is_ok());
        assert!(valid_wifi_secret("psk", &"a".repeat(63)).is_ok());
        assert!(valid_wifi_secret("psk", &"a".repeat(64)).is_ok());
        assert!(valid_wifi_secret("psk", &"z".repeat(64)).is_err());
        assert!(valid_wifi_secret("psk", "short").is_err());
        let multibyte_64 = format!("{}é", "a".repeat(62));
        assert_eq!(multibyte_64.chars().count(), 63);
        assert_eq!(multibyte_64.len(), 64);
        assert!(valid_wifi_secret("psk", &multibyte_64).is_err());
        assert!(valid_wifi_secret("sae", "x").is_ok());
        assert!(valid_wifi_secret("sae", &"z".repeat(100)).is_ok());
        assert!(valid_wifi_secret("sae", "").is_err());
    }

    #[test]
    fn auto_security_and_gsettings_ignore_hosts() {
        let aps = " :Home:AA\\:BB\\:CC\\:DD\\:EE\\:01:Infra:36:5180 MHz:866 Mbit/s:80:WPA2 WPA3:wlan0\n :Pure3:AA\\:BB\\:CC\\:DD\\:EE\\:02:Infra:36:5180 MHz:866 Mbit/s:80:WPA3:wlan0\n";
        assert_eq!(resolve_join_security("Home", None, aps), "psk");
        assert_eq!(resolve_join_security("Pure3", None, aps), "sae");
        assert_eq!(resolve_join_security("Unknown", None, aps), "psk");
        assert_eq!(gsettings_ignore_hosts(""), "@as []");
        assert_eq!(gsettings_ignore_hosts(" , "), "@as []");
        assert_eq!(gsettings_ignore_hosts("localhost, *.local"), "['localhost', '*.local']");
    }

    #[test]
    fn preserve_non_security_profile_settings() {
        let old = json!({
            "autoconnect": false,
            "priority": 10,
            "metered": "yes",
            "dot": "opportunistic",
            "mac": "stable",
            "ipv4": {"method": "manual", "addresses": ["10.0.0.5/24"], "gateway": "10.0.0.1", "dns": ["1.1.1.1"], "ignore_auto_dns": true},
            "ipv6": {"method": "auto", "addresses": [], "gateway": "", "dns": [], "ignore_auto_dns": true}
        });
        let args = preserve_profile_args(&old);
        assert!(args.windows(2).any(|w| w == ["connection.autoconnect", "no"]));
        assert!(args.windows(2).any(|w| w == ["connection.autoconnect-priority", "10"]));
        assert!(args.windows(2).any(|w| w == ["connection.metered", "yes"]));
        assert!(args.windows(2).any(|w| w == ["connection.dns-over-tls", "opportunistic"]));
        assert!(args.windows(2).any(|w| w == ["802-11-wireless.cloned-mac-address", "stable"]));
        assert!(args.windows(2).any(|w| w == ["ipv4.method", "manual"]));
        assert!(args.windows(2).any(|w| w == ["ipv4.addresses", "10.0.0.5/24"]));
        assert!(args.windows(2).any(|w| w == ["ipv4.gateway", "10.0.0.1"]));
        assert!(args.windows(2).any(|w| w == ["ipv4.dns", "1.1.1.1"]));
        assert!(args.windows(2).any(|w| w == ["ipv4.ignore-auto-dns", "yes"]));
        assert!(args.windows(2).any(|w| w == ["ipv6.ignore-auto-dns", "yes"]));
    }
}
