use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zbus::blocking::{connection, proxy, Connection, MessageIterator};
use zbus::message::Type;
use zbus::proxy::{CacheProperties, MethodFlags};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{DBusError, MatchRule};

pub enum Var {
    S(String),
    B(bool),
    U(u32),
    Ay(Vec<u8>),
    As(Vec<String>),
}

pub type Settings = Vec<(String, Vec<(String, Var)>)>;

fn message(e: &zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(name, desc, _) => format!("GDBus.Error:{}: {}", name.as_str(), desc.clone().unwrap_or_default()),
        zbus::Error::FDO(f) => format!("GDBus.Error:{}: {}", f.name().as_str(), f.description().unwrap_or_default()),
        other => other.to_string(),
    }
}

pub fn add(s: &Settings) -> Option<Result<(), String>> {
    let conn = connection::Builder::system().ok()?.method_timeout(Duration::from_secs(120)).build().ok()?;
    let mut conv: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
    for (setting, props) in s {
        let mut m = HashMap::new();
        for (k, v) in props {
            let val = match v {
                Var::S(x) => Value::from(x.as_str()),
                Var::B(x) => Value::from(*x),
                Var::U(x) => Value::from(*x),
                Var::Ay(x) => Value::from(x.clone()),
                Var::As(x) => Value::from(x.clone()),
            };
            m.insert(k.as_str(), val);
        }
        conv.insert(setting.as_str(), m);
    }
    let p = match proxy::Builder::<proxy::Proxy>::new(&conn)
        .destination("org.freedesktop.NetworkManager")
        .and_then(|b| b.path("/org/freedesktop/NetworkManager/Settings"))
        .and_then(|b| b.interface("org.freedesktop.NetworkManager.Settings"))
        .map(|b| b.cache_properties(CacheProperties::No))
        .and_then(|b| b.build())
    {
        Ok(p) => p,
        Err(e) => return Some(Err(message(&e))),
    };
    let r: zbus::Result<Option<OwnedObjectPath>> = p.call_with_flags("AddConnection", MethodFlags::AllowInteractiveAuth.into(), &(conv,));
    Some(r.map(|_| ()).map_err(|e| message(&e)))
}

const QUIET: [&str; 6] = ["Strength", "LastSeen", "TxBytes", "RxBytes", "RefreshRateMs", "Bitrate"];

pub fn wanted_signal(iface: &str, name: &str, target: Option<&str>, keys: Option<&[String]>) -> bool {
    if name == "PropertiesChanged" && iface == "org.freedesktop.DBus.Properties" {
        if let Some(keys) = keys {
            if matches!(target, Some("org.freedesktop.NetworkManager.AccessPoint") | Some("org.freedesktop.NetworkManager.Device.Statistics")) {
                return false;
            }
            return keys.iter().any(|k| !QUIET.contains(&k.as_str()));
        }
        return true;
    }
    if name == "PropertiesChanged" {
        if let Some(keys) = keys {
            return keys.iter().any(|k| !QUIET.contains(&k.as_str()));
        }
        return true;
    }
    true
}

fn wanted(m: &zbus::Message) -> Option<String> {
    let h = m.header();
    let name = h.member()?.as_str().to_string();
    let iface = h.interface().map(|i| i.as_str().to_string()).unwrap_or_default();
    let body = m.body();
    let full = body.signature().to_string();
    let sig = full.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(&full);
    let ok = if name == "PropertiesChanged" && iface == "org.freedesktop.DBus.Properties" && sig == "sa{sv}as" {
        match body.deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>() {
            Ok((i, props, _)) => {
                let keys: Vec<String> = props.into_keys().collect();
                wanted_signal(&iface, &name, Some(&i), Some(&keys))
            }
            Err(_) => true,
        }
    } else if name == "PropertiesChanged" && iface != "org.freedesktop.DBus.Properties" && sig == "a{sv}" {
        match body.deserialize::<HashMap<String, OwnedValue>>() {
            Ok(props) => {
                let keys: Vec<String> = props.into_keys().collect();
                wanted_signal(&iface, &name, None, Some(&keys))
            }
            Err(_) => true,
        }
    } else {
        wanted_signal(&iface, &name, None, None)
    };
    if ok {
        Some(name)
    } else {
        None
    }
}

pub const DEVICE_FAILED: u32 = 120;

pub fn failed_transition(iface: &str, name: &str, new: u32, reason: u32) -> Option<u32> {
    (iface == "org.freedesktop.NetworkManager.Device" && name == "StateChanged" && new == DEVICE_FAILED && reason != 0).then_some(reason)
}

fn failed(m: &zbus::Message) -> Option<(String, u32)> {
    let h = m.header();
    let name = h.member()?.as_str().to_string();
    let iface = h.interface()?.as_str().to_string();
    if name != "StateChanged" {
        return None;
    }
    let path = h.path()?.as_str().to_string();
    let (new, _old, reason) = m.body().deserialize::<(u32, u32, u32)>().ok()?;
    failed_transition(&iface, &name, new, reason).map(|r| (path, r))
}

pub fn watch(timeout: i64) -> Option<String> {
    let conn = Connection::system().ok()?;
    let rule = MatchRule::builder().msg_type(Type::Signal).sender("org.freedesktop.NetworkManager").ok()?.build();
    let it = MessageIterator::for_match_rule(rule, &conn, Some(256)).ok()?;
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for m in it {
            if let Ok(m) = m {
                if m.message_type() != Type::Signal {
                    continue;
                }
                if let Some((path, reason)) = failed(&m) {
                    crate::record_failure(&path, reason);
                }
                if let Some(n) = wanted(&m) {
                    if tx.send(n).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut end = Instant::now() + Duration::from_secs(std::cmp::max(1, timeout) as u64);
    let mut event: Option<String> = None;
    loop {
        let now = Instant::now();
        if now >= end {
            break;
        }
        match rx.recv_timeout(end - now) {
            Ok(n) => {
                if event.is_none() {
                    event = Some(n);
                    end = std::cmp::min(end, Instant::now() + Duration::from_millis(400));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(end.saturating_duration_since(Instant::now()));
                break;
            }
        }
    }
    drop(conn);
    Some(event.unwrap_or_else(|| "timeout".into()))
}
