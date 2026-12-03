use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub search_engine: String,
    pub search_suggestions: bool,
    pub homepage: String,
    pub restore_session: bool,
    pub vertical_tabs: bool,
    pub suspend_after_minutes: u32,
    pub max_web_processes: u32,
    pub content_blocking: bool,
    pub lists: Vec<String>,
    pub lists_updated: i64,
    pub blocking_exceptions: Vec<String>,
    pub save_passwords: bool,
    pub autofill: bool,
    pub hardware_video: bool,
    pub smooth_scrolling: bool,
    pub default_zoom: f64,
    pub do_not_track: bool,
    pub javascript: bool,
    pub agent_access: bool,
    pub ask_download_location: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            search_engine: "duckduckgo".into(),
            search_suggestions: true,
            homepage: "kwick:newtab".into(),
            restore_session: true,
            vertical_tabs: false,
            suspend_after_minutes: 15,
            max_web_processes: 0,
            content_blocking: true,
            lists: Vec::new(),
            lists_updated: 0,
            blocking_exceptions: Vec::new(),
            save_passwords: true,
            autofill: true,
            hardware_video: true,
            smooth_scrolling: true,
            default_zoom: 1.0,
            do_not_track: true,
            javascript: true,
            agent_access: true,
            ask_download_location: false,
        }
    }
}

fn path() -> PathBuf {
    crate::paths::config_dir().join("settings.json")
}

impl Prefs {
    pub fn load() -> Prefs {
        fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let p = path();
            let tmp = p.with_extension("json.tmp");
            if fs::write(&tmp, s).is_ok() {
                let _ = fs::rename(tmp, p);
            }
        }
    }

    pub fn effective_process_limit(&self) -> u32 {
        if self.max_web_processes > 0 {
            return self.max_web_processes;
        }
        let mem_kb = fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()))
            .unwrap_or(8 * 1024 * 1024);
        match mem_kb / 1024 {
            0..=2560 => 2,
            2561..=4608 => 3,
            4609..=8704 => 4,
            8705..=16896 => 6,
            _ => 8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults() {
        let p: Prefs = serde_json::from_str(r#"{"search_engine":"brave","vertical_tabs":true}"#).unwrap();
        assert_eq!(p.search_engine, "brave");
        assert!(p.vertical_tabs);
        assert_eq!(p.suspend_after_minutes, 15);
        assert!(p.content_blocking);
        let mut q = p.clone();
        q.max_web_processes = 3;
        assert_eq!(q.effective_process_limit(), 3);
        assert!(Prefs::default().effective_process_limit() >= 2);
    }
}
