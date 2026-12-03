use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::hash::hash_file;
use crate::paths::{basename, local_path, lossy, to_path, Local};
use crate::sums::{checks_for, label, Check, Hashes, ALGOS};

const WRITE_EVERY: Duration = Duration::from_millis(100);

pub struct Entry {
    pub arg: String,
    pub path: String,
    pub fs: Vec<u8>,
    pub name: String,
    pub size: u64,
    pub done: u64,
    pub state: &'static str,
    pub error: String,
    pub hashes: Hashes,
    pub checks: Vec<Check>,
    pub kind: Option<&'static str>,
}

impl Entry {
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("arg".into(), json!(self.arg));
        m.insert("path".into(), json!(self.path));
        m.insert("name".into(), json!(self.name));
        m.insert("size".into(), json!(self.size));
        m.insert("done".into(), json!(self.done));
        m.insert("state".into(), json!(self.state));
        m.insert("error".into(), json!(self.error));
        let mut h = Map::new();
        for (a, v) in &self.hashes {
            h.insert(a.to_string(), json!(v));
        }
        m.insert("hashes".into(), Value::Object(h));
        m.insert("checks".into(), Value::Array(self.checks.iter().map(Check::to_value).collect()));
        if let Some(k) = self.kind {
            m.insert("kind".into(), json!(k));
        }
        Value::Object(m)
    }

    pub fn fs_path(&self) -> PathBuf {
        to_path(&self.fs)
    }
}

pub fn strerror(code: i32) -> String {
    let s = io::Error::from_raw_os_error(code).to_string();
    match s.rfind(" (os error ") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

pub fn reason(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::EACCES) | Some(libc::EPERM) => "You don\u{2019}t have permission to read this file.".into(),
        Some(libc::ENOENT) => "The file no longer exists.".into(),
        Some(libc::EISDIR) => "Folders don\u{2019}t have a checksum.".into(),
        Some(n) => {
            let s = strerror(n);
            let s = if s.is_empty() { "The file can\u{2019}t be read.".to_string() } else { s };
            format!("{}.", s.trim_end_matches('.'))
        }
        None => {
            let s = e.to_string();
            let s = if s.is_empty() { "The file can\u{2019}t be read.".to_string() } else { s };
            format!("{}.", s.trim_end_matches('.'))
        }
    }
}

pub fn describe(arg: &[u8]) -> Entry {
    let arg_s = lossy(arg);
    let local = local_path(arg);
    let shown = match &local {
        Local::Path(p) if !p.is_empty() => lossy(p),
        _ => arg_s.clone(),
    };
    let base = basename(shown.trim_end_matches('/'));
    let name = if base.is_empty() { shown.clone() } else { base.to_string() };
    let mut e = Entry {
        arg: arg_s,
        path: shown,
        fs: Vec::new(),
        name,
        size: 0,
        done: 0,
        state: "waiting",
        error: String::new(),
        hashes: Vec::new(),
        checks: Vec::new(),
        kind: None,
    };
    let p = match local {
        Local::Remote => {
            e.state = "skipped";
            e.error = "Only files on this computer can be checked.".into();
            return e;
        }
        Local::Path(p) => p,
    };
    e.fs = p;
    match fs::metadata(e.fs_path()) {
        Err(err) => {
            e.state = "skipped";
            e.error = if err.raw_os_error() == Some(libc::ENOENT) || e.fs.is_empty() { "The file no longer exists.".into() } else { reason(&err) };
        }
        Ok(m) if m.is_dir() => {
            e.state = "skipped";
            e.kind = Some("folder");
            e.error = "Folders don\u{2019}t have a checksum. Select the files inside it instead.".into();
        }
        Ok(m) if !m.is_file() => {
            e.state = "skipped";
            e.error = "Not a regular file.".into();
        }
        Ok(m) => e.size = m.size(),
    }
    e
}

pub struct Job {
    pub files: Vec<Entry>,
    pub state_path: Option<PathBuf>,
    pub total: u64,
    pub finished: bool,
    last: Option<Instant>,
}

fn tmp_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let mut x = t ^ ((std::process::id() as u64) << 32) ^ N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    const A: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let mut s = String::new();
    for _ in 0..8 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.push(A[(x % A.len() as u64) as usize] as char);
    }
    s
}

pub fn unique_in(dir: &Path, prefix: &str, mut make: impl FnMut(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    loop {
        let p = dir.join(format!("{}{}", prefix, tmp_name()));
        match make(&p) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
            Ok(()) => return Ok(p),
        }
    }
}

impl Job {
    pub fn new(args: &[Vec<u8>], state_path: Option<PathBuf>) -> Job {
        let files: Vec<Entry> = args.iter().map(|a| describe(a)).collect();
        let total = files.iter().map(|f| f.size).sum();
        Job { files, state_path, total, finished: false, last: None }
    }

    pub fn snapshot(&self) -> Value {
        let algos: Vec<Value> = ALGOS.iter().map(|(a, l)| json!({"id": a, "label": l})).collect();
        let mut m = Map::new();
        m.insert("algos".into(), Value::Array(algos));
        m.insert("files".into(), Value::Array(self.files.iter().map(Entry::to_value).collect()));
        m.insert("total".into(), json!(self.total));
        m.insert("done".into(), json!(self.files.iter().map(|f| f.done).sum::<u64>()));
        m.insert("finished".into(), json!(self.finished));
        Value::Object(m)
    }

    pub fn write(&mut self, force: bool) {
        let Some(state) = self.state_path.clone() else { return };
        let now = Instant::now();
        if !force && self.last.is_some_and(|l| now.duration_since(l) < WRITE_EVERY) {
            return;
        }
        self.last = Some(now);
        let dir = state.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let data = serde_json::to_vec(&self.snapshot()).unwrap_or_default();
        let mut file = None;
        let Ok(tmp) = unique_in(&dir, ".tmp-", |p| {
            file = Some(fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(p)?);
            Ok(())
        }) else {
            return;
        };
        let ok = file.map(|mut f| f.write_all(&data).is_ok()).unwrap_or(false);
        if !ok || fs::rename(&tmp, &state).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }

    pub fn run(&mut self, cancelled: &dyn Fn() -> bool) -> bool {
        for i in 0..self.files.len() {
            if self.files[i].state != "waiting" {
                continue;
            }
            if cancelled() {
                return false;
            }
            self.files[i].state = "hashing";
            self.write(true);
            let path = self.files[i].fs_path();
            let res = {
                let me = &mut *self;
                hash_file(&path, &mut |n| {
                    me.files[i].done = n;
                    me.write(false);
                }, cancelled)
            };
            let hashes = match res {
                Err(e) => {
                    let f = &mut self.files[i];
                    f.state = "error";
                    f.error = reason(&e);
                    f.done = f.size;
                    self.write(true);
                    continue;
                }
                Ok(None) => return false,
                Ok(Some(h)) => h,
            };
            let f = &mut self.files[i];
            f.state = "done";
            f.done = f.done.max(f.size);
            f.checks = checks_for(&f.fs, &hashes, None);
            f.hashes = hashes;
            self.write(true);
        }
        self.finished = true;
        self.write(true);
        true
    }
}

pub fn labels_width() -> usize {
    ALGOS.iter().map(|(_, l)| l.len()).max().unwrap_or(0)
}

pub fn print_text(job: &Job, out: &mut String) -> i32 {
    let mut code = 0;
    let width = labels_width();
    for (i, f) in job.files.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&f.path);
        out.push('\n');
        if f.state != "done" {
            out.push_str(&format!("  {}\n", f.error));
            code = 1;
            continue;
        }
        for (a, l) in ALGOS {
            let h = f.hashes.iter().find(|(k, _)| *k == a).map(|(_, v)| v.as_str()).unwrap_or("");
            out.push_str(&format!("  {:<w$}  {}\n", l, h, w = width));
        }
        for c in &f.checks {
            out.push_str(&format!("  {} {}: {} {}\n", if c.ok { "OK" } else { "FAILED" }, c.source, label(c.algo), if c.ok { "matches" } else { "does not match" }));
            if !c.ok {
                code = 1;
            }
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sums::{expected_from, match_expected};

    struct Dir(PathBuf);

    impl Dir {
        fn new(tag: &str) -> Dir {
            let base = std::env::temp_dir();
            let p = unique_in(&base, &format!("kwick-checksums-{}-", tag), |p| fs::create_dir(p)).unwrap();
            Dir(p)
        }
        fn write(&self, name: &str, data: &[u8]) -> PathBuf {
            let p = self.0.join(name);
            fs::write(&p, data).unwrap();
            p
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn data() -> Vec<u8> {
        b"KwickOS checksum test\n".repeat(100000)
    }

    fn digests(d: &[u8]) -> Hashes {
        crate::hash::hash_stream(&mut io::Cursor::new(d.to_vec()), None, &mut |_| {}, &|| false).unwrap().unwrap()
    }

    fn h<'a>(hs: &'a Hashes, a: &str) -> &'a str {
        hs.iter().find(|(k, _)| *k == a).unwrap().1.as_str()
    }

    fn checks(path: &Path, d: &Hashes) -> Vec<(String, &'static str, bool)> {
        let b = path.as_os_str().to_string_lossy().into_owned();
        let mut v: Vec<_> = checks_for(b.as_bytes(), d, None).into_iter().map(|c| (c.source, c.algo, c.ok)).collect();
        v.sort();
        v
    }

    fn sib(files: &[(&str, String)]) -> Vec<(String, &'static str, bool)> {
        let dir = Dir::new("test");
        let bytes = data();
        let path = dir.write("disk image.iso", &bytes);
        for (n, t) in files {
            dir.write(n, t.as_bytes());
        }
        checks(&path, &digests(&bytes))
    }

    fn s(v: &[(&str, &'static str, bool)]) -> Vec<(String, &'static str, bool)> {
        let mut out: Vec<_> = v.iter().map(|(a, b, c)| (a.to_string(), *b, *c)).collect();
        out.sort();
        out
    }

    #[test]
    fn siblings() {
        let d = digests(&data());
        assert_eq!(sib(&[("notes.txt", "hello".into())]), s(&[]));
        assert_eq!(sib(&[("SHA256SUMS", format!("{} *disk image.iso\n{}  other.iso\n", h(&d, "sha256"), "1".repeat(64)))]), s(&[("SHA256SUMS", "sha256", true)]));
        assert_eq!(
            sib(&[("Fedora-CHECKSUM", format!("# disk image.iso: 1 bytes\nSHA256 (disk image.iso) = {}\nSHA512 (disk image.iso) = {}\n", h(&d, "sha256"), "f".repeat(128)))]),
            s(&[("Fedora-CHECKSUM", "sha256", true), ("Fedora-CHECKSUM", "sha512", false)])
        );
        assert_eq!(
            sib(&[("disk image.iso.sha256", format!("{}\n", h(&d, "sha256").to_uppercase())), ("disk image.iso.md5", format!("{}\n", "0".repeat(32)))]),
            s(&[("disk image.iso.md5", "md5", false), ("disk image.iso.sha256", "sha256", true)])
        );
        assert_eq!(
            sib(&[("disk image.iso.sha3-512", format!("{}  disk image.iso\n", h(&d, "sha3_512"))), ("B2SUMS", format!("{}  disk image.iso\n", h(&d, "blake2b")))]),
            s(&[("B2SUMS", "blake2b", true), ("disk image.iso.sha3-512", "sha3_512", true)])
        );
        assert_eq!(sib(&[("checksums.txt", format!("{}  disk image.iso\n", h(&d, "sha3_256")))]), s(&[("checksums.txt", "sha3_256", true)]));
        let signed = format!("-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA512\n\n{}  disk image.iso\n-----BEGIN PGP SIGNATURE-----\nabc\n-----END PGP SIGNATURE-----\n", h(&d, "sha512"));
        assert_eq!(sib(&[("SHA512SUMS.asc", signed)]), s(&[("SHA512SUMS.asc", "sha512", true)]));
        assert_eq!(sib(&[("SHA256SUMS", format!("{}  ./disk image.iso\n{}  old/disk image.iso\n", h(&d, "sha256"), "2".repeat(64)))]), s(&[("SHA256SUMS", "sha256", true)]));
        assert_eq!(sib(&[("other.sha256", format!("{}\n", h(&d, "sha256")))]), s(&[]));
        assert_eq!(sib(&[("SHA256SUMS", format!("\\{}  disk\\\\image.iso\n", h(&d, "sha256")))]), s(&[]));
    }

    #[test]
    fn dedicated_bare_needs_one_line() {
        let v = expected_from(b"/x/a.iso.sha256", b"/x/a.iso", Some(&format!("{}\n{}\n", "a".repeat(64), "b".repeat(64))));
        assert!(v.is_empty());
        let v = expected_from(b"/x/a.iso.sha256", b"/x/a.iso", Some(&format!("- {}\n", "A".repeat(64))));
        assert_eq!(v, vec![(Some("sha256"), "a".repeat(64))]);
    }

    #[test]
    fn job_files_folders_missing_and_state() {
        let dir = Dir::new("job");
        let f = dir.write("a.bin", b"abc");
        fs::create_dir(dir.0.join("folder")).unwrap();
        let state = dir.0.join("state.json");
        let b = |p: PathBuf| p.into_os_string().into_encoded_bytes();
        let args = vec![b(f), b(dir.0.join("folder")), b(dir.0.join("gone")), b"sftp://host/x".to_vec()];
        let mut job = Job::new(&args, Some(state.clone()));
        assert!(job.run(&|| false));
        let snap: Value = serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        assert_eq!(snap["finished"], json!(true));
        let states: Vec<&str> = snap["files"].as_array().unwrap().iter().map(|f| f["state"].as_str().unwrap()).collect();
        assert_eq!(states, ["done", "skipped", "skipped", "skipped"]);
        assert_eq!(snap["files"][0]["hashes"]["sha256"], json!("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(snap["files"][1]["kind"], json!("folder"));
        assert_eq!(snap["files"][2]["error"], json!("The file no longer exists."));
        assert_eq!(snap["files"][3]["error"], json!("Only files on this computer can be checked."));
        assert_eq!(snap["done"], snap["total"]);
        let keys: Vec<&String> = snap["files"][1].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["arg", "path", "name", "size", "done", "state", "error", "hashes", "checks", "kind"]);
        let ids: Vec<&str> = snap["algos"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ALGOS.iter().map(|(a, _)| *a).collect::<Vec<_>>());
        assert!(fs::read_dir(&dir.0).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with(".tmp-")));
        let r = match_expected(&format!(" {} ", "3A985DA74FE225B2045C172D6BD390BD855F086E3E9D525B46BFE24511431532"), snap["files"].as_array().unwrap());
        assert_eq!(serde_json::to_string(&r).unwrap(), "{\"status\":\"match\",\"algo\":\"sha3_256\",\"label\":\"SHA3-256\",\"file\":0,\"name\":\"a.bin\",\"value\":\"3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532\"}");
    }

    #[test]
    fn cancelled_job_is_not_finished() {
        let dir = Dir::new("cancel");
        let f = dir.write("a.bin", &data());
        let mut job = Job::new(&[f.into_os_string().into_encoded_bytes()], None);
        assert!(!job.run(&|| true));
        assert!(!job.finished);
    }

    #[test]
    fn unreadable_file_reports_error() {
        let dir = Dir::new("perm");
        let f = dir.write("a.bin", b"x");
        let mut job = Job::new(&[f.into_os_string().into_encoded_bytes()], None);
        let _ = fs::remove_file(dir.0.join("a.bin"));
        assert!(job.run(&|| false));
        assert_eq!((job.files[0].state, job.files[0].error.as_str(), job.files[0].done), ("error", "The file no longer exists.", 1));
    }

    #[test]
    fn reasons() {
        assert_eq!(reason(&io::Error::from_raw_os_error(libc::EACCES)), "You don\u{2019}t have permission to read this file.");
        assert_eq!(reason(&io::Error::from_raw_os_error(libc::ENOTDIR)), "Not a directory.");
        assert_eq!(reason(&io::Error::from_raw_os_error(libc::EIO)), "Input/output error.");
    }

    #[test]
    fn match_statuses() {
        let d = digests(&data());
        let b = digests(b"b");
        let to = |hs: &Hashes| Value::Object(hs.iter().map(|(a, v)| (a.to_string(), json!(v))).collect());
        let files = vec![json!({"name": "a.iso", "state": "done", "hashes": to(&d)}), json!({"name": "b.iso", "state": "done", "hashes": to(&b)})];
        for (a, l) in ALGOS {
            let r = match_expected(h(&d, a), &files);
            assert_eq!((r["status"].as_str(), r["algo"].as_str(), r["label"].as_str(), r["file"].as_u64()), (Some("match"), Some(a), Some(l), Some(0)));
        }
        let v = h(&d, "sha256").to_uppercase();
        let spaced: Vec<&str> = (0..64).step_by(8).map(|i| &v[i..i + 8]).collect();
        assert_eq!(match_expected(&format!("  {}\n", spaced.join(" ")), &files)["algo"], json!("sha256"));
        let m = h(&d, "md5");
        let colons: Vec<&str> = (0..32).step_by(2).map(|i| &m[i..i + 2]).collect();
        assert_eq!(match_expected(&colons.join(":"), &files)["algo"], json!("md5"));
        assert_eq!(match_expected(&format!("SHA512 (a.iso) = {}", h(&d, "sha512")), &files)["algo"], json!("sha512"));
        assert_eq!(match_expected(&format!("{}  a.iso", h(&d, "blake2b")), &files)["algo"], json!("blake2b"));
        let r = match_expected(h(&b, "sha3_512"), &files);
        assert_eq!((r["file"].as_u64(), r["name"].as_str()), (Some(1), Some("b.iso")));
        let r = match_expected(&"0".repeat(64), &files);
        assert_eq!(serde_json::to_string(&r).unwrap(), format!("{{\"status\":\"nomatch\",\"kinds\":[\"SHA-256\",\"SHA3-256\"],\"value\":\"{}\"}}", "0".repeat(64)));
        assert_eq!(match_expected("hello world", &files)["status"], json!("invalid"));
        assert_eq!(match_expected("abc123", &files)["status"], json!("invalid"));
        assert_eq!(match_expected("   ", &files)["status"], json!("empty"));
        let busy = vec![json!({"name": "c", "state": "hashing", "hashes": {}})];
        assert_eq!(match_expected(&"0".repeat(40), &busy)["status"], json!("pending"));
    }
}
