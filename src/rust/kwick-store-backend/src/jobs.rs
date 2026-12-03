use crate::cmds::{read_job, Fail, R};
use crate::ctx::{desktop_files_now, nix_els_now, read_desktop, Ctx};
use crate::ext::arch_exe;
use crate::index::{nix_exe, which};
use crate::state::cfg;
use crate::util::*;
use kwick_nix_index as nix;
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};

fn name_ok(s: &str) -> bool {
    let s = dollar(s);
    let n = s.chars().count();
    (1..=128).contains(&n) && s.chars().all(|c| c.is_ascii_alphanumeric() || "@._+-".contains(c))
}

fn commit_ok(s: &str) -> bool {
    let s = dollar(s);
    (7..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn arch_rc(rc: i32) -> Option<&'static str> {
    Some(match rc {
        3 => "Needs confirmation",
        4 => "Refused because of known vulnerabilities",
        6 => "Arch packages are turned off",
        7 => "Arch packages are not supported on this computer",
        8 => "Package not found",
        _ => return None,
    })
}

fn find_pct(line: &str) -> Option<i64> {
    let b: Vec<char> = line.chars().collect();
    for i in 0..b.len() {
        if !b[i].is_ascii_digit() {
            continue;
        }
        let mut max = 0;
        while max < 3 && i + max < b.len() && b[i + max].is_ascii_digit() {
            max += 1;
        }
        for len in (1..=max).rev() {
            let j = i + len;
            if j < b.len() && b[j] == '.' {
                let mut k = j + 1;
                while k < b.len() && b[k].is_ascii_digit() {
                    k += 1;
                }
                if k > j + 1 && k < b.len() && b[k] == '%' {
                    return b[i..i + len].iter().collect::<String>().parse().ok();
                }
            }
            if j < b.len() && b[j] == '%' {
                return b[i..i + len].iter().collect::<String>().parse().ok();
            }
        }
    }
    None
}

fn strip_tool_prefix(msg: &str) -> String {
    for p in ["kwick-arch:", "kwick-nix:"] {
        if let Some(r) = msg.strip_prefix(p) {
            return r.trim_start_matches(is_space).to_string();
        }
    }
    msg.to_string()
}

pub fn cmd_userjob(args: &[String]) -> R {
    let bad = |m: &str| Ok(json!({"ok": false, "error": m}));
    if args.len() < 2 {
        return bad("usage: userjob arch|flatpak ACTION [NAME] [flags]");
    }
    let tool = args[0].as_str();
    let act = args[1].as_str();
    let rest = &args[2..];
    let names: Vec<&str> = rest.iter().filter(|a| !a.starts_with("--")).map(|s| s.as_str()).collect();
    let flags: Vec<&str> = rest.iter().filter(|a| a.starts_with("--")).map(|s| s.as_str()).collect();
    if names.iter().any(|n| !name_ok(n)) {
        return bad("invalid name");
    }
    let has = |f: &str| flags.contains(&f);
    let cmd: Vec<String>;
    let target: String;
    if tool == "arch" {
        let exe = match arch_exe() {
            Some(e) => e,
            None => return bad("kwick-arch is not installed"),
        };
        if act == "install" && names.len() == 1 {
            let commit = flags.iter().find(|f| f.starts_with("--commit=")).map(|f| f.split_once('=').map(|x| x.1).unwrap_or("")).unwrap_or("");
            if !commit.is_empty() && !commit_ok(commit) {
                return bad("invalid commit");
            }
            let mut c = vec![exe, "install".into(), names[0].to_string()];
            if has("--aur") {
                c.push("--aur".into());
            }
            c.push("--yes".into());
            if has("--allow-vulnerable") {
                c.push("--allow-vulnerable".into());
            }
            if !commit.is_empty() {
                c.push("--commit".into());
                c.push(commit.to_string());
            }
            c.push("--json".into());
            cmd = c;
            target = format!("{}{}", if has("--aur") { "aur:" } else { "arch:" }, names[0]);
        } else if act == "remove" && names.len() == 1 {
            cmd = vec![exe, "remove".into(), names[0].to_string(), "--json".into()];
            target = format!("arch:{}", names[0]);
        } else if act == "upgrade" && names.is_empty() {
            cmd = vec![exe, "upgrade".into(), "--yes".into(), "--json".into()];
            target = "arch:*".into();
        } else if (act == "enable" || act == "disable") && names.is_empty() {
            cmd = vec![exe, act.into(), "--json".into()];
            target = "arch:*".into();
        } else {
            return bad("unsupported");
        }
    } else if tool == "nix" {
        let exe = match nix_exe() {
            Some(e) => e,
            None => return bad("Nix support is not installed"),
        };
        if names.iter().any(|n| !nix::attr_ok(n)) {
            return bad("invalid name");
        }
        if act == "install" && names.len() == 1 {
            let mut c = vec![exe, "install".into(), names[0].to_string(), "--progress".into()];
            if has("--unfree") {
                c.push("--unfree".into());
            }
            cmd = c;
            target = format!("nix:{}", names[0]);
        } else if act == "remove" && names.len() == 1 {
            cmd = vec![exe, "remove".into(), names[0].to_string(), "--progress".into()];
            target = format!("nix:{}", names[0]);
        } else if act == "upgrade" && names.len() <= 1 {
            let mut c = vec![exe, "upgrade".into()];
            c.extend(names.iter().map(|s| s.to_string()));
            c.push("--progress".into());
            cmd = c;
            target = format!("nix:{}", names.first().copied().unwrap_or("*"));
        } else {
            return bad("unsupported");
        }
    } else if tool == "flatpak" && (act == "remove" || act == "update") && names.len() == 1 {
        cmd = vec!["flatpak".into(), if act == "remove" { "uninstall".into() } else { "update".into() }, "-y".into(), "--noninteractive".into(), "--user".into(), names[0].to_string()];
        target = format!("flathub:{}", names[0]);
    } else {
        return bad("unsupported");
    }
    let d = join(&cfg().cache, "job");
    makedirs(&d).map_err(|e| Fail::Err(format!("OSError: {}", e)))?;
    let cur = read_job(&d);
    if cur.get("running") == Some(&Value::Bool(true)) {
        return bad("another task is running");
    }
    let ioerr = |e: std::io::Error| Fail::Err(format!("OSError: {}", e));
    fs::write(join(&d, "job"), format!("{} {} {} {}\n", std::process::id(), act, target, now() as i64)).map_err(ioerr)?;
    let prog = join(&d, "progress");
    fs::write(&prog, "2\tStarting\u{2026}\n").map_err(ioerr)?;
    let mut last = String::new();
    let rc: i32;
    let mut res_json: Option<Value> = None;
    let mut log = fs::File::create(join(&d, "log")).map_err(ioerr)?;
    let spawned = (|| -> std::io::Result<i32> {
        let (mut rd, wr) = std::io::pipe()?;
        let mut child = {
            let mut c = Command::new(&cmd[0]);
            c.args(&cmd[1..]).stdin(Stdio::null()).stdout(wr.try_clone()?).stderr(wr);
            c.spawn()?
        };
        let mut pct: i64 = 2;
        let mut buf: Vec<u8> = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = match rd.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            buf.extend_from_slice(&chunk[..n]);
            let mut parts: Vec<Vec<u8>> = buf.split(|c| *c == b'\r' || *c == b'\n').map(|x| x.to_vec()).collect();
            buf = parts.pop().unwrap_or_default();
            for raw in parts {
                let line = strip(&String::from_utf8_lossy(&raw)).to_string();
                if line.is_empty() {
                    continue;
                }
                if line.starts_with('{') {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        res_json = Some(v);
                        continue;
                    }
                }
                let _ = writeln!(log, "{}", line);
                let _ = log.flush();
                last = line.clone();
                if let Some(p) = find_pct(&line) {
                    pct = pct.max(p.min(99));
                }
                let _ = fs::write(&prog, format!("{}\t{}\n", pct, chars_prefix(&line, 120)));
            }
        }
        let tail = strip(&String::from_utf8_lossy(&buf)).to_string();
        if tail.starts_with('{') {
            match serde_json::from_str::<Value>(&tail) {
                Ok(v) => res_json = Some(v),
                Err(_) => last = tail,
            }
        } else if !tail.is_empty() {
            last = tail;
        }
        let st = child.wait()?;
        Ok(st.code().unwrap_or_else(|| -st.signal().unwrap_or(1)))
    })();
    match spawned {
        Ok(c) => rc = c,
        Err(e) => {
            last = os_error_text(&e, &cmd[0]);
            rc = 127;
        }
    }
    drop(log);
    let mut msg = if rc != 0 { last.clone() } else { "Done".to_string() };
    if rc != 0 {
        if let Some(Value::Object(rj)) = &res_json {
            if let Some(m) = rj.get("message").filter(|v| truthy(v)).or_else(|| rj.get("error").filter(|v| truthy(v))) {
                msg = py_str(m);
            }
            let blocked: Vec<String> = match rj.get("blocked") {
                Some(Value::Array(b)) => b.iter().map(|x| match x {
                    Value::Object(o) => o.get("name").map(py_str).unwrap_or_default(),
                    other => py_str(other),
                }).collect(),
                _ => Vec::new(),
            };
            if rc == 4 && !blocked.is_empty() {
                msg = format!("held back by the CVE gate: {}", blocked.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "));
            }
        }
    }
    if tool == "arch" {
        if let Some(t) = arch_rc(rc) {
            msg = if !msg.is_empty() && !t.to_lowercase().contains(&msg.to_lowercase()) { format!("{}: {}", t, msg) } else { t.to_string() };
        }
    }
    let _ = fs::write(join(&d, "result"), format!("{} {} {} {} {}\n", act, rc, now() as i64, target, strip_tool_prefix(&msg)));
    for n in ["job", "progress"] {
        let _ = fs::remove_file(join(&d, n));
    }
    Ok(json!({"ok": rc == 0, "rc": rc, "message": msg}))
}

fn desktop_exec(path: &str) -> Option<String> {
    let d = read_desktop(path)?;
    let ex = d.get("Exec").filter(|s| !s.is_empty())?;
    let b: Vec<char> = ex.chars().collect();
    let mut s = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '%' && i + 1 < b.len() && "fFuUdDnNickvm".contains(b[i + 1]) {
            i += 2;
            continue;
        }
        s.push(b[i]);
        i += 1;
    }
    let s = s.replace("%%", "%");
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    'outer: while i < c.len() {
        if is_space(c[i]) && i + 3 <= c.len() && c[i + 1] == '@' && i + 2 < c.len() && c[i + 2] == '@' {
            let mut j = i + 3;
            if j < c.len() && c[j] == 'u' {
                j += 1;
            }
            let mut k = j;
            while k < c.len() && is_space(c[k]) {
                k += 1;
            }
            if k + 1 < c.len() && c[k] == '@' && c[k + 1] == '@' {
                i = k + 2;
                continue 'outer;
            }
            if j == c.len() || is_space(c[j]) {
                i = j;
                continue 'outer;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    Some(strip(&out).to_string())
}

fn app_dirs() -> Vec<String> {
    let h = &cfg().home;
    vec![
        join(h, ".local/share/applications"),
        join(h, ".local/share/flatpak/exports/share/applications"),
        "/var/lib/flatpak/exports/share/applications".into(),
        "/usr/local/share/applications".into(),
        "/usr/share/applications".into(),
        join(h, ".nix-profile/share/applications"),
        "/nix/var/nix/profiles/default/share/applications".into(),
    ]
}

fn spawn(cmd: &[String]) {
    let h = cfg().home.clone();
    let nb = join(&h, ".nix-profile/bin");
    let mut c = Command::new(&cmd[0]);
    c.args(&cmd[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir(&h);
    if is_dir(&nb) {
        let path = std::env::var("PATH").ok();
        if !path.as_deref().unwrap_or("").split(':').any(|p| p == nb) {
            c.env("PATH", format!("{}:{}", nb, path.unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into())));
        }
    }
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    if let Ok(mut ch) = c.spawn() {
        std::thread::spawn(move || {
            let _ = ch.wait();
        });
    }
}

pub fn cmd_launch(args: &[String]) -> R {
    let key = args.first().cloned().unwrap_or_default();
    let (src, ident) = match key.split_once(':') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (key.clone(), String::new()),
    };
    let mut cands: Vec<String> = Vec::new();
    if args.len() > 1 && !args[1].is_empty() {
        cands.push(args[1].clone());
    }
    if src == "flathub" {
        cands.push(format!("{}.desktop", ident));
    } else {
        let ctx = Ctx::new(false, None)?;
        let e = ctx.cat.key(&key).or_else(|| if ["apt", "arch", "aur"].contains(&src.as_str()) { ctx.cat.pkg(&ident) } else { None }).cloned();
        if let Some(Value::Array(d)) = e.as_ref().and_then(|e| e.get("desktop")) {
            cands.extend(d.iter().map(py_str));
        }
        if src == "nix" {
            for el in nix_els_now().iter() {
                if as_str(el.get("attr")) == ident && opt_truthy(el.get("store")) {
                    let store = py_str(&el["store"]);
                    let mut found = sorted(glob_in(&join(&store, "share/applications"), "", ".desktop"));
                    let mut names: Vec<String> = found.drain(..).map(|p| basename(&p).to_string()).collect();
                    names.extend(cands.drain(..));
                    cands = names;
                }
            }
        }
        let pkg = match e.as_ref().and_then(|e| e.get("pkg")).filter(|v| truthy(v)) {
            Some(p) => py_str(p),
            None => ident.clone(),
        };
        if src != "nix" {
            if let Some(files) = desktop_files_now().get(&pkg) {
                cands.extend(files.iter().map(|p| basename(p).to_string()));
            }
        }
        if src == "arch" || src == "aur" {
            for dp in glob_in("/usr/local/share/applications", "", ".desktop") {
                let dd = read_desktop(&dp).unwrap_or_default();
                if dd.get("X-KwickOS-Arch-Package").map(|s| s.as_str()) == Some(pkg.as_str()) {
                    cands.insert(0, basename(&dp).to_string());
                }
            }
            cands.push(format!("{}.desktop", pkg));
            cands.push(format!("kwick-arch-{}.desktop", pkg));
        }
    }
    let dirs = app_dirs();
    let order: Vec<&String> = if src == "nix" { dirs[dirs.len() - 2..].iter().chain(dirs[..dirs.len() - 2].iter()).collect() } else { dirs.iter().collect() };
    for c in &cands {
        for base in &order {
            let file = if c.ends_with(".desktop") { c.clone() } else { format!("{}.desktop", c) };
            let p = join(base, &file);
            if !is_file(&p) {
                continue;
            }
            let d = read_desktop(&p);
            if d.as_ref().map(|d| d.get("NoDisplay").map(|s| s.as_str()) == Some("true")).unwrap_or(false) && cands.len() > 1 {
                continue;
            }
            let mut cmd = match desktop_exec(&p) {
                Some(c) if !c.is_empty() => c,
                _ => continue,
            };
            if d.as_ref().map(|d| d.get("Terminal").map(|s| s.as_str()) == Some("true")).unwrap_or(false) {
                let term = which("kwick-terminal").or_else(|| which("konsole")).or_else(|| which("foot")).or_else(|| which("gnome-terminal"));
                if let Some(t) = term {
                    cmd = format!("{} -e sh -c '{}'", t, cmd.replace('\'', "'\\''"));
                }
            }
            spawn(&["sh".to_string(), "-c".to_string(), format!("exec {}", cmd)]);
            return Ok(json!({"ok": true, "desktop": p}));
        }
    }
    if src == "flathub" {
        spawn(&["flatpak".to_string(), "run".to_string(), ident]);
        return Ok(json!({"ok": true}));
    }
    Ok(json!({"ok": false, "error": "no launcher found"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_parsing() {
        assert_eq!(find_pct("[40%] copying path"), Some(40));
        assert_eq!(find_pct("Installing 1/1… 100%"), Some(100));
        assert_eq!(find_pct("12.5% done"), Some(12));
        assert_eq!(find_pct("1234%"), Some(234));
        assert_eq!(find_pct("no number"), None);
    }

    #[test]
    fn names_and_prefixes() {
        assert!(name_ok("org.gnome.Calculator"));
        assert!(!name_ok("a;b"));
        assert!(!name_ok(""));
        assert!(commit_ok("0123456789abcdef"));
        assert!(!commit_ok("xyz"));
        assert_eq!(strip_tool_prefix("kwick-nix:   boom"), "boom");
    }
}
