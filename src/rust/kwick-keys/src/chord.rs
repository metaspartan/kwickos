use crate::py::{norm, plain, strip};
use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

pub const MODS: [&str; 4] = ["Meta", "Ctrl", "Alt", "Shift"];
pub const CTRL: u8 = 2;
pub const ALT: u8 = 4;
pub const SHIFT: u8 = 8;
pub const MOD_BITS: [u32; 4] = [0x10000000, 0x04000000, 0x08000000, 0x02000000];
pub const HASH: u16 = u16::MAX;
#[cfg(test)]
pub const EACH_DIGITS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
pub const EACH_ARROWS: [&str; 4] = ["Left", "Right", "Up", "Down"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Char,
    Fn,
    Edit,
    Symbol,
    Media,
}

pub struct KeyDef {
    pub name: String,
    pub qt: u32,
    pub xkb: String,
    pub kind: Kind,
    pub mac: String,
    pub pc: String,
}

pub struct Keys {
    pub defs: Vec<KeyDef>,
    pub aliases: HashMap<String, u16>,
    pub by_name: HashMap<String, u16>,
    pub by_qt: HashMap<u32, u16>,
}

fn build() -> Keys {
    let mut k = Keys { defs: Vec::new(), aliases: HashMap::new(), by_name: HashMap::new(), by_qt: HashMap::new() };
    let mut add = |name: &str, qt: u32, xkb: &str, kind: Kind, aliases: &[&str], mac: Option<&str>, pc: Option<&str>| {
        let idx = k.defs.len() as u16;
        k.defs.push(KeyDef {
            name: name.to_string(),
            qt,
            xkb: xkb.to_string(),
            kind,
            mac: mac.unwrap_or(name).to_string(),
            pc: pc.unwrap_or(name).to_string(),
        });
        k.by_name.insert(name.to_string(), idx);
        k.by_qt.insert(qt, idx);
        for a in [name, xkb].iter().chain(aliases.iter()) {
            k.aliases.insert(norm(a), idx);
        }
    };
    for c in 'A'..='Z' {
        let s = c.to_string();
        add(&s, c as u32, &s.to_lowercase(), Kind::Char, &[], None, None);
    }
    for c in '0'..='9' {
        let s = c.to_string();
        add(&s, c as u32, &s, Kind::Char, &[], None, None);
    }
    for n in 1..25u32 {
        let s = format!("F{n}");
        add(&s, 0x01000030 + n - 1, &s, Kind::Fn, &[], None, None);
    }
    use Kind::*;
    add("Space", 0x20, "space", Char, &["␣"], None, None);
    add("Return", 0x01000004, "Return", Edit, &["enter", "↩", "⏎", "ret"], Some("↩"), Some("Enter"));
    add("Esc", 0x01000000, "Escape", Edit, &["escape", "⎋"], None, None);
    add("Tab", 0x01000001, "Tab", Edit, &["⇥"], Some("⇥"), None);
    add("Backspace", 0x01000003, "BackSpace", Edit, &["⌫", "bksp"], Some("⌫"), None);
    add("Ins", 0x01000006, "Insert", Edit, &["insert"], None, None);
    add("Del", 0x01000007, "Delete", Edit, &["delete", "⌦"], Some("⌦"), None);
    add("Print", 0x01000009, "Print", Fn, &["printscreen", "prtsc", "prtscr", "sysrq"], None, Some("PrtSc"));
    add("Home", 0x01000010, "Home", Edit, &["↖"], Some("↖"), None);
    add("End", 0x01000011, "End", Edit, &["↘"], Some("↘"), None);
    add("Left", 0x01000012, "Left", Edit, &["←"], Some("←"), Some("←"));
    add("Up", 0x01000013, "Up", Edit, &["↑"], Some("↑"), Some("↑"));
    add("Right", 0x01000014, "Right", Edit, &["→"], Some("→"), Some("→"));
    add("Down", 0x01000015, "Down", Edit, &["↓"], Some("↓"), Some("↓"));
    add("PgUp", 0x01000016, "Page_Up", Edit, &["pageup", "prior", "⇞"], Some("⇞"), None);
    add("PgDown", 0x01000017, "Page_Down", Edit, &["pagedown", "pgdn", "next", "⇟"], Some("⇟"), Some("PgDn"));
    add("/", 0x2f, "slash", Symbol, &["slash"], None, None);
    add(",", 0x2c, "comma", Symbol, &["comma"], None, None);
    add(".", 0x2e, "period", Symbol, &["period", "dot"], None, None);
    add(";", 0x3b, "semicolon", Symbol, &["semicolon"], None, None);
    add("'", 0x27, "apostrophe", Symbol, &["apostrophe", "quote"], None, None);
    add("[", 0x5b, "bracketleft", Symbol, &["bracketleft"], None, None);
    add("]", 0x5d, "bracketright", Symbol, &["bracketright"], None, None);
    add("\\", 0x5c, "backslash", Symbol, &["backslash"], None, None);
    add("-", 0x2d, "minus", Symbol, &["minus"], None, None);
    add("=", 0x3d, "equal", Symbol, &["equal", "equals"], None, None);
    add("`", 0x60, "grave", Symbol, &["grave", "backtick"], None, None);
    add("VolumeUp", 0x01000072, "XF86AudioRaiseVolume", Media, &["volumeup"], Some("Volume Up"), Some("Volume Up"));
    add("VolumeDown", 0x01000070, "XF86AudioLowerVolume", Media, &["volumedown"], Some("Volume Down"), Some("Volume Down"));
    add("VolumeMute", 0x01000071, "XF86AudioMute", Media, &["volumemute", "mute"], Some("Mute"), Some("Mute"));
    add("MediaPlay", 0x01000080, "XF86AudioPlay", Media, &["mediaplay", "play"], Some("Play"), Some("Play"));
    add("MediaNext", 0x01000083, "XF86AudioNext", Media, &["medianext"], Some("Next Track"), Some("Next Track"));
    add("MediaPrevious", 0x01000082, "XF86AudioPrev", Media, &["mediaprevious", "mediaprev"], Some("Previous Track"), Some("Previous Track"));
    add("BrightnessUp", 0x010000b2, "XF86MonBrightnessUp", Media, &["monitorbrightnessup", "brightnessup"], Some("Brightness Up"), Some("Brightness Up"));
    add("BrightnessDown", 0x010000b3, "XF86MonBrightnessDown", Media, &["monitorbrightnessdown", "brightnessdown"], Some("Brightness Down"), Some("Brightness Down"));
    add("ScreenSaver", 0x010000ba, "XF86ScreenSaver", Media, &["screensaver"], Some("Screensaver"), Some("Screensaver"));
    k
}

pub fn keys() -> &'static Keys {
    static K: OnceLock<Keys> = OnceLock::new();
    K.get_or_init(build)
}

pub fn alias(low: &str) -> Option<u16> {
    keys().aliases.get(low).copied()
}

pub fn key_index(name: &str) -> Option<u16> {
    keys().by_name.get(name).copied()
}

pub fn mod_alias(low: &str) -> Option<usize> {
    Some(match low {
        "meta" | "super" | "win" | "windows" | "cmd" | "command" | "⌘" | "mod4" | "logo" | "hyper" => 0,
        "ctrl" | "control" | "ctl" | "primary" | "⌃" => 1,
        "alt" | "option" | "opt" | "mod1" | "⌥" => 2,
        "shift" | "⇧" => 3,
        _ => return None,
    })
}

fn gnome_mod_alias(low: &str) -> Option<usize> {
    Some(match low {
        "super" | "mod4" | "hyper" | "meta" => 0,
        "control" | "primary" | "ctrl" | "ctl" => 1,
        "alt" | "mod1" => 2,
        "shift" => 3,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Chord {
    pub mods: u8,
    pub key: u16,
}

#[derive(Debug, Clone)]
pub struct ChordError(pub String);

impl ChordError {
    pub fn new(msg: &str) -> Self {
        ChordError(plain(msg).chars().take(300).collect())
    }
}

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn mods_mask(list: &[usize]) -> u8 {
    list.iter().fold(0u8, |m, i| m | (1 << i))
}

impl Chord {
    pub fn new(mods: u8, key: u16) -> Chord {
        Chord { mods, key }
    }

    pub fn key_name(&self) -> &'static str {
        if self.key == HASH { "#" } else { &keys().defs[self.key as usize].name }
    }

    pub fn def(&self) -> &'static KeyDef {
        &keys().defs[self.key as usize]
    }

    pub fn mod_names(&self) -> Vec<&'static str> {
        (0..4).filter(|i| self.mods & (1 << i) != 0).map(|i| MODS[i]).collect()
    }

    pub fn expand(&self, value: &str) -> Chord {
        if self.key == HASH {
            match key_index(value) {
                Some(k) => Chord::new(self.mods, k),
                None => *self,
            }
        } else {
            *self
        }
    }

    pub fn expand_opt(&self, value: Option<&str>) -> Chord {
        match value {
            Some(v) => self.expand(v),
            None => *self,
        }
    }

    pub fn qt(&self) -> u32 {
        let mut n = self.def().qt;
        for i in 0..4 {
            if self.mods & (1 << i) != 0 {
                n |= MOD_BITS[i];
            }
        }
        n
    }

    pub fn hypr(&self) -> (String, String) {
        let k = self.def();
        let name = if k.kind == Kind::Char { k.name.clone() } else { k.xkb.clone() };
        let names = ["SUPER", "CTRL", "ALT", "SHIFT"];
        let mods: Vec<&str> = (0..4).filter(|i| self.mods & (1 << i) != 0).map(|i| names[i]).collect();
        (mods.join(" "), name)
    }

    pub fn sway(&self) -> String {
        let names = ["Mod4", "Ctrl", "Mod1", "Shift"];
        let mut parts: Vec<&str> = (0..4).filter(|i| self.mods & (1 << i) != 0).map(|i| names[i]).collect();
        parts.push(&self.def().xkb);
        parts.join("+")
    }

    pub fn gnome(&self) -> String {
        let names = ["<Super>", "<Control>", "<Alt>", "<Shift>"];
        let mut s: String = (0..4).filter(|i| self.mods & (1 << i) != 0).map(|i| names[i]).collect();
        s.push_str(&self.def().xkb);
        s
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut parts = self.mod_names();
        parts.push(self.key_name());
        f.write_str(&parts.join("+"))
    }
}

pub fn split_tokens(text: &str) -> Result<Vec<String>, ChordError> {
    let s = strip(text);
    if s.is_empty() {
        return Err(ChordError::new("the shortcut is empty"));
    }
    if s.ends_with('+') && s.chars().count() > 1 {
        return Err(ChordError::new("a shortcut can't end with +; name the key instead"));
    }
    let tokens: Vec<String> = s.split('+').map(|t| strip(t).to_string()).collect();
    if tokens.iter().any(|t| t.is_empty()) {
        return Err(ChordError::new(&format!("'{text}' has an empty part")));
    }
    Ok(tokens)
}

fn reserved(mods: u8, key: u16) -> Option<&'static str> {
    if mods != CTRL | ALT || key == HASH {
        return None;
    }
    let name = keys().defs[key as usize].name.as_str();
    if name == "Backspace" {
        return Some("Ctrl+Alt+Backspace is reserved for stopping the display server");
    }
    if let Some(n) = name.strip_prefix('F') {
        if let Ok(v) = n.parse::<u32>() {
            if (1..=12).contains(&v) && n == v.to_string() {
                return Some("Ctrl+Alt+F1 to F12 are reserved for switching to text consoles");
            }
        }
    }
    None
}

pub fn parse(text: &str, each: Option<&[String]>) -> Result<Chord, ChordError> {
    let each = each.filter(|e| !e.is_empty());
    let tokens = split_tokens(text)?;
    let mut mods: Vec<usize> = Vec::new();
    let mut ks: Vec<u16> = Vec::new();
    for t in &tokens {
        let low = norm(t);
        if let Some(m) = mod_alias(&low) {
            if mods.contains(&m) {
                return Err(ChordError::new(&format!("{} appears twice in '{}'", MODS[m], text)));
            }
            mods.push(m);
        } else if t == "#" {
            ks.push(HASH);
        } else if let Some(k) = alias(&low) {
            ks.push(k);
        } else {
            return Err(ChordError::new(&format!("unknown key '{t}'")));
        }
    }
    if ks.is_empty() {
        return Err(ChordError::new(&format!("'{text}' has no key, only modifiers")));
    }
    let name = |k: u16| if k == HASH { "#".to_string() } else { keys().defs[k as usize].name.clone() };
    if ks.len() > 1 {
        let list: Vec<String> = ks.iter().map(|k| name(*k)).collect();
        return Err(ChordError::new(&format!("'{}' has more than one key ({})", text, list.join(", "))));
    }
    let mut k = ks[0];
    if let Some(each) = each {
        if k != HASH && each.iter().any(|e| *e == name(k)) {
            k = HASH;
        } else if k != HASH {
            return Err(ChordError::new(&format!(
                "this shortcut works on a set of keys ({}); use # in place of the key, as in Meta+#",
                each.join(", ")
            )));
        }
    } else if k == HASH {
        return Err(ChordError::new("# stands for a set of keys and only fits numbered or arrow shortcuts"));
    }
    let chord = Chord::new(mods_mask(&mods), k);
    let kind = if k == HASH { Kind::Char } else { keys().defs[k as usize].kind };
    if chord.mods == 0 && !matches!(kind, Kind::Fn | Kind::Media) {
        return Err(ChordError::new(&format!("'{text}' needs a modifier (Ctrl, Alt, Shift or Super) so it doesn't block typing")));
    }
    if chord.mods == SHIFT && matches!(kind, Kind::Char | Kind::Symbol | Kind::Edit) {
        return Err(ChordError::new("Shift on its own only changes what you type; add Ctrl, Alt or Super"));
    }
    if chord.mods & SHIFT != 0 && kind == Kind::Symbol {
        return Err(ChordError::new(&format!("Shift with {} gives a different character on other keyboard layouts; pick another key", name(k))));
    }
    if let Some(msg) = reserved(chord.mods, k) {
        return Err(ChordError::new(msg));
    }
    Ok(chord)
}

pub fn parse_loose(text: &str) -> Option<Chord> {
    if let Ok(c) = parse(text, None) {
        return Some(c);
    }
    let tokens = split_tokens(text).ok()?;
    let mut mods: Vec<usize> = Vec::new();
    let mut rest: Vec<u16> = Vec::new();
    for t in &tokens {
        let low = norm(t);
        match mod_alias(&low) {
            Some(m) if !mods.contains(&m) => mods.push(m),
            _ => match alias(&low) {
                Some(k) => rest.push(k),
                None => return None,
            },
        }
    }
    if rest.len() == 1 { Some(Chord::new(mods_mask(&mods), rest[0])) } else { None }
}

pub fn parse_gnome(accel: &str) -> Option<Chord> {
    let mut mods: Vec<usize> = Vec::new();
    let mut s = strip(accel);
    while s.starts_with('<') {
        let end = s.find('>')?;
        let m = gnome_mod_alias(&s[1..end].to_lowercase())?;
        if !mods.contains(&m) {
            mods.push(m);
        }
        s = &s[end + 1..];
    }
    let k = alias(&norm(s))?;
    Some(Chord::new(mods_mask(&mods), k))
}

pub fn caps(chord: &Chord, layout: &str, each_label: Option<&str>) -> Vec<String> {
    let (order, names): ([usize; 4], [&str; 4]) = match layout {
        "macos" => ([1, 2, 3, 0], ["⌘", "⌃", "⌥", "⇧"]),
        "windows" => ([0, 1, 2, 3], ["Win", "Ctrl", "Alt", "Shift"]),
        _ => ([0, 1, 2, 3], ["Super", "Ctrl", "Alt", "Shift"]),
    };
    let mut out: Vec<String> = order.iter().filter(|i| chord.mods & (1 << **i) != 0).map(|i| names[*i].to_string()).collect();
    if chord.key == HASH {
        out.push(match each_label {
            Some(l) if !l.is_empty() => l.to_string(),
            _ => "#".to_string(),
        });
    } else {
        let d = chord.def();
        out.push(if layout == "macos" { d.mac.clone() } else { d.pc.clone() });
    }
    out
}

pub fn caps_text(chord: &Chord, layout: &str, each_label: Option<&str>) -> String {
    caps(chord, layout, each_label).join(if layout == "macos" { " " } else { "+" })
}

pub fn qt_names(ints: &[i64]) -> Vec<String> {
    let all: i64 = MOD_BITS.iter().map(|b| *b as i64).sum();
    let mut out = Vec::new();
    for n in ints {
        let mods = (0..4).filter(|i| n & MOD_BITS[*i] as i64 != 0).fold(0u8, |m, i| m | (1 << i));
        let base = n & !all;
        if base < 0 || base > u32::MAX as i64 {
            continue;
        }
        if let Some(k) = keys().by_qt.get(&(base as u32)) {
            out.push(Chord::new(mods, *k).to_string());
        }
    }
    out
}
