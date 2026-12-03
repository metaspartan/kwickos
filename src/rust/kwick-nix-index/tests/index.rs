use kwick_nix_index as ix;
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV: Mutex<()> = Mutex::new(());
const HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn pkg(pname: &str, version: &str, desc: &str, plats: Option<Vec<&str>>, extra: Value) -> Value {
    let mut m = json!({"description": desc, "license": {"spdxId": "MIT", "free": true}, "homepage": format!("https://example.org/{}", pname)});
    if let Some(p) = plats {
        m["platforms"] = json!(p);
    }
    if let Value::Object(e) = extra {
        for (k, v) in e {
            m[k] = v;
        }
    }
    json!({"name": format!("{}-{}", pname, version), "pname": pname, "version": version, "system": "x86_64-linux", "meta": m})
}

fn fixture() -> Value {
    let mut p = serde_json::Map::new();
    p.insert("hello".into(), pkg("hello", "2.12.3", "Program that produces a familiar, friendly greeting", Some(vec!["x86_64-linux", "aarch64-linux"]), json!({"mainProgram": "hello"})));
    p.insert("gimp".into(), pkg("gimp", "3.0.6", "GNU Image Manipulation Program \u{e9}diteur", None, json!({})));
    p.insert("kdePackages.kate".into(), pkg("kate", "26.04.3", "Advanced text editor", None, json!({})));
    p.insert("vscode".into(), pkg("vscode", "1.106.2", "Code editor", None, json!({"license": {"shortName": "unfree", "free": false}})));
    p.insert("oldssl".into(), pkg("oldssl", "1.0", "Old TLS library", None, json!({"knownVulnerabilities": ["CVE-1"]})));
    p.insert("broken-thing".into(), pkg("broken-thing", "1", "Does not build", None, json!({"broken": true})));
    p.insert("armonly".into(), pkg("armonly", "1", "Only on ARM", Some(vec!["aarch64-linux"]), json!({})));
    p.insert("bad attr".into(), pkg("bad", "1", "Invalid attribute name", None, json!({})));
    p.insert("ripgrep".into(), pkg("ripgrep", "15.1.0", "Fast grep", None, json!({"mainProgram": "rg"})));
    json!({"packages": Value::Object(p), "version": 2})
}

fn brotli_store(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u64 = 0;
    let mut n = 0u32;
    let put = |out: &mut Vec<u8>, acc: &mut u64, n: &mut u32, v: u64, bits: u32| {
        *acc |= v << *n;
        *n += bits;
        while *n >= 8 {
            out.push((*acc & 0xff) as u8);
            *acc >>= 8;
            *n -= 8;
        }
    };
    put(&mut out, &mut acc, &mut n, 0, 1);
    for chunk in data.chunks(65536) {
        put(&mut out, &mut acc, &mut n, 0, 1);
        put(&mut out, &mut acc, &mut n, 0, 2);
        put(&mut out, &mut acc, &mut n, (chunk.len() - 1) as u64, 16);
        put(&mut out, &mut acc, &mut n, 1, 1);
        if n > 0 {
            let pad = 8 - n;
            put(&mut out, &mut acc, &mut n, 0, pad);
        }
        out.extend_from_slice(chunk);
    }
    put(&mut out, &mut acc, &mut n, 1, 1);
    put(&mut out, &mut acc, &mut n, 1, 1);
    if n > 0 {
        let pad = 8 - n;
        put(&mut out, &mut acc, &mut n, 0, pad);
    }
    out
}

struct Env {
    tmp: PathBuf,
    home: PathBuf,
    cache: PathBuf,
    fixture: PathBuf,
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn setup(name: &str, machine: &str) -> Env {
    let tmp = std::env::temp_dir().join(format!("kwick-nix-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let home = tmp.join("home");
    let cache = tmp.join("cache");
    fs::create_dir_all(&home).unwrap();
    let fixture = tmp.join("packages.json");
    fs::write(&fixture, serde_json::to_vec(&fixture_value()).unwrap()).unwrap();
    std::env::set_var("KWICK_NIX_MACHINE", machine);
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CACHE_HOME", home.join(".cache"));
    std::env::set_var("XDG_STATE_HOME", home.join(".local/state"));
    std::env::set_var("KWICK_NIX_CACHE", &cache);
    std::env::set_var("KWICK_NIX_PINS", repo().join("config/nix.env"));
    std::env::set_var("KWICK_NIX_CONF", tmp.join("none.conf"));
    Env { tmp, home, cache, fixture }
}

fn fixture_value() -> Value {
    fixture()
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.tmp);
    }
}

fn build(e: &Env) -> Value {
    let r = ix::build(false, None, Some(e.fixture.to_str().unwrap())).unwrap();
    assert_eq!(r["ok"], json!(true), "{}", r);
    r
}

fn manifest(home: &Path, elements: Value) -> PathBuf {
    let d = home.join(".nix-profile");
    fs::create_dir_all(&d).unwrap();
    let p = d.join("manifest.json");
    fs::write(&p, serde_json::to_vec(&json!({"version": 3, "elements": elements})).unwrap()).unwrap();
    p
}

fn element(attr: &str, version: &str, url: &str) -> Value {
    let pname = attr.rsplit('.').next().unwrap();
    json!({"active": true, "attrPath": format!("legacyPackages.x86_64-linux.{}", attr), "originalUrl": url, "outputs": null, "priority": 5, "storePaths": [format!("/nix/store/{}-{}-{}", HASH, pname, version)]})
}

fn attrs(v: &[ix::py::Obj]) -> Vec<String> {
    v.iter().map(|o| ix::py::get_str(o, "attr").to_string()).collect()
}

#[test]
fn build_filters_and_flags() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("build", "x86_64");
    let r = build(&e);
    let path = r["path"].as_str().unwrap().to_string();
    assert!(path.ends_with("/index-nixos-26.05-x86_64-linux.tsv"));
    let rows = ix::rows(Some(&path));
    let mut names = attrs(&rows);
    names.sort();
    assert_eq!(names, vec!["gimp", "hello", "kdePackages.kate", "oldssl", "ripgrep", "vscode"]);
    let get = |a: &str| rows.iter().find(|o| ix::py::get_str(o, "attr") == a).unwrap().clone();
    assert_eq!(get("vscode")["flags"], json!("u"));
    assert_eq!(get("oldssl")["flags"], json!("i"));
    assert_eq!(get("kdePackages.kate")["pname"], json!("kate"));
    assert_eq!(get("hello")["main"], json!("hello"));
    assert!(ix::py::get_str(&get("gimp"), "description").contains("\u{e9}diteur"));
    let meta = ix::load_meta(&path);
    assert_eq!((meta["branch"].clone(), meta["system"].clone(), meta["count"].clone()), (json!("nixos-26.05"), json!("x86_64-linux"), json!(6)));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("gimp\tgimp\t3.0.6\t"));
}

#[test]
fn platform_filter_for_arm() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("arm", "aarch64");
    let r = build(&e);
    let path = r["path"].as_str().unwrap().to_string();
    assert!(attrs(&ix::rows(Some(&path))).contains(&"armonly".to_string()));
    assert!(path.ends_with("aarch64-linux.tsv"));
}

struct Tiny(Vec<u8>, usize);

impl Read for Tiny {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = 7.min(buf.len()).min(self.0.len() - self.1);
        buf[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
        self.1 += n;
        Ok(n)
    }
}

#[test]
fn stream_parser_survives_tiny_chunks() {
    let raw = serde_json::to_vec(&fixture()).unwrap();
    let mut got = Vec::new();
    ix::stream_packages(Tiny(raw.clone(), 0), |k, v| got.push((k, v))).unwrap();
    assert_eq!(got.len(), 9);
    let gimp = got.iter().find(|x| x.0 == "gimp").unwrap();
    assert_eq!(gimp.1["meta"]["description"], json!("GNU Image Manipulation Program \u{e9}diteur"));
    let cut = &raw[..raw.len() / 2];
    let err = ix::stream_packages(cut, |_, _| {}).unwrap_err();
    assert!(err.contains("truncated"), "{}", err);
    let mut seen = 0;
    ix::stream_packages(&b"{\"version\": 2, \"other\": {\"a\": [1, {\"b\": null}]}, \"packages\": {\"x\": {}}}"[..], |_, _| seen += 1).unwrap();
    assert_eq!(seen, 1);
}

#[test]
fn brotli_index_builds() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("br", "x86_64");
    let br = e.tmp.join("packages.json.br");
    fs::write(&br, brotli_store(&fs::read(&e.fixture).unwrap())).unwrap();
    let r = ix::build(false, None, Some(br.to_str().unwrap())).unwrap();
    assert_eq!(r["count"], json!(6), "{}", r);
    assert!(br.exists());
}

#[test]
fn search_ranks_exact_names_first() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("rank", "x86_64");
    build(&e);
    assert_eq!(attrs(&ix::search("grep", 50, None))[0], "ripgrep");
    assert_eq!(attrs(&ix::search("hello", 50, None)), vec!["hello"]);
    assert!(ix::search("", 50, None).is_empty());
    assert_eq!(attrs(&ix::search("kate", 50, None))[0], "kdePackages.kate");
}

#[test]
fn search_by_byte_scan() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("scan", "x86_64");
    let r = build(&e);
    assert_eq!(attrs(&ix::search("fast GREP", 50, None)), vec!["ripgrep"]);
    let mut ed = attrs(&ix::search("editor", 50, None));
    ed.sort();
    assert_eq!(ed, vec!["kdePackages.kate", "vscode"]);
    let found = ix::lookup(&["gimp".to_string(), "nope".to_string()], None);
    assert_eq!(found.keys().cloned().collect::<Vec<_>>(), vec!["gimp".to_string()]);
    let path = r["path"].as_str().unwrap();
    let mut t = fs::read_to_string(path).unwrap();
    t.push_str("zzz\tzzz\t1\tNew\t\t\t\t\n");
    fs::write(path, t).unwrap();
    assert_eq!(ix::lookup(&["zzz".to_string()], None)["zzz"]["version"], json!("1"));
}

#[test]
fn profile_reports_updates_and_foreign_flakes() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("prof", "x86_64");
    build(&e);
    let mp = manifest(&e.home, json!({"hello": element("hello", "2.12.2", "flake:nixpkgs"), "kate": element("kdePackages.kate", "26.04.3", "flake:nixpkgs"), "tool": element("tool", "0.1", "github:someone/tool")}));
    assert_eq!(ix::manifest_path(None, None).unwrap(), mp.to_str().unwrap());
    let prof = ix::profile(None, None);
    let get = |a: &str| prof.iter().find(|o| ix::py::get_str(o, "attr") == a).unwrap().clone();
    assert_eq!(get("hello")["version"], json!("2.12.2"));
    assert_eq!(get("hello")["update"], json!("2.12.3"));
    assert!(get("kdePackages.kate").get("update").is_none());
    assert_eq!(get("tool")["version"], json!("0.1"));
    assert!(get("tool").get("latest").is_none());
    assert_eq!(ix::element_for("kdePackages.kate", None), "kate");
    assert_eq!(ix::element_for("missing", None), "");
    manifest(&e.home, json!({"hello": element("hello", "2.13.0", "flake:nixpkgs")}));
    assert!(ix::profile(None, None)[0].get("update").is_none());
}

#[test]
fn manifest_version_2_list() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("v2", "x86_64");
    let d = e.home.join(".nix-profile");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("manifest.json"), serde_json::to_vec(&json!({"version": 2, "elements": [element("hello", "2.12.2", "flake:nixpkgs")]})).unwrap()).unwrap();
    let els = ix::elements(d.join("manifest.json").to_str().unwrap());
    assert_eq!((els[0]["name"].clone(), els[0]["attr"].clone()), (json!("hello"), json!("hello")));
}

#[test]
fn tsv_for_kwick_update() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let e = setup("tsv", "x86_64");
    build(&e);
    manifest(&e.home, json!({"hello": element("hello", "2.12.2", "flake:nixpkgs"), "oldssl": element("oldssl", "0.9", "flake:nixpkgs")}));
    let pw = e.tmp.join("passwd");
    fs::write(&pw, format!("root:x:0:0::/nonexistent-root:/bin/sh\nalice:x:1000:1000::{}:/bin/sh\nsvc:x:100:100::{}:/bin/sh\n", e.home.display(), e.home.display())).unwrap();
    std::env::set_var("KWICK_NIX_PASSWD", &pw);
    let rows: Vec<Vec<String>> = ix::tsv_all(None).iter().map(|l| l.split('\t').map(|s| s.to_string()).collect()).collect();
    std::env::remove_var("KWICK_NIX_PASSWD");
    assert_eq!(rows.len(), 2);
    let hello = rows.iter().find(|r| r[1] == "hello").unwrap();
    assert_eq!(&hello[..5], &["nix", "hello", "2.12.2", "2.12.3", "0"]);
    assert!(hello[5].contains("(alice)"));
    let ssl = rows.iter().find(|r| r[1] == "oldssl").unwrap();
    assert_eq!(ssl[6], "1");
    assert!(rows.iter().all(|r| r.len() == 7));
}

#[test]
fn channel_download_and_unchanged_revision() {
    let _g = ENV.lock().unwrap_or_else(|e| e.into_inner());
    if ix::py::which("curl", "/usr/local/bin:/usr/bin:/bin").is_none() {
        return;
    }
    let e = setup("chan", "x86_64");
    let rel = e.tmp.join("releases").join("nixos-26.05.1.abc");
    fs::create_dir_all(&rel).unwrap();
    fs::write(rel.join("packages.json.br"), brotli_store(&fs::read(&e.fixture).unwrap())).unwrap();
    fs::write(rel.join("git-revision"), format!("{}\n", "b".repeat(40))).unwrap();
    let chan = e.tmp.join("channels");
    fs::create_dir_all(chan.join("nixos-26.05")).unwrap();
    fs::copy(rel.join("git-revision"), chan.join("nixos-26.05").join("git-revision")).unwrap();
    fs::copy(rel.join("packages.json.br"), chan.join("nixos-26.05").join("packages.json.br")).unwrap();
    std::env::set_var("KWICK_NIX_CHANNELS", format!("file://{}", chan.display()));
    let r = ix::build(false, None, None);
    let r2 = ix::build(false, None, None);
    std::env::remove_var("KWICK_NIX_CHANNELS");
    let r = r.unwrap();
    assert_eq!((r["ok"].clone(), r["changed"].clone(), r["revision"].clone()), (json!(true), json!(true), json!("b".repeat(40))), "{}", r);
    assert_eq!(r2.unwrap()["changed"], json!(false));
    assert!(!e.cache.join("packages.json.br").exists());
}

#[test]
fn progress_filter() {
    let lines = [
        r#"@nix {"action":"start","id":1,"type":108,"text":"copying 3 paths"}"#,
        r#"@nix {"action":"start","id":2,"type":100,"text":"copying path hello"}"#,
        r#"@nix {"action":"result","id":2,"type":105,"fields":[50,100,1,0]}"#,
        r#"@nix {"action":"msg","level":0,"msg":"error: \u001b[31;1mboom\u001b[0m"}"#,
        r#"@nix {"action":"msg","level":3,"msg":"chatter"}"#,
        "plain line",
    ];
    let input = lines.iter().map(|l| format!("{}\n", l)).collect::<String>();
    let mut out = Vec::new();
    ix::progress(input.as_bytes(), &mut out);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("[0%] copying 3 paths"), "{}", text);
    assert!(text.contains("[50%] Downloading"), "{}", text);
    assert!(text.contains("error: boom"));
    assert!(!text.contains("chatter"));
    assert!(text.contains("plain line"));
}

#[test]
fn helpers() {
    assert!(ix::attr_ok("kdePackages.kate"));
    assert!(ix::attr_ok("hello\n"));
    assert!(!ix::attr_ok("nixpkgs#x"));
    assert!(!ix::attr_ok("../../etc"));
    assert!(!ix::attr_ok("a.b.c.d.e.f"));
    assert_eq!(ix::version_from("hello-2.12.2", "hello"), "2.12.2");
    assert_eq!(ix::version_from("foo-bar-1.0-rc1", ""), "1.0-rc1");
    assert_eq!(ix::version_from("foo", ""), "");
    assert_eq!(ix::store_name(&format!("/nix/store/{}-hello-2.12", HASH)), "hello-2.12");
    assert!(ix::newer("2.12.10", "2.12.9"));
    assert!(!ix::newer("2.12", "2.12"));
    assert_eq!(ix::clean_str("a\t\r\nb  ", 300), "a b");
    assert_eq!(ix::attr_of(&json!("legacyPackages.x86_64-linux.kdePackages.kate")), "kdePackages.kate");
}
