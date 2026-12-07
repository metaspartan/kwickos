use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

use crate::devices::read_trim;
use crate::json::{arr, str_arr, Obj};
use crate::report::{self, Env, Issue, Report};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Radio {
    pub iface: String,
    pub phy: String,
    pub driver: String,
    pub module: String,
    pub bus: String,
    pub rfkill_soft: bool,
    pub rfkill_hard: bool,
    pub nm_state: String,
    pub nm_reason: u32,
    pub connection: String,
    pub firmware_version: String,
    pub power_save: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Regdom {
    pub country: String,
    pub self_managed: Vec<String>,
    pub suggested: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NmDev {
    pub device: String,
    pub kind: String,
    pub state: String,
    pub reason: u32,
    pub firmware: String,
    pub uuid: String,
}

pub struct Wifi {
    pub radios: Vec<Radio>,
    pub regdom: Regdom,
    pub hard_blocked: bool,
    pub radio_off: bool,
    pub powersave_off: BTreeSet<String>,
    pub last_reason: u32,
    pub issues: Vec<Issue>,
}

fn link_name(p: &Path) -> String {
    fs::read_link(p).ok().and_then(|t| t.file_name().map(|s| s.to_string_lossy().to_string())).unwrap_or_default()
}

fn flag(p: &Path) -> bool {
    read_trim(p) == "1"
}

fn bus_of(dev: &Path) -> String {
    let sub = link_name(&dev.join("subsystem"));
    match sub.as_str() {
        "pci" | "usb" | "sdio" => sub,
        "" => String::new(),
        _ => {
            let parent = fs::canonicalize(dev).ok().and_then(|p| p.parent().map(|x| x.to_path_buf()));
            match parent {
                Some(p) if link_name(&p.join("subsystem")) == "usb" => "usb".into(),
                _ => sub,
            }
        }
    }
}

pub fn radios(root: &Path) -> Vec<Radio> {
    let mut out = Vec::new();
    let mut names: Vec<String> = fs::read_dir(root.join("sys/class/net")).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
    names.sort();
    for n in names {
        let base = root.join("sys/class/net").join(&n);
        let phy = link_name(&base.join("phy80211"));
        if phy.is_empty() && !base.join("wireless").is_dir() {
            continue;
        }
        let dev = base.join("device");
        let driver = link_name(&dev.join("driver"));
        let module = link_name(&dev.join("driver/module"));
        let mut r = Radio { iface: n.clone(), phy: phy.clone(), module: if module.is_empty() { driver.clone() } else { module }, driver, bus: bus_of(&dev), ..Default::default() };
        if !phy.is_empty() {
            let pdir = root.join("sys/class/ieee80211").join(&phy);
            if let Ok(rd) = fs::read_dir(&pdir) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with("rfkill") {
                        r.rfkill_soft |= flag(&e.path().join("soft"));
                        r.rfkill_hard |= flag(&e.path().join("hard"));
                    }
                }
            }
        }
        out.push(r);
    }
    out
}

pub fn wlan_hard_blocked(root: &Path) -> bool {
    let Ok(rd) = fs::read_dir(root.join("sys/class/rfkill")) else { return false };
    rd.flatten().any(|e| read_trim(&e.path().join("type")) == "wlan" && flag(&e.path().join("hard")))
}

fn unescape(v: &str) -> String {
    let mut o = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                o.push(n);
            }
        } else {
            o.push(c);
        }
    }
    o
}

fn lead_num(v: &str) -> u32 {
    v.trim().split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn paren(v: &str) -> String {
    match (v.find('('), v.rfind(')')) {
        (Some(a), Some(b)) if b > a => v[a + 1..b].to_string(),
        _ => v.trim().to_string(),
    }
}

pub fn parse_nmcli(text: &str) -> Vec<NmDev> {
    let mut out: Vec<NmDev> = Vec::new();
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let v = unescape(v);
        if k == "GENERAL.DEVICE" {
            out.push(NmDev { device: v, ..Default::default() });
            continue;
        }
        let Some(d) = out.last_mut() else { continue };
        match k {
            "GENERAL.TYPE" => d.kind = v,
            "GENERAL.STATE" => d.state = paren(&v),
            "GENERAL.REASON" => d.reason = lead_num(&v),
            "GENERAL.FIRMWARE-VERSION" => d.firmware = v,
            "GENERAL.CON-UUID" => d.uuid = v,
            _ => {}
        }
    }
    out
}

pub fn parse_reg(text: &str) -> Regdom {
    let mut r = Regdom::default();
    let mut section = String::new();
    for line in text.lines() {
        let l = line.trim_end();
        if l.is_empty() || l.starts_with('\t') || l.starts_with(' ') {
            continue;
        }
        if let Some(rest) = l.strip_prefix("country ") {
            let cc: String = rest.chars().take_while(|c| *c != ':').collect();
            if section == "global" && r.country.is_empty() {
                r.country = cc;
            } else if section.contains("self-managed") {
                r.self_managed.push(cc);
            }
            continue;
        }
        section = l.to_string();
    }
    r
}

pub fn parse_power_save(text: &str) -> Option<bool> {
    let v = text.lines().find_map(|l| l.trim().strip_prefix("Power save:"))?.trim().to_string();
    match v.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn section_name(l: &str) -> Option<&str> {
    let l = l.trim();
    l.strip_prefix('[').and_then(|x| x.strip_suffix(']'))
}

pub fn powersave_off_for(off: &BTreeSet<String>, driver: &str) -> bool {
    if off.contains(&format!("!{}", driver)) {
        return false;
    }
    off.contains(driver) || off.contains("*")
}

pub fn powersave_off_drivers(root: &Path) -> BTreeSet<String> {
    let mut files: Vec<(String, std::path::PathBuf)> = Vec::new();
    for d in ["usr/lib/NetworkManager/conf.d", "run/NetworkManager/conf.d", "etc/NetworkManager/conf.d"] {
        if let Ok(rd) = fs::read_dir(root.join(d)) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.ends_with(".conf") {
                    files.retain(|(k, _)| *k != n);
                    files.push((n, e.path()));
                }
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut off = BTreeSet::new();
    for (_, p) in files {
        let text = fs::read_to_string(&p).unwrap_or_default();
        let mut in_conn = false;
        let mut has_match = false;
        let mut drivers: Vec<String> = Vec::new();
        let mut ps = String::new();
        let flush = |has_match: &mut bool, drivers: &mut Vec<String>, ps: &mut String, off: &mut BTreeSet<String>| {
            if ps == "2" {
                if !*has_match {
                    off.insert("*".to_string());
                } else {
                    for d in drivers.iter() {
                        off.remove(&format!("!{}", d));
                        off.insert(d.clone());
                    }
                }
            } else if !ps.is_empty() {
                if !*has_match {
                    off.remove("*");
                } else {
                    for d in drivers.iter() {
                        off.remove(d);
                        if off.contains("*") {
                            off.insert(format!("!{}", d));
                        }
                    }
                }
            }
            *has_match = false;
            drivers.clear();
            ps.clear();
        };
        for line in text.lines() {
            if let Some(s) = section_name(line) {
                flush(&mut has_match, &mut drivers, &mut ps, &mut off);
                in_conn = s.starts_with("connection");
                continue;
            }
            if !in_conn {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            match k.trim() {
                "match-device" => {
                    has_match = true;
                    for spec in v.split([',', ';']) {
                        if let Some(d) = spec.trim().strip_prefix("driver:") {
                            drivers.push(d.split('/').next().unwrap_or(d).to_string());
                        }
                    }
                }
                "wifi.powersave" => ps = v.trim().to_string(),
                _ => {}
            }
        }
        flush(&mut has_match, &mut drivers, &mut ps, &mut off);
    }
    off
}

pub fn reason_text(code: u32) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match code {
        7 | 8 | 10 => ("wrong-password", "The network rejected the password", "Forget the network, then join it again with the right password"),
        9 => ("bad-settings", "The Wi-Fi security settings were rejected", "Forget the network, then join it again"),
        11 => ("auth-timeout", "The Wi-Fi login timed out", "Check the password and move closer to the router"),
        5 | 15 | 16 | 17 => ("no-dhcp", "Joined the network, but it gave no IP address", "Restart the router, or set a manual address under Details"),
        53 => ("out-of-range", "The network is out of range", "Move closer to the router"),
        35 => ("firmware", "The Wi-Fi firmware is missing", "Install the missing firmware, then restart"),
        36 => ("removed", "The Wi-Fi device disappeared: its driver stopped", "Restart the computer"),
        _ => return None,
    })
}

fn find_tool<'a>(paths: &[&'a str]) -> Option<&'a str> {
    paths.iter().copied().find(|p| Path::new(p).exists())
}

fn output(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

fn nm_text(env: &Env, name: &str, args: &[&str]) -> String {
    if let Some(d) = &env.nm_dir {
        return fs::read_to_string(d.join(name)).unwrap_or_default();
    }
    if !env.live {
        return String::new();
    }
    match find_tool(&["/usr/bin/nmcli", "/bin/nmcli"]) {
        Some(n) => output(n, args),
        None => String::new(),
    }
}

fn iw_text(env: &Env, args: &[&str], name: &str) -> String {
    if let Some(d) = &env.iw_dir {
        return fs::read_to_string(d.join(name)).unwrap_or_default();
    }
    if !env.live {
        return String::new();
    }
    match find_tool(&["/usr/sbin/iw", "/sbin/iw", "/usr/bin/iw"]) {
        Some(iw) => output(iw, args),
        None => String::new(),
    }
}

pub fn suggested_country(root: &Path) -> String {
    let mut zone = String::new();
    let lt = root.join("etc/localtime");
    if let Ok(t) = fs::read_link(&lt) {
        let s = t.to_string_lossy().to_string();
        if let Some(i) = s.find("/zoneinfo/") {
            zone = s[i + 10..].trim_start_matches("posix/").trim_start_matches("right/").to_string();
        }
    }
    if zone.is_empty() {
        zone = read_trim(&root.join("etc/timezone"));
    }
    if zone.is_empty() {
        return String::new();
    }
    for f in ["usr/share/zoneinfo/zone.tab", "usr/share/zoneinfo/zone1970.tab"] {
        let text = fs::read_to_string(root.join(f)).unwrap_or_default();
        for l in text.lines() {
            if l.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = l.split('\t').collect();
            if cols.len() >= 3 && cols[2] == zone {
                let cc: String = cols[0].chars().take(2).collect();
                if cc.len() == 2 && cc.chars().all(|c| c.is_ascii_uppercase()) {
                    return cc;
                }
            }
        }
    }
    String::new()
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

pub fn build(env: &Env, report: &Report, last_reason: u32) -> Wifi {
    let root = env.root.as_path();
    let mut radios = radios(root);
    let nm = parse_nmcli(&nm_text(env, "devices", &["-t", "-f", "GENERAL.DEVICE,GENERAL.TYPE,GENERAL.STATE,GENERAL.REASON,GENERAL.FIRMWARE-VERSION,GENERAL.CON-UUID", "device", "show"]));
    let radio_off = nm_text(env, "radio", &["-t", "-f", "WIFI", "radio"]).trim() == "disabled";
    for r in radios.iter_mut() {
        if let Some(d) = nm.iter().find(|d| d.device == r.iface) {
            r.nm_state = d.state.clone();
            r.nm_reason = d.reason;
            r.connection = d.uuid.clone();
            r.firmware_version = d.firmware.clone();
        }
        r.power_save = parse_power_save(&iw_text(env, &["dev", &r.iface, "get", "power_save"], &format!("{}.power_save", r.iface)));
    }
    let mut regdom = parse_reg(&iw_text(env, &["reg", "get"], "reg"));
    regdom.suggested = suggested_country(root);
    let hard_blocked = wlan_hard_blocked(root) || radios.iter().any(|r| r.rfkill_hard);
    let powersave_off = powersave_off_drivers(root);
    let mut w = Wifi { radios, regdom, hard_blocked, radio_off, powersave_off, last_reason, issues: Vec::new() };
    w.issues = issues(&w, report);
    w
}

fn wireless_device(report: &Report, slot: &str) -> bool {
    report.unbound.iter().any(|d| d.slot == slot && ((d.bus == "pci" && d.class >> 8 == 0x0280) || (d.bus == "usb" && d.class == 0xff)))
}

pub fn issues(w: &Wifi, r: &Report) -> Vec<Issue> {
    let mut out: Vec<Issue> = Vec::new();
    for i in &r.issues {
        let wireless_fw = i.id.strip_prefix("firmware:").map(|p| r.missing.iter().any(|m| m.package == Some(p) && report::wireless(p, &m.file))).unwrap_or(false);
        let wireless_drv = i.id.strip_prefix("driver:").and_then(|x| x.split_once(':')).map(|(_, slot)| wireless_device(r, slot)).unwrap_or(false);
        if wireless_fw || wireless_drv {
            let mut x = i.clone();
            if x.command == "sudo kwick-hwcheck install" {
                x.command = "pkexec kwick-hwcheck install".into();
            }
            out.push(x);
        }
    }
    let nvram = |m: &&report::Missing| m.driver == "brcmfmac" && !m.present && m.file.starts_with("brcm/") && m.file.contains("-sdio") && m.file.ends_with(".txt");
    if let Some(generic) = r.missing.iter().filter(nvram).find(|m| generic_nvram(&m.file).is_none()) {
        let board = r.missing.iter().filter(nvram).find(|m| generic_nvram(&m.file).as_deref() == Some(generic.file.as_str()));
        let want = board.unwrap_or(generic).file.as_str();
        out.push(Issue {
            id: "wifi:nvram".into(),
            severity: "warning",
            text: format!("The Broadcom Wi-Fi needs a settings file (NVRAM) for this board that no package includes: {}", want),
            fix: format!("Copy {} from the maker's Windows driver or another Linux image into /usr/lib/firmware/brcm/, then restart", want.rsplit('/').next().unwrap_or(want)),
            command: String::new(),
        });
    }
    if w.radios.is_empty() {
        if out.is_empty() && !r.issues.iter().any(|i| i.id.starts_with("driver:")) {
            out.push(Issue { id: "wifi:none".into(), severity: "info", text: "No Wi-Fi device was found".into(), fix: "A USB Wi-Fi adapter works if this computer has none".into(), command: String::new() });
        }
        return out;
    }
    if w.hard_blocked {
        out.push(Issue {
            id: "wifi:rfkill-hard".into(),
            severity: "warning",
            text: "Wi-Fi is turned off by a hardware switch or the airplane-mode key".into(),
            fix: "Flip the Wi-Fi switch or press the airplane-mode key (often Fn with an antenna icon)".into(),
            command: String::new(),
        });
    } else if w.radio_off {
        out.push(Issue { id: "wifi:off".into(), severity: "info", text: "Wi-Fi is turned off".into(), fix: "Turn Wi-Fi on".into(), command: "nmcli radio wifi on".into() });
    } else if w.radios.iter().any(|x| x.rfkill_soft) {
        out.push(Issue { id: "wifi:rfkill-soft".into(), severity: "warning", text: "Wi-Fi is turned off (airplane mode)".into(), fix: "Turn Wi-Fi on".into(), command: "nmcli radio wifi on".into() });
    }
    for x in &w.radios {
        let who = if x.driver.is_empty() { x.iface.clone() } else { format!("{} ({})", x.iface, x.driver) };
        match x.nm_state.as_str() {
            "unmanaged" => out.push(Issue {
                id: format!("wifi:unmanaged:{}", x.iface),
                severity: "warning",
                text: format!("NetworkManager is not managing {}", who),
                fix: "Let NetworkManager manage it".into(),
                command: format!("nmcli device set {} managed yes", shell_quote(&x.iface)),
            }),
            "unavailable" if !w.hard_blocked && !w.radio_off && !x.rfkill_soft => out.push(Issue {
                id: format!("wifi:unavailable:{}", x.iface),
                severity: "warning",
                text: format!("{} is not ready: the driver or its firmware did not finish starting", who),
                fix: "Restart the computer; if it stays, install the firmware the hardware check lists".into(),
                command: String::new(),
            }),
            _ => {}
        }
        if x.power_save == Some(true) && powersave_off_for(&w.powersave_off, &x.driver) {
            let (fix, command) = if x.connection.is_empty() {
                ("Reconnect to the network so the power-saving fix applies".to_string(), String::new())
            } else {
                let u = shell_quote(&x.connection);
                ("Turn off Wi-Fi power saving for this network".to_string(), format!("nmcli connection modify uuid {} 802-11-wireless.powersave 2 && nmcli connection up uuid {}", u, u))
            };
            out.push(Issue {
                id: format!("wifi:powersave:{}", x.iface),
                severity: "warning",
                text: format!("Power saving is on for {}, which makes this chip drop connections", who),
                fix,
                command,
            });
        }
    }
    let code = if w.last_reason != 0 { w.last_reason } else { w.radios.iter().map(|x| x.nm_reason).find(|c| reason_text(*c).is_some()).unwrap_or(0) };
    if let Some((id, text, fix)) = reason_text(code) {
        let command = if id == "firmware" { "pkexec kwick-hwcheck install".to_string() } else { String::new() };
        out.push(Issue { id: format!("wifi:reason:{}", id), severity: "warning", text: text.into(), fix: fix.into(), command });
    }
    let g = &w.regdom;
    if (g.country.is_empty() || g.country == "00") && g.self_managed.iter().all(|c| c == "00") && !g.suggested.is_empty() {
        out.push(Issue {
            id: "wifi:regdom".into(),
            severity: "info",
            text: "The Wi-Fi region is not set, so some channels stay passive or off".into(),
            fix: format!("Set it to {} from the time zone", g.suggested),
            command: "pkexec /usr/lib/kwick/wifi-regdom".into(),
        });
    }
    out
}

pub fn generic_nvram(file: &str) -> Option<String> {
    let (dir, base) = match file.rfind('/') {
        Some(i) => (&file[..=i], &file[i + 1..]),
        None => ("", file),
    };
    let stem = base.strip_suffix(".txt")?;
    let first = stem.find('.')?;
    Some(format!("{}{}.txt", dir, &stem[..first]))
}

pub fn to_json(w: &Wifi) -> String {
    let radios = arr(w
        .radios
        .iter()
        .map(|x| {
            Obj::new()
                .str("iface", &x.iface)
                .str("phy", &x.phy)
                .str("driver", &x.driver)
                .str("module", &x.module)
                .str("bus", &x.bus)
                .bool("rfkill_soft", x.rfkill_soft)
                .bool("rfkill_hard", x.rfkill_hard)
                .str("state", &x.nm_state)
                .num("reason", x.nm_reason as i64)
                .str("connection", &x.connection)
                .str("firmware_version", &x.firmware_version)
                .opt_bool("power_save", x.power_save)
                .bool("power_save_fix", powersave_off_for(&w.powersave_off, &x.driver))
                .build()
        })
        .collect());
    let issues = arr(w
        .issues
        .iter()
        .map(|i| Obj::new().str("id", &i.id).str("severity", i.severity).str("text", &i.text).str("fix", &i.fix).str("command", &i.command).build())
        .collect());
    let warnings = w.issues.iter().filter(|i| i.severity == "warning").count();
    let reason = reason_text(w.last_reason);
    Obj::new()
        .num("version", 1)
        .bool("ok", warnings == 0)
        .raw("radios", radios)
        .raw(
            "regdom",
            Obj::new().str("country", &w.regdom.country).raw("self_managed", str_arr(&w.regdom.self_managed)).str("suggested", &w.regdom.suggested).build(),
        )
        .bool("hard_blocked", w.hard_blocked)
        .bool("radio_off", w.radio_off)
        .num("last_reason", w.last_reason as i64)
        .opt_str("last_reason_id", reason.map(|r| r.0))
        .raw("issues", issues)
        .build()
}

pub fn summary(w: &Wifi) -> String {
    let mut o = String::from("KwickOS Wi-Fi check\n\n");
    if w.radios.is_empty() {
        o.push_str("No Wi-Fi interface\n");
    }
    for x in &w.radios {
        let ps = match x.power_save {
            Some(true) => "on",
            Some(false) => "off",
            None => "unknown",
        };
        o.push_str(&format!(
            "{:<12} driver {}, {}, power saving {}{}\n",
            x.iface,
            if x.driver.is_empty() { "none" } else { x.driver.as_str() },
            if x.nm_state.is_empty() { "state unknown" } else { x.nm_state.as_str() },
            ps,
            if x.firmware_version.is_empty() { String::new() } else { format!(", firmware {}", x.firmware_version) }
        ));
    }
    let g = &w.regdom;
    o.push_str(&format!(
        "{:<12} {}{}\n",
        "Region",
        if g.country.is_empty() { "unknown" } else { g.country.as_str() },
        if g.self_managed.is_empty() { String::new() } else { format!(" (devices: {})", g.self_managed.join(", ")) }
    ));
    if !w.issues.is_empty() {
        o.push('\n');
        for i in &w.issues {
            o.push_str(&format!("{} {}\n", if i.severity == "warning" { "!" } else { "-" }, i.text));
            if !i.fix.is_empty() {
                if i.command.is_empty() {
                    o.push_str(&format!("  fix: {}\n", i.fix));
                } else {
                    o.push_str(&format!("  fix: {} ({})\n", i.fix, i.command));
                }
            }
        }
    }
    o
}
