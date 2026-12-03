use std::fs;
use std::path::Path;

pub const GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
pub const SHIM: &str = "605dab50-e046-4300-abb6-3dd810dd8b23";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SecureBoot {
    pub efi: bool,
    pub enabled: bool,
    pub setup_mode: bool,
    pub shim: bool,
    pub shim_validation: bool,
    pub lockdown: String,
    pub state: &'static str,
}

fn var(root: &Path, name: &str, guid: &str) -> Option<Vec<u8>> {
    let p = root.join("sys/firmware/efi/efivars").join(format!("{}-{}", name, guid));
    fs::read(p).ok()
}

fn flag(v: &Option<Vec<u8>>) -> Option<bool> {
    v.as_ref().and_then(|b| if b.len() >= 5 { Some(b[4] == 1) } else { None })
}

pub fn lockdown_mode(text: &str) -> String {
    text.split_whitespace()
        .find(|w| w.starts_with('[') && w.ends_with(']'))
        .map(|w| w.trim_matches(['[', ']']).to_string())
        .unwrap_or_default()
}

pub fn check(root: &Path) -> SecureBoot {
    let mut s = SecureBoot { efi: root.join("sys/firmware/efi").is_dir(), ..Default::default() };
    s.lockdown = lockdown_mode(&fs::read_to_string(root.join("sys/kernel/security/lockdown")).unwrap_or_default());
    if !s.efi {
        s.state = "legacy-bios";
        return s;
    }
    let sb = flag(&var(root, "SecureBoot", GLOBAL));
    s.setup_mode = flag(&var(root, "SetupMode", GLOBAL)).unwrap_or(false);
    s.enabled = sb.unwrap_or(false);
    s.shim = var(root, "MokListRT", SHIM).is_some() || var(root, "MokSBStateRT", SHIM).is_some() || var(root, "SbatLevelRT", SHIM).is_some();
    let mok_off = var(root, "MokSBStateRT", SHIM).map(|b| b.last().copied() == Some(1)).unwrap_or(false);
    s.shim_validation = s.shim && !mok_off;
    s.state = match (sb, s.setup_mode) {
        (None, _) if !root.join("sys/firmware/efi/efivars").is_dir() => "unknown",
        (None, _) => "unsupported",
        (Some(true), _) => "on",
        (Some(false), true) => "setup-mode",
        (Some(false), false) => "off",
    };
    s
}

pub fn guidance() -> &'static str {
    "KwickOS's kernel is not signed for Secure Boot yet. To start it, turn Secure Boot off once in the firmware settings: restart, press the setup key while the maker's logo shows (often F2, Del, F10, F12 or Esc; on many laptops F2), open the Security, Boot or Authentication tab, set Secure Boot to Disabled, then save and exit (often F10). Some PCs first need a supervisor password set before the option can be changed. Your files and other installed systems are not affected."
}
