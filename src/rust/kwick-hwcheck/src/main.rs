use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, ExitCode};

mod devices;
mod fwmap;
mod gpu;
mod json;
mod kmsg;
mod report;
mod secureboot;
mod ucode;
mod wifi;

use report::Env;

extern "C" {
    fn geteuid() -> u32;
}

fn is_root() -> bool {
    unsafe { geteuid() == 0 }
}

fn usage() -> &'static str {
    "usage: kwick-hwcheck [--json]          check firmware, drivers, graphics, microcode and Secure Boot\n       kwick-hwcheck packages          the Debian packages that would fix what is missing\n       kwick-hwcheck install [--from DIR] install them from the network, or from .deb files under DIR (root)\n       kwick-hwcheck hint              one notice when Wi-Fi or Bluetooth firmware is missing, for the login banner\n       kwick-hwcheck save [--wait SEC] keep this boot's firmware messages for unprivileged checks (root)\n       kwick-hwcheck secure-boot       on, off, setup-mode, legacy-bios or unknown, then how to turn it off\n       kwick-hwcheck wifi [--json] [--reason N]  Wi-Fi driver, firmware, rfkill, region, power saving and NetworkManager state\n"
}

pub fn enable_nonfree_firmware(text: &str) -> Option<String> {
    let mut changed = false;
    let mut result = String::with_capacity(text.len() + 64);
    for stanza in text.split_inclusive("\n\n") {
        let is_debian = stanza.lines().any(|l| l.starts_with("URIs:") && (l.contains("debian.org") || l.contains("debian-security") || l.contains("/debian")));
        let mut s = String::new();
        for line in stanza.split_inclusive('\n') {
            let body = line.trim_end_matches(['\n', '\r']);
            if is_debian && body.starts_with("Components:") && !body.split_whitespace().any(|w| w == "non-free-firmware") {
                s.push_str(body);
                s.push_str(" non-free-firmware");
                s.push_str(&line[body.len()..]);
                changed = true;
            } else {
                s.push_str(line);
            }
        }
        result.push_str(&s);
    }
    changed.then_some(result)
}

fn run(cmd: &str, args: &[&str]) -> i32 {
    println!("kwick-hwcheck: {} {}", cmd, args.join(" "));
    match Command::new(cmd).args(args).env("DEBIAN_FRONTEND", "noninteractive").status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("kwick-hwcheck: cannot run {}: {}", cmd, e);
            127
        }
    }
}

pub fn local_debs(dir: &Path, wanted: &[String]) -> Vec<std::path::PathBuf> {
    let mut found: Vec<(String, std::path::PathBuf)> = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 5 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let Some(stem) = name.strip_suffix(".deb") else { continue };
            let pkg = stem.split('_').next().unwrap_or("").to_string();
            if wanted.contains(&pkg) && !found.iter().any(|(k, _)| *k == pkg) {
                found.push((pkg, p));
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

fn offline_help() {
    eprintln!("kwick-hwcheck: no network. Connect Ethernet and run sudo kwick-hwcheck install again, or copy the .deb files to a USB stick and run sudo kwick-hwcheck install --from <folder>, or use {}.", report::DRIVERS_EDITION);
}

fn install(env: &Env, from: Option<&str>) -> ExitCode {
    if !is_root() {
        eprintln!("kwick-hwcheck: install needs root: sudo kwick-hwcheck install");
        return ExitCode::from(1);
    }
    let r = report::build(env);
    if r.packages.is_empty() {
        println!("Nothing to install: no missing firmware or microcode package was found.");
        return ExitCode::SUCCESS;
    }
    let mut done: Vec<String> = Vec::new();
    if let Some(dir) = from {
        let debs = local_debs(Path::new(dir), &r.packages);
        if debs.is_empty() {
            eprintln!("kwick-hwcheck: {} holds none of {}", dir, r.packages.join(", "));
            return ExitCode::from(1);
        }
        let mut args: Vec<&str> = vec!["-i"];
        args.extend(debs.iter().filter_map(|p| p.to_str()));
        let code = run("dpkg", &args);
        if code != 0 {
            eprintln!("kwick-hwcheck: dpkg -i failed ({})", code);
            return ExitCode::from(code.clamp(1, 255) as u8);
        }
        for d in &debs {
            if let Some(n) = d.file_name().and_then(|n| n.to_str()) {
                done.push(n.split('_').next().unwrap_or(n).to_string());
            }
        }
        let rest: Vec<&String> = r.packages.iter().filter(|p| !done.contains(p)).collect();
        if !rest.is_empty() {
            println!("Still missing (not in {}): {}", dir, rest.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
        }
    } else {
        let src = env.root.join("etc/apt/sources.list.d/debian.sources");
        if let Ok(text) = fs::read_to_string(&src) {
            if let Some(new) = enable_nonfree_firmware(&text) {
                let tmp = src.with_extension("sources.kwick-new");
                if fs::write(&tmp, new).and_then(|_| fs::rename(&tmp, &src)).is_ok() {
                    println!("kwick-hwcheck: enabled the non-free-firmware component in {}", src.display());
                }
            }
        }
        let updated = run("apt-get", &["update"]);
        let mut args: Vec<&str> = vec!["install", "-y"];
        args.extend(r.packages.iter().map(String::as_str));
        let code = run("apt-get", &args);
        if code != 0 {
            eprintln!("kwick-hwcheck: the install failed ({})", code);
            if updated != 0 {
                offline_help();
            }
            return ExitCode::from(code.clamp(1, 255) as u8);
        }
        done = r.packages.clone();
    }
    if done.iter().any(|p| p.ends_with("-microcode")) && Path::new("/usr/sbin/kwick-kernel").exists() {
        run("/usr/sbin/kwick-kernel", &["sync"]);
    }
    println!("Installed {}. Restart the computer to load the new firmware.", done.join(", "));
    ExitCode::SUCCESS
}

fn save(env: &Env, wait: u64) -> ExitCode {
    if !is_root() {
        eprintln!("kwick-hwcheck: save needs root");
        return ExitCode::from(1);
    }
    if wait > 0 {
        std::thread::sleep(std::time::Duration::from_secs(wait));
    }
    let (log, src) = env.kernel_log();
    if src != "dmesg" && src != "file" {
        eprintln!("kwick-hwcheck: the kernel log could not be read");
        return ExitCode::from(1);
    }
    let kept: String = log.lines().filter(|l| kmsg::wanted(l)).map(|l| format!("{}\n", l)).collect();
    let path = env.root.join(report::SAVED_LOG);
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("new");
    let res = fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(kept.as_bytes())?;
        f.set_permissions(fs::Permissions::from_mode(0o644))
    });
    if res.and_then(|_| fs::rename(&tmp, &path)).is_err() {
        eprintln!("kwick-hwcheck: cannot write {}", path.display());
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = Env::from_env();
    match args.first().map(String::as_str) {
        None => print!("{}", report::summary(&report::build(&env))),
        Some("--json") | Some("json") => println!("{}", report::to_json(&report::build(&env))),
        Some("packages") => {
            for p in report::build(&env).packages {
                println!("{}", p);
            }
        }
        Some("install") => {
            let from = args.iter().position(|a| a == "--from").and_then(|i| args.get(i + 1)).map(String::as_str);
            return install(&env, from);
        }
        Some("hint") => print!("{}", report::hint(&report::build(&env))),
        Some("save") => {
            let wait = args.iter().position(|a| a == "--wait").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(0);
            return save(&env, wait);
        }
        Some("secure-boot") => {
            let s = secureboot::check(&env.root);
            println!("{}", s.state);
            if s.efi && s.state != "off" {
                println!("{}", secureboot::guidance());
            }
        }
        Some("wifi") => {
            let reason = args.iter().position(|a| a == "--reason").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(0);
            let w = wifi::build(&env, &report::build(&env), reason);
            if args.iter().any(|a| a == "--json") {
                println!("{}", wifi::to_json(&w));
            } else {
                print!("{}", wifi::summary(&w));
            }
        }
        Some("-h") | Some("--help") | Some("help") => print!("{}", usage()),
        Some(_) => {
            eprint!("{}", usage());
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests;
