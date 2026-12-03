#![allow(dead_code)]

use crate::common::*;
use std::collections::{HashMap, HashSet};

pub const SESSION_PROCS: &[&str] = &[
    "kwin_wayland", "kwin_wayland_wrapper", "kwin_x11", "ksmserver", "kded6", "kded5", "kaccess", "kglobalacceld",
    "plasmashell", "krunner", "ksplashqml", "xembedsniproxy", "gmenudbusmenuproxy", "kactivitymanagerd",
    "polkit-kde-authentication-agent-1", "org_kde_powerdevil", "kwalletd6", "kwalletd5", "baloorunner", "baloo_file",
    "xdg-desktop-portal", "xdg-desktop-portal-kde", "xdg-desktop-portal-gnome", "xdg-desktop-portal-gtk",
    "xdg-desktop-portal-wlr", "xdg-desktop-portal-hyprland", "xdg-document-portal", "xdg-permission-store",
    "Xwayland", "Xorg", "gnome-shell", "gnome-session-binary", "gnome-session-service", "mutter-x11-frames", "gjs",
    "sway", "Hyprland", "hyprland", "waybar", "swaybg", "swayidle", "swaylock", "mako", "fuzzel", "wofi", "wvkbd-mobintl",
    "ibus-daemon", "ibus-ui-gtk3", "ibus-extension-gtk3", "fcitx5", "kdeconnectd", "DiscoverNotifier", "kalendarac",
    "startplasma-wayland", "startplasma-x11", "plasma_session", "dbus-daemon", "pipewire", "wireplumber", "pipewire-pulse",
    "xwaylandvideobridge", "kwin_killer_helper", "drkonqi", "kwick-force-quit", "sddm", "sddm-helper", "systemd",
];
pub const SESSION_PREFIXES: &[&str] = &["gsd-", "evolution-", "at-spi", "xdg-desktop-portal"];

pub fn session_name(n: &str) -> bool {
    SESSION_PROCS.contains(&n) || SESSION_PREFIXES.iter().any(|p| n.starts_with(p))
}

pub fn session_component(comm: &str, base: &str, argv: &[String]) -> bool {
    if session_name(comm) || session_name(base) {
        return true;
    }
    let a = argv.get(1..argv.len().min(3)).unwrap_or(&[]);
    a.iter().any(|x| x.contains("/usr/lib/kwick/agents/")) || a.iter().any(|x| x.ends_with("/keys/overlay.qml"))
}

pub fn detect_session() -> String {
    if env_get("HYPRLAND_INSTANCE_SIGNATURE").map_or(false, |v| !v.is_empty()) {
        return "hyprland".into();
    }
    if env_get("SWAYSOCK").map_or(false, |v| !v.is_empty()) {
        return "sway".into();
    }
    let de = lower(&env_get("XDG_CURRENT_DESKTOP").unwrap_or_default());
    for s in ["kde", "gnome", "hyprland", "sway"] {
        if de.contains(s) {
            return s.into();
        }
    }
    if de.contains("plasma") { "kde" } else { "other" }.into()
}

pub fn data_dirs() -> Vec<String> {
    let dh = data_home();
    let mut dirs = vec![dh.clone()];
    let x = env_or("XDG_DATA_DIRS", "/usr/local/share:/usr/share");
    dirs.extend(x.split(':').filter(|d| !d.is_empty()).map(String::from));
    dirs.push(join(&join(&join(&dh, "flatpak"), "exports"), "share"));
    dirs.push("/var/lib/flatpak/exports/share".into());
    let mut out: Vec<String> = Vec::new();
    for d in dirs {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub exec: Option<String>,
    pub wmclass: Option<String>,
    pub hidden: bool,
}

pub fn parse_desktop(path: &str) -> Option<Entry> {
    let text = read_strict(path)?;
    let mut group = "";
    let mut kv: HashMap<&str, &str> = HashMap::new();
    for line in splitlines(&text) {
        let line = strip(line);
        if line.starts_with('[') {
            group = line;
            continue;
        }
        if group != "[Desktop Entry]" {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = strip(k);
        if ["Type", "Name", "Icon", "Exec", "TryExec", "StartupWMClass", "NoDisplay", "Hidden"].contains(&k) {
            kv.insert(k, strip(v));
        }
    }
    if kv.get("Type") != Some(&"Application") {
        return None;
    }
    let name = kv.get("Name")?;
    Some(Entry {
        id: String::new(),
        name: name.to_string(),
        icon: kv.get("Icon").map(|s| s.to_string()),
        exec: kv.get("Exec").map(|s| s.to_string()),
        wmclass: kv.get("StartupWMClass").map(|s| s.to_string()),
        hidden: kv.get("NoDisplay") == Some(&"true") || kv.get("Hidden") == Some(&"true"),
    })
}

pub fn exec_name(line: &str) -> String {
    let mut parts: Vec<&str> = split_ws(strip(line));
    while !parts.is_empty() && (parts[0] == "env" || parts[0].contains('=')) {
        parts.remove(0);
    }
    if parts.is_empty() {
        return String::new();
    }
    if basename(parts[0]) == "flatpak" {
        for p in &parts {
            if let Some(c) = p.strip_prefix("--command=") {
                return basename(c).to_string();
            }
        }
        return parts[1..].iter().find(|p| !p.starts_with('-') && **p != "run" && p.contains('.')).map(|s| s.to_string()).unwrap_or_default();
    }
    basename(parts[0].trim_matches('"')).to_string()
}

pub struct Walked {
    pub root: String,
    pub dirs: Vec<String>,
    pub files: Vec<String>,
}

pub fn walk(top: &str) -> Vec<Walked> {
    let mut out = Vec::new();
    let mut stack = vec![top.to_string()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for e in rd.flatten() {
            let name = os_lossy(&e.file_name());
            let is_dir = match e.file_type() {
                Ok(t) if t.is_dir() => true,
                Ok(t) if t.is_symlink() => std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false),
                _ => false,
            };
            if is_dir {
                dirs.push(name);
            } else {
                files.push(name);
            }
        }
        for d in dirs.iter().rev() {
            let p = join(&dir, d);
            let link = std::fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(false);
            if !link {
                stack.push(p);
            }
        }
        out.push(Walked { root: dir, dirs, files });
    }
    out
}

pub struct Apps {
    pub entries: Vec<Entry>,
    by_key: HashMap<String, ((u8, u8), usize)>,
}

impl Apps {
    pub fn empty() -> Apps {
        Apps { entries: Vec::new(), by_key: HashMap::new() }
    }

    pub fn load() -> Apps {
        let mut a = Apps::empty();
        for d in data_dirs().iter().rev() {
            let base = join(d, "applications");
            for w in walk(&base) {
                for f in &w.files {
                    if !f.ends_with(".desktop") {
                        continue;
                    }
                    let path = join(&w.root, f);
                    let rel = if path.len() > base.len() && path.starts_with(&base) {
                        path[base.len()..].trim_start_matches('/').to_string()
                    } else {
                        f.clone()
                    };
                    let did = rel[..rel.len() - 8].replace('/', "-");
                    let Some(mut e) = parse_desktop(&path) else { continue };
                    e.id = did.clone();
                    a.insert(e);
                }
            }
        }
        a
    }

    pub fn insert(&mut self, e: Entry) {
        let did = e.id.clone();
        let wm = e.wmclass.clone().filter(|s| !s.is_empty());
        let exe = exec_name(e.exec.as_deref().unwrap_or(""));
        let idx = self.entries.len();
        let hidden = e.hidden;
        self.entries.push(e);
        self.add(&did, idx, 0, hidden);
        if let Some(w) = wm {
            self.add(&w, idx, 1, hidden);
        }
        if !exe.is_empty() {
            self.add(&exe, idx, 2, hidden);
        }
        let tail = did.rsplit('.').next().unwrap_or(&did).to_string();
        if tail != did {
            self.add(&tail, idx, 3, hidden);
        }
    }

    fn add(&mut self, key: &str, idx: usize, rank: u8, hidden: bool) {
        let key = lower(key);
        let score = (rank, hidden as u8);
        match self.by_key.get(&key) {
            Some((cur, _)) if score > *cur => {}
            _ => {
                self.by_key.insert(key, (score, idx));
            }
        }
    }

    pub fn find(&self, keys: &[&str]) -> Option<&Entry> {
        self.find_idx(keys).map(|i| &self.entries[i])
    }

    pub fn find_idx(&self, keys: &[&str]) -> Option<usize> {
        let mut best: Option<((u8, u8), usize)> = None;
        for k in keys {
            if k.is_empty() {
                continue;
            }
            let mut cands = vec![*k];
            if let Some(s) = k.strip_suffix(".desktop") {
                cands.push(s);
            }
            for c in cands {
                if c.is_empty() {
                    continue;
                }
                if let Some(hit) = self.by_key.get(&lower(c)) {
                    if best.map_or(true, |b| hit.0 < b.0) {
                        best = Some(*hit);
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
}

pub fn icon_theme() -> String {
    for path in [join(&config_dir(), "kdeglobals"), "/etc/xdg/kdeglobals".to_string()] {
        let text = read_strict(&path).unwrap_or_default();
        let mut group = "";
        for line in splitlines(&text) {
            let line = strip(line);
            if line.starts_with('[') {
                group = line;
            } else if group == "[Icons]" && line.starts_with("Theme=") {
                return strip(line.split_once('=').unwrap().1).to_string();
            }
        }
    }
    if detect_session() == "gnome" {
        let r = run(&["gsettings".into(), "get".into(), "org.gnome.desktop.interface".into(), "icon-theme".into()], 2.0, false);
        let v = strip(&r.stdout).trim_matches('\'').to_string();
        if r.code == 0 && !v.is_empty() {
            return v;
        }
    }
    String::new()
}

pub struct Icons {
    pub roots: Vec<String>,
    pub themes: Vec<String>,
    cache: HashMap<String, Vec<(i64, String, HashSet<String>)>>,
}

fn first_number(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let i = b.iter().position(|c| c.is_ascii_digit())?;
    let j = b[i..].iter().position(|c| !c.is_ascii_digit()).map_or(b.len(), |n| i + n);
    Some(s[i..j].parse::<i64>().unwrap_or(i64::MAX / 2))
}

fn is_file(p: &str) -> bool {
    std::fs::metadata(p).map(|m| m.is_file()).unwrap_or(false)
}

fn is_dir(p: &str) -> bool {
    std::fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

impl Icons {
    pub fn new() -> Icons {
        let mut roots = vec![join(&home(), ".icons")];
        roots.extend(data_dirs().iter().map(|d| join(d, "icons")));
        let mut i = Icons { roots, themes: Vec::new(), cache: HashMap::new() };
        i.add_theme(&icon_theme(), 0);
        for t in ["breeze", "Papirus", "Adwaita", "hicolor"] {
            i.add_theme(t, 0);
        }
        i
    }

    fn add_theme(&mut self, name: &str, depth: u32) {
        if name.is_empty() || self.themes.iter().any(|t| t == name) || depth > 6 {
            return;
        }
        let dirs: Vec<String> = self.roots.iter().map(|r| join(r, name)).filter(|p| is_dir(p)).collect();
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

    fn candidates(&mut self, theme: &str) -> &Vec<(i64, String, HashSet<String>)> {
        if !self.cache.contains_key(theme) {
            let mut found = Vec::new();
            for r in &self.roots {
                let base = join(r, theme);
                if !is_dir(&base) {
                    continue;
                }
                for w in walk(&base) {
                    let rel = if w.root == base { ".".to_string() } else { w.root[base.len()..].trim_start_matches('/').to_string() };
                    let segs: Vec<&str> = rel.split('/').collect();
                    if !segs.contains(&"apps") && !segs.contains(&"places") {
                        continue;
                    }
                    let mut size = if rel.contains("scalable") { 1000 } else { first_number(&rel).unwrap_or(0) };
                    if rel.contains('@') {
                        size -= 1;
                    }
                    found.push((size, w.root, w.files.into_iter().collect::<HashSet<String>>()));
                }
            }
            found.sort_by_key(|x| if x.0 < 1000 { -x.0 } else { -2000 });
            self.cache.insert(theme.to_string(), found);
        }
        &self.cache[theme]
    }

    pub fn find(&mut self, name: &str) -> String {
        if name.is_empty() {
            return String::new();
        }
        if name.starts_with('/') {
            return if is_file(name) { name.to_string() } else { String::new() };
        }
        let themes = self.themes.clone();
        for theme in themes {
            for (size, sub, files) in self.candidates(&theme).iter() {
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
            let p = join("/usr/share/pixmaps", &format!("{}{}", name, ext));
            if is_file(&p) {
                return p;
            }
        }
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_names() {
        assert_eq!(exec_name("dolphin %u"), "dolphin");
        assert_eq!(exec_name("env FOO=1 /usr/bin/firefox-esr %u"), "firefox-esr");
        assert_eq!(exec_name("/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=obsidian md.obsidian.Obsidian"), "obsidian");
        assert_eq!(exec_name("/usr/bin/flatpak run --branch=stable org.gnome.Calculator"), "org.gnome.Calculator");
        assert_eq!(exec_name(""), "");
        assert_eq!(exec_name("\"/opt/My App/app\" %U"), "My");
    }

    #[test]
    fn session_components() {
        assert!(session_component("plasmashell", "x", &[]));
        assert!(session_component("x", "gsd-color", &[]));
        assert!(session_component("python3", "python3", &["python3".into(), "/usr/lib/kwick/agents/a.py".into()]));
        assert!(session_component("qml", "qml6", &["qml6".into(), "-a".into(), "/usr/share/kwick/keys/overlay.qml".into()]));
        assert!(!session_component("vlc", "vlc", &["vlc".into(), "a".into(), "b".into(), "/usr/lib/kwick/agents/x".into()]));
    }

    #[test]
    fn apps_rank_keys() {
        let mut a = Apps::empty();
        a.insert(Entry { id: "org.kde.dolphin".into(), name: "Dolphin".into(), exec: Some("dolphin %u".into()), ..Default::default() });
        a.insert(Entry { id: "dolphin".into(), name: "Hidden".into(), hidden: true, ..Default::default() });
        a.insert(Entry { id: "vlc".into(), name: "VLC".into(), wmclass: Some("vlc-x".into()), ..Default::default() });
        assert_eq!(a.find(&["dolphin"]).unwrap().name, "Hidden");
        assert_eq!(a.find(&["org.kde.dolphin.desktop"]).unwrap().name, "Dolphin");
        assert_eq!(a.find(&["VLC-X", "nothing"]).unwrap().name, "VLC");
        assert!(a.find(&["", "nope"]).is_none());
    }
}
