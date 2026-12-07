use gtk::gio;
use gtk::glib;

pub const SCRIPT: &str = include_str!("../data/passwords.js");
pub const WORLD: &str = "kwick-pw";

#[derive(Debug, Clone, PartialEq)]
pub struct Login {
    pub username: String,
    pub password: String,
    pub modified: i64,
}

pub fn parse_search(out: &str) -> Vec<Login> {
    let mut logins: Vec<Login> = Vec::new();
    let mut cur: Option<(Login, bool)> = None;
    let flush = |c: Option<(Login, bool)>, logins: &mut Vec<Login>| {
        if let Some((l, has_user)) = c {
            if has_user && !logins.iter().any(|x| x.username == l.username) {
                logins.push(l);
            }
        }
    };
    for line in out.lines() {
        if line.starts_with("[/") && line.ends_with(']') {
            flush(cur.take(), &mut logins);
            cur = Some((Login { username: String::new(), password: String::new(), modified: 0 }, false));
            continue;
        }
        let Some((l, has_user)) = cur.as_mut() else { continue };
        if let Some(v) = line.strip_prefix("attribute.username = ") {
            l.username = v.to_string();
            *has_user = true;
        } else if line == "attribute.username =" {
            *has_user = true;
        } else if let Some(v) = line.strip_prefix("modified = ") {
            l.modified = parse_time(v);
        }
    }
    flush(cur.take(), &mut logins);
    logins.sort_by_key(|l| std::cmp::Reverse(l.modified));
    logins
}

fn parse_time(s: &str) -> i64 {
    let s = s.trim();
    let (date, time) = match s.split_once(' ') {
        Some(x) => x,
        None => return 0,
    };
    let d: Vec<i64> = date.split('-').filter_map(|x| x.parse().ok()).collect();
    let t: Vec<i64> = time.split(':').filter_map(|x| x.parse().ok()).collect();
    if d.len() != 3 || t.len() != 3 {
        return 0;
    }
    let (y, m, day) = (d[0], d[1], d[2]);
    let a = (14 - m) / 12;
    let yy = y + 4800 - a;
    let mm = m + 12 * a - 3;
    let jdn = day + (153 * mm + 2) / 5 + 365 * yy + yy / 4 - yy / 100 + yy / 400 - 32045;
    (jdn - 2440588) * 86400 + t[0] * 3600 + t[1] * 60 + t[2]
}

pub fn attrs(origin: &str, username: Option<&str>) -> Vec<String> {
    let mut v = vec!["app".to_string(), "kwick-browser".to_string(), "origin".to_string(), origin.to_string()];
    if let Some(u) = username {
        v.push("username".into());
        v.push(u.to_string());
    }
    v
}

fn available() -> bool {
    glib::find_program_in_path("secret-tool").is_some()
}

async fn secrets_active() -> bool {
    if glib::find_program_in_path("dbus-send").is_some() {
        let argv = [
            "dbus-send",
            "--session",
            "--print-reply=literal",
            "--dest=org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.NameHasOwner",
            "string:org.freedesktop.secrets",
        ];
        let refs: Vec<&std::ffi::OsStr> = argv.iter().map(|s| std::ffi::OsStr::new(*s)).collect();
        if let Ok(p) = gio::Subprocess::newv(&refs, gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE) {
            if let Ok((Some(out), _)) = p.communicate_utf8_future(None).await {
                return p.is_successful() && out.contains("boolean true");
            }
        }
        return false;
    }
    if glib::find_program_in_path("gdbus").is_some() {
        let argv = [
            "gdbus",
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.NameHasOwner",
            "org.freedesktop.secrets",
        ];
        let refs: Vec<&std::ffi::OsStr> = argv.iter().map(|s| std::ffi::OsStr::new(*s)).collect();
        if let Ok(p) = gio::Subprocess::newv(&refs, gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE) {
            if let Ok((Some(out), _)) = p.communicate_utf8_future(None).await {
                return p.is_successful() && out.contains("true");
            }
        }
        return false;
    }
    false
}

pub async fn lookup(origin: String) -> Vec<Login> {
    if !available() || !secrets_active().await {
        return Vec::new();
    }
    let mut argv: Vec<String> = vec!["secret-tool".into(), "search".into(), "--all".into()];
    argv.extend(attrs(&origin, None));
    let refs: Vec<&std::ffi::OsStr> = argv.iter().map(|s| std::ffi::OsStr::new(s.as_str())).collect();
    let Ok(p) = gio::Subprocess::newv(&refs, gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_MERGE) else { return Vec::new() };
    let found = match p.communicate_utf8_future(None).await {
        Ok((out, _)) => parse_search(out.as_deref().unwrap_or_default()),
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for mut l in found.into_iter().take(8) {
        let mut argv: Vec<String> = vec!["secret-tool".into(), "lookup".into()];
        argv.extend(attrs(&origin, Some(&l.username)));
        let refs: Vec<&std::ffi::OsStr> = argv.iter().map(|s| std::ffi::OsStr::new(s.as_str())).collect();
        let Ok(p) = gio::Subprocess::newv(&refs, gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE) else { continue };
        if let Ok((Some(pw), _)) = p.communicate_utf8_future(None).await {
            let pw = pw.strip_suffix('\n').unwrap_or(&pw).to_string();
            if !pw.is_empty() {
                l.password = pw;
                out.push(l);
            }
        }
    }
    out
}

pub async fn store(origin: String, username: String, password: String) -> Result<(), String> {
    if !available() {
        return Err("secret-tool is not installed (package libsecret-tools)".into());
    }
    let label = if username.is_empty() { format!("K Browser: {}", crate::urlx::display_host(&origin)) } else { format!("K Browser: {} on {}", username, crate::urlx::display_host(&origin)) };
    let mut argv: Vec<String> = vec!["secret-tool".into(), "store".into(), format!("--label={label}")];
    argv.extend(attrs(&origin, Some(&username)));
    let refs: Vec<&std::ffi::OsStr> = argv.iter().map(|s| std::ffi::OsStr::new(s.as_str())).collect();
    let p = gio::Subprocess::newv(&refs, gio::SubprocessFlags::STDIN_PIPE | gio::SubprocessFlags::STDERR_PIPE).map_err(|e| e.to_string())?;
    let (_, err) = p.communicate_utf8_future(Some(password)).await.map_err(|e| e.to_string())?;
    if p.is_successful() {
        Ok(())
    } else {
        Err(err.map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).unwrap_or_else(|| "the keyring refused to store the password".into()))
    }
}

pub async fn remove(origin: String, username: String) -> bool {
    if !available() {
        return false;
    }
    let mut argv: Vec<String> = vec!["secret-tool".into(), "clear".into()];
    argv.extend(attrs(&origin, Some(&username)));
    let refs: Vec<&std::ffi::OsStr> = argv.iter().map(|s| std::ffi::OsStr::new(s.as_str())).collect();
    let Ok(p) = gio::Subprocess::newv(&refs, gio::SubprocessFlags::NONE) else { return false };
    p.wait_future().await.is_ok() && p.is_successful()
}

pub fn fill_script(username: &str, password: &str) -> String {
    format!("globalThis.__kbfill && globalThis.__kbfill({}, {});", serde_json::to_string(username).unwrap_or_default(), serde_json::to_string(password).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_secret_tool_output() {
        let out = "secret = hunter2\n[/org/freedesktop/secrets/collection/login/12]\nlabel = K Browser: ana on example.com\ncreated = 2026-01-02 03:04:05\nmodified = 2026-01-02 03:04:05\nschema = org.freedesktop.Secret.Generic\nattribute.app = kwick-browser\nattribute.origin = https://example.com\nattribute.username = ana\n[/org/freedesktop/secrets/collection/login/13]\nlabel = x\nmodified = 2026-03-01 00:00:00\nattribute.username = bob\n[/org/freedesktop/secrets/collection/login/14]\nlabel = no user attribute\n[/org/freedesktop/secrets/collection/login/15]\nattribute.username = ana\n";
        let l = parse_search(out);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].username, "bob");
        assert_eq!(l[1].username, "ana");
        assert_eq!(l[1].modified, 1767323045);
        assert!(l.iter().all(|x| x.password.is_empty()));
        assert!(parse_search("").is_empty());
    }

    #[test]
    fn builds_attributes_and_fill_script() {
        assert_eq!(attrs("https://a.b", Some("u")), vec!["app", "kwick-browser", "origin", "https://a.b", "username", "u"]);
        assert_eq!(fill_script("a\"b", "p</script>"), "globalThis.__kbfill && globalThis.__kbfill(\"a\\\"b\", \"p</script>\");");
    }
}
