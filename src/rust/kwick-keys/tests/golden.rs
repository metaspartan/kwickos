use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn snapshot(home: &Path) -> BTreeMap<String, (String, u32)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![home.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            let rel = p.strip_prefix(home).unwrap().to_string_lossy().into_owned();
            if rel == "stubs" || rel.starts_with("stubs/") {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let mut text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).into_owned();
            if rel.ends_with(".stamp") {
                text = text.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
            }
            let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            out.insert(rel, (text, mode));
        }
    }
    out
}

struct Outcome {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    written: BTreeMap<String, (String, u32)>,
    removed: Vec<String>,
}

fn run_case(c: &Value, home: &Path) -> Outcome {
    let _ = std::fs::remove_dir_all(home);
    std::fs::create_dir_all(home).unwrap();
    for (rel, text) in c["files"].as_object().unwrap() {
        let p = home.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text.as_str().unwrap()).unwrap();
    }
    let stubs = home.join("stubs");
    std::fs::create_dir_all(&stubs).unwrap();
    for (stub, body) in c["stubs"].as_object().unwrap() {
        let p = stubs.join(stub);
        std::fs::write(&p, body.as_str().unwrap()).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let before = snapshot(home);
    let h = home.to_string_lossy().into_owned();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kwick-keys"));
    cmd.args(c["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap()))
        .env_clear()
        .env("HOME", &h)
        .env("XDG_CONFIG_HOME", format!("{h}/config"))
        .env("XDG_STATE_HOME", format!("{h}/state"))
        .env("XDG_DATA_HOME", format!("{h}/data"))
        .env("XDG_RUNTIME_DIR", &h)
        .env("XDG_DATA_DIRS", format!("{h}/share"))
        .env("KWICK_KEYS_DATA", golden())
        .env("PATH", &stubs)
        .env("LANG", "C.UTF-8")
        .current_dir(home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in c["env"].as_object().unwrap() {
        cmd.env(k, v.as_str().unwrap());
    }
    let mut child = cmd.spawn().unwrap();
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().unwrap();
        let _ = stdin.write_all(c["stdin"].as_str().unwrap_or("").as_bytes());
    }
    let o = child.wait_with_output().unwrap();
    let after = snapshot(home);
    Outcome {
        code: o.status.code(),
        stdout: String::from_utf8_lossy(&o.stdout).replace(&h, "$HOME"),
        stderr: String::from_utf8_lossy(&o.stderr).replace(&h, "$HOME"),
        written: after.iter().filter(|(k, v)| before.get(*k) != Some(*v)).map(|(k, v)| (k.clone(), (v.0.replace(&h, "$HOME"), v.1))).collect(),
        removed: before.keys().filter(|k| !after.contains_key(*k)).cloned().collect(),
    }
}

#[test]
fn matches_recorded_behaviour() {
    let path = golden().join("cases.json");
    let mut cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let bless = std::env::var_os("KWICK_KEYS_BLESS").is_some();
    let base = std::env::temp_dir().join(format!("kwick-keys-golden-{}", std::process::id()));
    let mut failures = Vec::new();
    for (n, c) in cases.iter_mut().enumerate() {
        let got = run_case(c, &base.join(n.to_string()));
        if bless {
            let mut w = Map::new();
            for (k, (text, mode)) in &got.written {
                w.insert(k.clone(), json!({"text": text, "mode": mode}));
            }
            c["code"] = json!(got.code);
            c["stdout"] = json!(got.stdout);
            c["stderr"] = json!(got.stderr);
            c["written"] = Value::Object(w);
            c["removed"] = json!(got.removed);
            continue;
        }
        let mut problems = Vec::new();
        if got.code != c["code"].as_i64().map(|x| x as i32) {
            problems.push(format!("exit {:?}, want {}", got.code, c["code"]));
        }
        if got.stdout != c["stdout"].as_str().unwrap() {
            problems.push(format!("stdout:\n{}\nwant:\n{}", got.stdout, c["stdout"].as_str().unwrap()));
        }
        let want_err = c["stderr"].as_str().unwrap();
        if want_err.contains("Traceback") {
            if got.stderr.is_empty() {
                problems.push("expected an error on stderr".to_string());
            }
        } else if got.stderr != want_err {
            problems.push(format!("stderr:\n{}\nwant:\n{want_err}", got.stderr));
        }
        let want: BTreeMap<String, (String, u32)> = c["written"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), (v["text"].as_str().unwrap().to_string(), v["mode"].as_u64().unwrap() as u32)))
            .collect();
        for k in want.keys().chain(got.written.keys()).collect::<std::collections::BTreeSet<_>>() {
            if want.get(k) != got.written.get(k) {
                problems.push(format!("file {k}: got {:?} want {:?}", got.written.get(k), want.get(k)));
            }
        }
        let want_removed: Vec<String> = c["removed"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        if got.removed != want_removed {
            problems.push(format!("removed {:?} want {want_removed:?}", got.removed));
        }
        if !problems.is_empty() {
            failures.push(format!("== {}\n{}", c["name"].as_str().unwrap(), problems.join("\n")));
        }
    }
    let _ = std::fs::remove_dir_all(&base);
    if bless {
        std::fs::write(&path, serde_json::to_string_pretty(&cases).unwrap() + "\n").unwrap();
        return;
    }
    assert!(failures.is_empty(), "{} of {} cases differ:\n{}", failures.len(), cases.len(), failures.join("\n"));
}

#[test]
fn generated_configs_per_desktop() {
    let tmp = std::env::temp_dir().join(format!("kwick-keys-gen-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    for session in ["hyprland", "sway"] {
        for layout in ["macos", "windows", "linux"] {
            let o = Command::new(env!("CARGO_BIN_EXE_kwick-keys"))
                .args(["generate", "--session", session, "--layout", layout])
                .env_clear()
                .env("HOME", &tmp)
                .env("XDG_CONFIG_HOME", tmp.join("config"))
                .env("KWICK_KEYS_DATA", golden())
                .output()
                .unwrap();
            assert_eq!(o.status.code(), Some(0));
            let file = golden().join(format!("{session}-{layout}.conf"));
            let got = String::from_utf8(o.stdout).unwrap();
            if std::env::var_os("KWICK_KEYS_BLESS").is_some() {
                std::fs::write(&file, &got).unwrap();
                continue;
            }
            assert_eq!(got, std::fs::read_to_string(&file).unwrap(), "{session}/{layout}");
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
