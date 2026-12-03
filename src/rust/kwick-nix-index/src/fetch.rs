use crate::py;
use std::fs;
use std::process::{Command, Stdio};

const TOOL_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

fn tool_path() -> String {
    py::env_nonempty_or("KWICK_FETCH_PATH", TOOL_PATH)
}

fn curl(url: &str, dest: &str, timeout: u64, agent: &str) -> Option<Result<String, String>> {
    let exe = py::which("curl", &tool_path())?;
    let out = Command::new(exe)
        .args(["-fsSL", "--max-time", &timeout.to_string(), "-A", agent, "-o", dest, "-w", "%{url_effective}", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();
    Some(match out {
        Ok(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
        Ok(o) => Err(format!("URLError: {}", py::strip(&String::from_utf8_lossy(&o.stderr)))),
        Err(e) => Err(format!("OSError: {}", e)),
    })
}

fn wget(url: &str, dest: &str, timeout: u64, agent: &str) -> Option<Result<String, String>> {
    let exe = py::which("wget", &tool_path())?;
    let out = Command::new(exe)
        .args(["-q", "-S", "-T", &timeout.to_string(), "-U", agent, "-O", dest, url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    Some(match out {
        Ok(o) if o.status.success() => {
            let mut fin = url.to_string();
            for l in String::from_utf8_lossy(&o.stderr).lines() {
                let t = py::strip(l);
                if let Some(v) = t.strip_prefix("Location:").or_else(|| t.strip_prefix("location:")) {
                    let v = py::strip(v);
                    if v.starts_with("http://") || v.starts_with("https://") {
                        fin = v.to_string();
                    } else if v.starts_with('/') {
                        let scheme_end = fin.find("://").map(|i| i + 3).unwrap_or(0);
                        let host_end = fin[scheme_end..].find('/').map(|i| scheme_end + i).unwrap_or(fin.len());
                        fin = format!("{}{}", &fin[..host_end], v);
                    }
                }
            }
            Ok(fin)
        }
        Ok(o) => Err(format!("URLError: {}", py::strip(&String::from_utf8_lossy(&o.stderr)).lines().last().unwrap_or("download failed"))),
        Err(e) => Err(format!("OSError: {}", e)),
    })
}

pub fn download_as(url: &str, dest: &str, timeout: u64, agent: &str) -> Result<String, String> {
    let tmp = format!("{}.part", dest);
    let r = curl(url, &tmp, timeout, agent).or_else(|| wget(url, &tmp, timeout, agent)).unwrap_or_else(|| Err("URLError: curl or wget is needed to download".into()));
    match r {
        Ok(fin) => match fs::rename(&tmp, dest) {
            Ok(()) => Ok(fin),
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(format!("OSError: {}", e))
            }
        },
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

pub fn download(url: &str, dest: &str, timeout: u64) -> Result<String, String> {
    download_as(url, dest, timeout, "kwickos-nix")
}

pub fn get(url: &str, timeout: u64) -> Result<(Vec<u8>, String), String> {
    let dir = std::env::temp_dir();
    let tmp = dir.join(format!("kwick-nix-get-{}-{}", std::process::id(), py::now() as u64));
    let tmp_s = tmp.to_string_lossy().into_owned();
    let fin = download_as(url, &tmp_s, timeout, "kwickos-nix")?;
    let body = fs::read(&tmp_s).map_err(|e| format!("OSError: {}", e));
    let _ = fs::remove_file(&tmp_s);
    Ok((body?, fin))
}
