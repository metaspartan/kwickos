use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match env::var_os(var) {
        Some(v) if !v.is_empty() && PathBuf::from(&v).is_absolute() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

pub fn config_home() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

pub fn config_dir() -> PathBuf {
    let d = config_home().join("kwick-browser");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn data_dir() -> PathBuf {
    let d = xdg("XDG_DATA_HOME", ".local/share").join("kwick-browser");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn cache_dir() -> PathBuf {
    let d = xdg("XDG_CACHE_HOME", ".cache").join("kwick-browser");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn kwick_config_dir() -> PathBuf {
    config_home().join("kwick")
}

pub fn kwick_config(name: &str) -> PathBuf {
    kwick_config_dir().join(name)
}

pub fn runtime_dir() -> PathBuf {
    let d = match env::var_os("XDG_RUNTIME_DIR") {
        Some(v) if !v.is_empty() => PathBuf::from(v).join("kwick-browser"),
        _ => PathBuf::from(format!("/tmp/kwick-browser-{}", uid())),
    };
    let _ = fs::create_dir_all(&d);
    let _ = fs::set_permissions(&d, fs::Permissions::from_mode(0o700));
    d
}

pub fn socket_path() -> PathBuf {
    if let Some(p) = env::var_os("KWICK_BROWSER_SOCKET") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    runtime_dir().join("automation.sock")
}

pub fn downloads_dir() -> PathBuf {
    let dirs = config_home().join("user-dirs.dirs");
    if let Ok(s) = fs::read_to_string(dirs) {
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("XDG_DOWNLOAD_DIR=") {
                let v = v.trim().trim_matches('"').replace("$HOME", &home().to_string_lossy());
                let p = PathBuf::from(v);
                if p.is_absolute() {
                    let _ = fs::create_dir_all(&p);
                    return p;
                }
            }
        }
    }
    let p = home().join("Downloads");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn home_dir() -> PathBuf {
    home()
}

pub fn uid() -> u32 {
    fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0)
}
