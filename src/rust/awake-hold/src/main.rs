use std::process::exit;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zbus::blocking::connection::Builder;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

const APP: &str = "KwickOS Keep Awake";
const TIMEOUT: Duration = Duration::from_millis(3000);

struct Opts {
    until: i64,
    watch: i64,
    display: bool,
    reason: String,
}

#[allow(dead_code)]
struct Held {
    names: Vec<&'static str>,
    session: Option<Connection>,
    system: Option<Connection>,
    fd: Option<OwnedFd>,
}

fn arg<'a>(argv: &'a [String], name: &str, default: &'a str) -> &'a str {
    match argv.iter().position(|a| a == name) {
        Some(i) if i + 1 < argv.len() => &argv[i + 1],
        _ => default,
    }
}

fn py_int(s: &str) -> Option<i64> {
    let t = s.trim_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c));
    let (neg, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let b = digits.as_bytes();
    if b.is_empty() || b[0] == b'_' || b[b.len() - 1] == b'_' || digits.contains("__") {
        return None;
    }
    let mut v: i64 = 0;
    for &c in b {
        if c == b'_' {
            continue;
        }
        if !c.is_ascii_digit() {
            return None;
        }
        v = v.checked_mul(10)?.checked_add((c - b'0') as i64)?;
    }
    Some(if neg { -v } else { v })
}

fn int_arg(argv: &[String], name: &str) -> i64 {
    let v = arg(argv, name, "0");
    if v.is_empty() {
        return 0;
    }
    match py_int(v) {
        Some(n) => n,
        None => {
            eprintln!("ValueError: invalid literal for int() with base 10: '{}'", v);
            exit(1)
        }
    }
}

fn parse(argv: &[String]) -> Opts {
    Opts {
        until: int_arg(argv, "--until"),
        watch: int_arg(argv, "--pid"),
        display: arg(argv, "--display", "yes") == "yes",
        reason: arg(argv, "--reason", "Keep Awake is on").to_string(),
    }
}

fn connect(builder: zbus::Result<Builder<'static>>) -> Option<Connection> {
    builder.ok()?.method_timeout(TIMEOUT).build().ok()
}

macro_rules! call {
    ($conn:expr, $name:expr, $path:expr, $iface:expr, $method:expr, $body:expr) => {
        $conn.call_method(Some($name), $path, Some($iface), $method, $body).ok()
    };
}

fn hold(o: &Opts) -> Held {
    let mut held = Held { names: Vec::new(), session: None, system: None, fd: None };
    let reason = o.reason.as_str();
    if let Some(bus) = connect(Builder::session()) {
        let flags: u32 = 4 | if o.display { 8 } else { 0 };
        if call!(bus, "org.gnome.SessionManager", "/org/gnome/SessionManager", "org.gnome.SessionManager", "Inhibit", &("kwick-awake", 0u32, reason, flags)).is_some() {
            held.names.push("gnome-session");
        } else {
            if o.display && call!(bus, "org.freedesktop.ScreenSaver", "/ScreenSaver", "org.freedesktop.ScreenSaver", "Inhibit", &(APP, reason)).is_some() {
                held.names.push("screensaver");
            }
            if call!(bus, "org.freedesktop.PowerManagement.Inhibit", "/org/freedesktop/PowerManagement/Inhibit", "org.freedesktop.PowerManagement.Inhibit", "Inhibit", &(APP, reason)).is_some() {
                held.names.push("powermanagement");
            }
        }
        held.session = Some(bus);
    }
    if let Some(sys) = connect(Builder::system()) {
        if let Some(r) = call!(sys, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "Inhibit", &("idle", APP, reason, "block")) {
            if let Ok(fd) = r.body().deserialize::<OwnedFd>() {
                held.fd = Some(fd);
            }
            held.names.push("logind");
        }
        held.system = Some(sys);
    }
    held
}

fn alive(pid: i64) -> bool {
    let Ok(p) = libc::pid_t::try_from(pid) else { return false };
    if unsafe { libc::kill(p, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

extern "C" fn quit(_: libc::c_int) {
    unsafe { libc::_exit(0) }
}

fn main() {
    let argv: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    let o = parse(&argv);
    unsafe {
        let h = quit as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, h);
        libc::signal(libc::SIGINT, h);
        libc::signal(libc::SIGHUP, h);
    }
    let held = hold(&o);
    loop {
        let t = now();
        if o.until != 0 && t >= o.until as f64 {
            break;
        }
        if o.watch != 0 && !alive(o.watch) {
            break;
        }
        let secs = if o.until != 0 { (o.until as f64 - t).min(5.0) } else { 5.0 };
        sleep(Duration::from_secs_f64(secs.max(0.0)));
    }
    drop(held);
    exit(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn args_and_defaults() {
        let o = parse(&v(&["awake-hold"]));
        assert_eq!((o.until, o.watch, o.display, o.reason.as_str()), (0, 0, true, "Keep Awake is on"));
        let o = parse(&v(&["awake-hold", "--until", "1700000000", "--display", "no", "--pid", "42", "--reason", "Running make"]));
        assert_eq!((o.until, o.watch, o.display, o.reason.as_str()), (1700000000, 42, false, "Running make"));
        let o = parse(&v(&["awake-hold", "--until", "", "--reason"]));
        assert_eq!((o.until, o.reason.as_str()), (0, "Keep Awake is on"));
    }

    #[test]
    fn python_int() {
        assert_eq!(py_int(" 12 "), Some(12));
        assert_eq!(py_int("+7"), Some(7));
        assert_eq!(py_int("-3"), Some(-3));
        assert_eq!(py_int("1_000"), Some(1000));
        assert_eq!(py_int("1__0"), None);
        assert_eq!(py_int("_1"), None);
        assert_eq!(py_int("abc"), None);
        assert_eq!(py_int(""), None);
    }

    #[test]
    fn liveness() {
        assert!(alive(std::process::id() as i64));
        assert!(!alive(0x3fff_fff0));
    }
}
