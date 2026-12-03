use crate::py::{env_or, join, now, sleep};
use std::path::Path;
use std::time::Duration;
use zbus::blocking::Connection;
use zbus::zvariant::{Array, Structure, Value};

pub type Who = (String, String, String, String);

pub trait Kga {
    fn ready(&mut self) -> bool;
    fn get(&mut self, component: &str, action: &str) -> Option<Vec<i64>>;
    fn register(&mut self, ids: &[&str]) -> bool;
    fn set(&mut self, ids: &[&str], keys: &[i32]) -> bool;
    fn set_foreign(&mut self, ids: &[&str], keys: &[i32]) -> bool;
    fn who(&mut self, qt: i32) -> Option<Vec<Who>>;
    fn invoke(&mut self, component: &str, action: &str) -> bool;
    fn block(&mut self, on: bool) -> bool;
    fn wait(&mut self, secs: f64) -> bool {
        let deadline = now() + secs;
        loop {
            if self.ready() {
                return true;
            }
            if now() >= deadline {
                return false;
            }
            sleep(0.5);
        }
    }
}

pub fn bus_available() -> bool {
    if env_or("DBUS_SESSION_BUS_ADDRESS").is_some() {
        return true;
    }
    match env_or("XDG_RUNTIME_DIR") {
        Some(d) => Path::new(&join(&d, "bus")).exists(),
        None => false,
    }
}

pub fn dbus_path(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect()
}

#[derive(Default)]
pub struct Bus {
    conn: Option<Connection>,
}

const DEST: &str = "org.kde.kglobalaccel";
const PATH: &str = "/kglobalaccel";
const IFACE: &str = "org.kde.KGlobalAccel";

impl Bus {
    fn conn(&mut self) -> Option<&Connection> {
        if self.conn.is_none() {
            let c = zbus::blocking::connection::Builder::session().ok()?.method_timeout(Duration::from_secs(5)).build().ok()?;
            self.conn = Some(c);
        }
        self.conn.as_ref()
    }

    fn call<B>(&mut self, method: &str, body: &B) -> Option<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let c = self.conn()?;
        c.call_method(Some(DEST), PATH, Some(IFACE), method, body).ok()
    }
}

fn first_int(v: &Value) -> Option<i64> {
    match v {
        Value::I32(n) => Some(*n as i64),
        Value::U32(n) => Some(*n as i64),
        Value::I64(n) => Some(*n),
        Value::Structure(s) => s.fields().first().and_then(first_int),
        Value::Array(a) => a.iter().next().and_then(first_int),
        Value::Value(b) => first_int(b),
        _ => None,
    }
}

fn body_array(msg: &zbus::Message) -> Option<Vec<Value<'static>>> {
    let body = msg.body();
    if let Ok(a) = body.deserialize::<Array>() {
        return Some(a.iter().map(|v| v.try_to_owned().map(Into::into).unwrap_or(Value::Bool(false))).collect());
    }
    if let Ok(s) = body.deserialize::<Structure>() {
        if let Some(Value::Array(a)) = s.fields().first() {
            return Some(a.iter().map(|v| v.try_to_owned().map(Into::into).unwrap_or(Value::Bool(false))).collect());
        }
    }
    None
}

fn strings(v: &Value) -> Vec<String> {
    match v {
        Value::Structure(s) => s.fields().iter().filter_map(|f| match f {
            Value::Str(x) => Some(x.to_string()),
            _ => None,
        }).collect(),
        _ => Vec::new(),
    }
}

impl Kga for Bus {
    fn ready(&mut self) -> bool {
        let Some(c) = self.conn() else { return false };
        let r = c.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "NameHasOwner", &(DEST,));
        match r {
            Ok(m) => m.body().deserialize::<bool>().unwrap_or(false),
            Err(_) => {
                self.conn = None;
                false
            }
        }
    }

    fn get(&mut self, component: &str, action: &str) -> Option<Vec<i64>> {
        let ids = vec![component, action, "", ""];
        let msg = self.call("shortcutKeys", &(ids,))?;
        let sig = msg.body().signature().to_string();
        let items = body_array(&msg)?;
        if sig == "ai" {
            return Some(items.first().and_then(first_int).filter(|n| *n != 0).into_iter().collect());
        }
        Some(items.iter().filter_map(first_int).filter(|n| *n != 0).collect())
    }

    fn register(&mut self, ids: &[&str]) -> bool {
        self.call("doRegister", &(ids.to_vec(),)).is_some()
    }

    fn set(&mut self, ids: &[&str], keys: &[i32]) -> bool {
        self.call("setShortcut", &(ids.to_vec(), keys.to_vec(), 6u32)).is_some()
    }

    fn set_foreign(&mut self, ids: &[&str], keys: &[i32]) -> bool {
        self.call("setForeignShortcut", &(ids.to_vec(), keys.to_vec())).is_some()
    }

    fn who(&mut self, qt: i32) -> Option<Vec<Who>> {
        let msg = self.call("getGlobalShortcutsByKey", &(qt,))?;
        let items = body_array(&msg)?;
        let mut out = Vec::new();
        for it in &items {
            let s = strings(it);
            if s.len() >= 6 {
                out.push((s[2].clone(), s[3].clone(), s[0].clone(), s[1].clone()));
            }
        }
        Some(out)
    }

    fn invoke(&mut self, component: &str, action: &str) -> bool {
        let path = format!("/component/{}", dbus_path(component));
        let Some(c) = self.conn() else { return false };
        let msg = zbus::Message::method_call(path.as_str(), "invokeShortcut")
            .and_then(|b| b.destination(DEST))
            .and_then(|b| b.interface("org.kde.kglobalaccel.Component"))
            .and_then(|b| b.with_flags(zbus::message::Flags::NoReplyExpected))
            .and_then(|b| b.build(&(action,)));
        match msg {
            Ok(m) => c.send(&m).is_ok(),
            Err(_) => false,
        }
    }

    fn block(&mut self, on: bool) -> bool {
        self.call("blockGlobalShortcuts", &(on,)).is_some()
    }
}
