use crate::util::{basename, env_nonempty, home, isdir, isfile, join, jn, read_strict, splitlines, strip, walk, which};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{channel, Receiver};

const SESSION_PROCS: &[&str] = &[
    "kwin_wayland", "kwin_wayland_wrapper", "kwin_x11", "ksmserver", "kded6", "kded5", "kaccess", "kglobalacceld", "plasmashell", "krunner",
    "ksplashqml", "xembedsniproxy", "gmenudbusmenuproxy", "kactivitymanagerd", "polkit-kde-authentication-agent-1", "org_kde_powerdevil",
    "kwalletd6", "kwalletd5", "baloorunner", "baloo_file", "xdg-desktop-portal", "xdg-desktop-portal-kde", "xdg-desktop-portal-gnome",
    "xdg-desktop-portal-gtk", "xdg-desktop-portal-wlr", "xdg-desktop-portal-hyprland", "xdg-document-portal", "xdg-permission-store",
    "Xwayland", "Xorg", "gnome-shell", "gnome-session-binary", "gnome-session-service", "mutter-x11-frames", "gjs", "sway", "Hyprland",
    "hyprland", "waybar", "swaybg", "swayidle", "swaylock", "mako", "fuzzel", "wofi", "wvkbd-mobintl", "ibus-daemon", "ibus-ui-gtk3",
    "ibus-extension-gtk3", "fcitx5", "kdeconnectd", "DiscoverNotifier", "kalendarac", "startplasma-wayland", "startplasma-x11",
    "plasma_session", "dbus-daemon", "pipewire", "wireplumber", "pipewire-pulse", "xwaylandvideobridge", "kwin_killer_helper", "drkonqi",
    "kwick-force-quit", "sddm", "sddm-helper", "systemd",
];
const SESSION_PREFIXES: &[&str] = &["gsd-", "evolution-", "at-spi", "xdg-desktop-portal"];
pub const FALLBACK_SESSION: &[&str] = &[
    "systemd", "plasmashell", "kwin_wayland", "kwin_x11", "ksmserver", "Xwayland", "Xorg", "gnome-shell", "sddm", "dbus-daemon", "dbus-broker",
    "pipewire", "wireplumber", "sway", "Hyprland", "gdm", "gdm3", "login", "agetty", "systemd-logind", "polkitd", "kded6", "kwalletd6",
    "startplasma-wayland", "plasma_session",
];

pub fn fallback_session(comm: &str, base: &str) -> bool {
    FALLBACK_SESSION.contains(&comm) || FALLBACK_SESSION.contains(&base)
}

pub fn session_component(comm: &str, base: &str, argv: &[String]) -> bool {
    for n in [comm, base] {
        if SESSION_PROCS.contains(&n) || SESSION_PREFIXES.iter().any(|p| n.starts_with(p)) {
            return true;
        }
    }
    let tail = argv.iter().skip(1).take(2);
    tail.clone().any(|a| a.contains("/usr/lib/kwick/agents/")) || tail.into_iter().any(|a| a.ends_with("/keys/overlay.qml"))
}

struct Env {
    home: String,
    config: String,
    data_home: String,
}

fn env() -> Env {
    let home = home();
    let config = env_nonempty("XDG_CONFIG_HOME").unwrap_or_else(|| join(&home, ".config"));
    let data_home = env_nonempty("XDG_DATA_HOME").unwrap_or_else(|| jn(&[&home, ".local", "share"]));
    Env { home, config, data_home }
}

fn data_dirs(e: &Env) -> Vec<String> {
    let mut dirs = vec![e.data_home.clone()];
    let x = env_nonempty("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(x.split(':').filter(|d| !d.is_empty()).map(|d| d.to_string()));
    dirs.push(jn(&[&e.data_home, "flatpak", "exports", "share"]));
    dirs.push("/var/lib/flatpak/exports/share".into());
    let mut out: Vec<String> = Vec::new();
    for d in dirs {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub no_display: bool,
}

pub struct Apps {
    pub entries: Vec<Entry>,
    by_key: HashMap<String, ((u8, u8), usize)>,
}

fn parse_desktop(path: &str) -> Option<HashMap<String, String>> {
    let text = read_strict(path)?;
    let mut e: HashMap<String, String> = HashMap::new();
    let mut group = String::new();
    for line in splitlines(&text) {
        let line = strip(line);
        if line.starts_with('[') {
            group = line.to_string();
            continue;
        }
        if group != "[Desktop Entry]" {
            continue;
        }
        let (k, v) = match line.split_once('=') {
            Some(x) => x,
            None => continue,
        };
        let k = strip(k);
        if ["Type", "Name", "Icon", "Exec", "TryExec", "StartupWMClass", "NoDisplay", "Hidden"].contains(&k) {
            e.insert(k.to_string(), strip(v).to_string());
        }
    }
    if e.get("Type").map(|s| s.as_str()) != Some("Application") || !e.contains_key("Name") {
        return None;
    }
    Some(e)
}

pub fn exec_name(line: &str) -> String {
    let mut parts: Vec<&str> = crate::util::split(line).collect();
    while !parts.is_empty() && (parts[0] == "env" || parts[0].contains('=')) {
        parts.remove(0);
    }
    if parts.is_empty() {
        return String::new();
    }
    if basename(parts[0]) == "flatpak" {
        for p in &parts {
            if p.starts_with("--command=") {
                return basename(p.split_once('=').unwrap().1).to_string();
            }
        }
        return parts[1..].iter().find(|p| !p.starts_with('-') && **p != "run" && p.contains('.')).map(|p| p.to_string()).unwrap_or_default();
    }
    basename(parts[0].trim_matches('"')).to_string()
}

impl Apps {
    fn new(e: &Env) -> Apps {
        let mut a = Apps { entries: Vec::new(), by_key: HashMap::new() };
        for d in data_dirs(e).iter().rev() {
            let base = join(d, "applications");
            let mut found: Vec<(String, String)> = Vec::new();
            walk(&base, &mut |w| {
                for f in &w.files {
                    if !f.ends_with(".desktop") {
                        continue;
                    }
                    let rel = if w.rel == "." { f.clone() } else { format!("{}/{}", w.rel, f) };
                    found.push((join(&w.sub, f), rel));
                }
            });
            for (path, rel) in found {
                let did = rel[..rel.len() - 8].replace('/', "-");
                let m = match parse_desktop(&path) {
                    Some(m) => m,
                    None => continue,
                };
                let hidden = m.get("NoDisplay").map(|s| s == "true").unwrap_or(false) || m.get("Hidden").map(|s| s == "true").unwrap_or(false);
                let idx = a.entries.len();
                a.entries.push(Entry {
                    id: did.clone(),
                    name: m.get("Name").cloned().unwrap_or_default(),
                    icon: m.get("Icon").cloned().unwrap_or_default(),
                    no_display: m.get("NoDisplay").map(|s| s == "true").unwrap_or(false),
                });
                a.add(&did, idx, 0, hidden);
                if let Some(w) = m.get("StartupWMClass").filter(|s| !s.is_empty()) {
                    a.add(w, idx, 1, hidden);
                }
                let exe = exec_name(m.get("Exec").map(|s| s.as_str()).unwrap_or(""));
                if !exe.is_empty() {
                    a.add(&exe, idx, 2, hidden);
                }
                let tail = did.rsplit('.').next().unwrap_or(&did).to_string();
                if tail != did {
                    a.add(&tail, idx, 3, hidden);
                }
            }
        }
        a
    }

    fn add(&mut self, key: &str, idx: usize, rank: u8, hidden: bool) {
        let key = key.to_lowercase();
        let score = (rank, hidden as u8);
        match self.by_key.get(&key) {
            Some(cur) if score > cur.0 => {}
            _ => {
                self.by_key.insert(key, (score, idx));
            }
        }
    }

    pub fn find(&self, keys: &[&str]) -> Option<usize> {
        let mut best: Option<((u8, u8), usize)> = None;
        for k in keys {
            if k.is_empty() {
                continue;
            }
            let alt = k.strip_suffix(".desktop");
            for cand in [Some(*k), alt].into_iter().flatten() {
                if cand.is_empty() {
                    continue;
                }
                if let Some(hit) = self.by_key.get(&cand.to_lowercase()) {
                    if best.is_none_or(|b| hit.0 < b.0) {
                        best = Some(*hit);
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
}

fn detect_session() -> &'static str {
    if env_nonempty("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        return "hyprland";
    }
    if env_nonempty("SWAYSOCK").is_some() {
        return "sway";
    }
    let de = env_nonempty("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    for s in ["kde", "gnome", "hyprland", "sway"] {
        if de.contains(s) {
            return s;
        }
    }
    if de.contains("plasma") {
        "kde"
    } else {
        "other"
    }
}

fn run_timeout(argv: &[&str], secs: f64) -> Option<(i32, String)> {
    let exe = if argv[0].contains('/') { argv[0].to_string() } else { which(argv[0])? };
    let mut child = std::process::Command::new(exe)
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let out = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut s = Vec::new();
        if let Some(mut o) = out {
            let _ = std::io::Read::read_to_end(&mut o, &mut s);
        }
        s
    });
    let err = child.stderr.take();
    let ereader = std::thread::spawn(move || {
        let mut s = Vec::new();
        if let Some(mut o) = err {
            let _ = std::io::Read::read_to_end(&mut o, &mut s);
        }
    });
    let deadline = crate::util::monotonic() + secs;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {
                if crate::util::monotonic() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(_) => return None,
        }
    };
    let s = reader.join().unwrap_or_default();
    let _ = ereader.join();
    Some((status.code().unwrap_or(-1), String::from_utf8(s).ok()?))
}

pub fn run_capture(argv: &[&str], secs: f64) -> Option<(i32, String)> {
    run_timeout(argv, secs)
}

fn icon_theme(e: &Env) -> String {
    for path in [join(&e.config, "kdeglobals"), "/etc/xdg/kdeglobals".to_string()] {
        let mut group = String::new();
        for line in splitlines(&read_strict(&path).unwrap_or_default()) {
            let line = strip(line);
            if line.starts_with('[') {
                group = line.to_string();
            } else if group == "[Icons]" && line.starts_with("Theme=") {
                return strip(line.split_once('=').unwrap().1).to_string();
            }
        }
    }
    if detect_session() == "gnome" {
        if let Some((0, out)) = run_timeout(&["gsettings", "get", "org.gnome.desktop.interface", "icon-theme"], 2.0) {
            let v = strip(&out).trim_matches('\'');
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    String::new()
}

type Cand = (i64, String, HashSet<String>);

pub struct Icons {
    roots: Vec<String>,
    pub themes: Vec<String>,
    cache: HashMap<String, Arc<Vec<Cand>>>,
}


impl Icons {
    fn new(e: &Env) -> Icons {
        let mut roots = vec![join(&e.home, ".icons")];
        roots.extend(data_dirs(e).iter().map(|d| join(d, "icons")));
        let mut i = Icons { roots, themes: Vec::new(), cache: HashMap::new() };
        let t = icon_theme(e);
        i.add_theme(&t, 0);
        for t in ["breeze", "Papirus", "Adwaita", "hicolor"] {
            i.add_theme(t, 0);
        }
        i
    }

    fn add_theme(&mut self, name: &str, depth: usize) {
        if name.is_empty() || self.themes.iter().any(|t| t == name) || depth > 6 {
            return;
        }
        let dirs: Vec<String> = self.roots.iter().map(|r| join(r, name)).filter(|d| isdir(d)).collect();
        if dirs.is_empty() {
            return;
        }
        self.themes.push(name.to_string());
        for d in dirs {
            let text = read_strict(&join(&d, "index.theme")).unwrap_or_default();
            for line in splitlines(&text) {
                if let Some(v) = line.strip_prefix("Inherits=") {
                    for parent in v.split(',') {
                        self.add_theme(strip(parent), depth + 1);
                    }
                }
            }
        }
    }

    fn candidates(&mut self, theme: &str) -> Arc<Vec<Cand>> {
        if let Some(c) = self.cache.get(theme) {
            return c.clone();
        }
        let mut found: Vec<Cand> = Vec::new();
        for r in &self.roots {
            let base = join(r, theme);
            if !isdir(&base) {
                continue;
            }
            walk(&base, &mut |w| {
                let segs: Vec<&str> = w.rel.split('/').collect();
                if !segs.contains(&"apps") && !segs.contains(&"places") {
                    return;
                }
                let mut size: i64 = if w.rel.contains("scalable") {
                    1000
                } else {
                    let d: String = w.rel.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
                    d.parse().unwrap_or(0)
                };
                if w.rel.contains('@') {
                    size -= 1;
                }
                found.push((size, w.sub.clone(), w.files.into_iter().collect()));
            });
        }
        found.sort_by_key(|x| if x.0 < 1000 { -x.0 } else { -2000 });
        let rc = Arc::new(found);
        self.cache.insert(theme.to_string(), rc.clone());
        rc
    }

    pub fn find(&mut self, name: &str) -> String {
        if name.is_empty() {
            return String::new();
        }
        if name.starts_with('/') {
            return if isfile(name) { name.to_string() } else { String::new() };
        }
        let themes = self.themes.clone();
        for theme in themes {
            let c = self.candidates(&theme);
            for (size, sub, files) in c.iter() {
                if *size != 0 && *size < 32 && *size != 1000 {
                    continue;
                }
                for ext in [".svg", ".png"] {
                    let f = format!("{}{}", name, ext);
                    if files.contains(&f) {
                        return join(sub, &f);
                    }
                }
            }
        }
        for ext in [".svg", ".png", ".xpm"] {
            let p = format!("/usr/share/pixmaps/{}{}", name, ext);
            if isfile(&p) {
                return p;
            }
        }
        String::new()
    }
}

struct Loaded {
    fq: bool,
    apps: Option<Apps>,
    icons: Option<Icons>,
}


pub struct Names {
    pub started: bool,
    pub ready: bool,
    fq: bool,
    apps: Option<Apps>,
    icons: Option<Icons>,
    icon_cache: HashMap<String, Rc<str>>,
    rx: Option<Receiver<Loaded>>,
    force_quit: String,
}

fn load(force_quit: &str) -> Loaded {
    if !isfile(force_quit) {
        return Loaded { fq: false, apps: None, icons: None };
    }
    let e = env();
    let apps = Apps::new(&e);
    let icons = Icons::new(&e);
    Loaded { fq: true, apps: Some(apps), icons: Some(icons) }
}

impl Names {
    pub fn new(force_quit: &str) -> Names {
        Names {
            started: false,
            ready: false,
            fq: false,
            apps: None,
            icons: None,
            icon_cache: HashMap::new(),
            rx: None,
            force_quit: force_quit.to_string(),
        }
    }

    pub fn start(&mut self) {
        let (tx, rx) = channel();
        let fq = self.force_quit.clone();
        let spawned = std::thread::Builder::new().spawn(move || {
            let _ = tx.send(load(&fq));
        });
        if spawned.is_ok() {
            self.rx = Some(rx);
        } else {
            self.set(load(&self.force_quit.clone()));
        }
    }

    #[cfg(test)]
    pub fn load_now(&mut self) {
        let l = load(&self.force_quit.clone());
        self.set(l);
    }

    fn set(&mut self, l: Loaded) {
        self.fq = l.fq;
        self.apps = l.apps;
        self.icons = l.icons;
        self.ready = true;
    }

    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            if let Ok(l) = rx.try_recv() {
                self.rx = None;
                self.set(l);
            }
        }
    }

    pub fn session(&self, comm: &str, base: &str, argv: &[String]) -> bool {
        if self.fq {
            return session_component(comm, base, argv);
        }
        fallback_session(comm, base)
    }

    pub fn find(&self, base: &str, comm: &str) -> Option<usize> {
        self.apps.as_ref()?.find(&[base, comm])
    }

    pub fn entry(&self, i: usize) -> &Entry {
        &self.apps.as_ref().unwrap().entries[i]
    }

    pub fn icon(&mut self, name: &str) -> Rc<str> {
        if name.is_empty() || self.icons.is_none() {
            return Rc::from("");
        }
        if let Some(v) = self.icon_cache.get(name) {
            return v.clone();
        }
        let v: Rc<str> = Rc::from(self.icons.as_mut().unwrap().find(name));
        self.icon_cache.insert(name.to_string(), v.clone());
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{w, Tmp};

    #[test]
    fn exec_names() {
        assert_eq!(exec_name("env FOO=1 /usr/bin/firefox-esr %u"), "firefox-esr");
        assert_eq!(exec_name("/usr/bin/flatpak run --branch=stable --command=gimp-2.10 org.gimp.GIMP"), "gimp-2.10");
        assert_eq!(exec_name("flatpak run org.gnome.Calculator"), "org.gnome.Calculator");
        assert_eq!(exec_name("\"/opt/x y/app\""), "x");
        assert_eq!(exec_name(""), "");
    }

    #[test]
    fn session_rules() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(session_component("plasmashell", "plasmashell", &a(&[])));
        assert!(session_component("x", "gsd-color", &a(&[])));
        assert!(session_component("python3", "python3.13", &a(&["python3", "/usr/lib/kwick/agents/x.py"])));
        assert!(session_component("qml", "qml6", &a(&["qml6", "-a", "/usr/share/kwick/keys/overlay.qml"])));
        assert!(!session_component("firefox", "firefox", &a(&["firefox"])));
        assert!(fallback_session("agetty", "x"));
        assert!(!fallback_session("krunner", "krunner"));
    }

    #[test]
    fn apps_and_icons() {
        let t = Tmp::new();
        let share = t.p("share");
        w(&t.p("share/applications/firefox-esr.desktop"), "[Desktop Entry]\nType=Application\nName=Firefox\nIcon=firefox-esr\nExec=/usr/lib/firefox-esr/firefox-esr %u\nStartupWMClass=Firefox-esr\n[Desktop Action new]\nName=New Window\n");
        w(&t.p("share/applications/kde/org.kde.dolphin.desktop"), "[Desktop Entry]\nType=Application\nName=Dolphin\nIcon=system-file-manager\nExec=dolphin %u\n");
        w(&t.p("share/applications/hidden.desktop"), "[Desktop Entry]\nType=Application\nName=Helper\nExec=helper\nNoDisplay=true\n");
        w(&t.p("share/applications/notapp.desktop"), "[Desktop Entry]\nType=Link\nName=Link\n");
        w(&t.p("share/icons/hicolor/48x48/apps/firefox-esr.png"), "");
        w(&t.p("share/icons/hicolor/16x16/apps/tiny.png"), "");
        w(&t.p("share/icons/hicolor/scalable/apps/firefox-esr.svg"), "<svg/>");
        let e = Env { home: t.p("home"), config: t.p("config"), data_home: share.clone() };
        let a = Apps::new(&e);
        let f = a.find(&["firefox-esr", "firefox-esr"]).unwrap();
        assert_eq!(a.entries[f].name, "Firefox");
        assert_eq!(a.entries[a.find(&["dolphin", ""]).unwrap()].id, "kde-org.kde.dolphin");
        assert_eq!(a.entries[a.find(&["", "Firefox-ESR.desktop"]).unwrap()].name, "Firefox");
        assert!(a.entries[a.find(&["helper"]).unwrap()].no_display);
        assert!(a.find(&["notapp"]).is_none());
        let mut i = Icons::new(&e);
        assert!(i.themes.contains(&"hicolor".to_string()));
        assert_eq!(i.find("firefox-esr"), t.p("share/icons/hicolor/scalable/apps/firefox-esr.svg"));
        assert_eq!(i.find("tiny"), "");
        assert_eq!(i.find("missing-icon-kwick"), "");
    }
}
