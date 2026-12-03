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

use report::Env;

extern "C" {
    fn geteuid() -> u32;
}

fn is_root() -> bool {
    unsafe { geteuid() == 0 }
}

fn usage() -> &'static str {
    "usage: kwick-hwcheck [--json]          check firmware, drivers, graphics, microcode and Secure Boot\n       kwick-hwcheck packages          the Debian packages that would fix what is missing\n       kwick-hwcheck install           install them (root)\n       kwick-hwcheck save [--wait SEC] keep this boot's firmware messages for unprivileged checks (root)\n       kwick-hwcheck secure-boot       on, off, setup-mode, legacy-bios or unknown, then how to turn it off\n"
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

fn install(env: &Env) -> ExitCode {
    if !is_root() {
        eprintln!("kwick-hwcheck: install needs root: sudo kwick-hwcheck install");
        return ExitCode::from(1);
    }
    let r = report::build(env);
    if r.packages.is_empty() {
        println!("Nothing to install: no missing firmware or microcode package was found.");
        return ExitCode::SUCCESS;
    }
    let src = env.root.join("etc/apt/sources.list.d/debian.sources");
    if let Ok(text) = fs::read_to_string(&src) {
        if let Some(new) = enable_nonfree_firmware(&text) {
            let tmp = src.with_extension("sources.kwick-new");
            if fs::write(&tmp, new).and_then(|_| fs::rename(&tmp, &src)).is_ok() {
                println!("kwick-hwcheck: enabled the non-free-firmware component in {}", src.display());
            }
        }
    }
    let code = run("apt-get", &["update"]);
    if code != 0 {
        eprintln!("kwick-hwcheck: apt-get update failed ({}), trying the install anyway", code);
    }
    let mut args: Vec<&str> = vec!["install", "-y"];
    args.extend(r.packages.iter().map(String::as_str));
    let code = run("apt-get", &args);
    if code != 0 {
        eprintln!("kwick-hwcheck: the install failed ({})", code);
        return ExitCode::from(code.clamp(1, 255) as u8);
    }
    if r.packages.iter().any(|p| p.ends_with("-microcode")) && Path::new("/usr/sbin/kwick-kernel").exists() {
        run("/usr/sbin/kwick-kernel", &["sync"]);
    }
    println!("Installed {}. Restart the computer to load the new firmware.", r.packages.join(", "));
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
        Some("install") => return install(&env),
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
