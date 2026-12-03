mod hash;
mod job;
mod paths;
mod sums;

use std::cell::RefCell;
use std::env;
use std::ffi::{CString, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{exit, Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::ser::{Formatter, PrettyFormatter, Serializer};
use serde_json::{json, Map, Value};

use job::{print_text, strerror, unique_in, Job};
use sums::match_expected;

const PROG: &str = "kwick-checksums";
const APP_ID: &str = "kwick-checksums";

const USAGE: &str = "usage: kwick-checksums [--] FILE...              the Checksums window (prints the checksums without a display)
       kwick-checksums print [--json] [--] FILE...  MD5, SHA-1, SHA-256, SHA-512, SHA3-256, SHA3-512 and BLAKE2b, checked against
                                                  checksum files next to each file (SHA256SUMS, file.sha256, ...)
       kwick-checksums compare EXPECTED [--] FILE... which algorithm and file EXPECTED matches
";

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

fn out(s: &str) {
    let mut o = io::stdout().lock();
    let _ = o.write_all(s.as_bytes());
    let _ = o.flush();
}

fn die(msg: &str, code: i32) -> ! {
    let _ = io::stderr().write_all(format!("{}: {}\n", PROG, msg).as_bytes());
    exit(code)
}

fn usage() {
    out(USAGE);
}

fn var(name: &str) -> Option<String> {
    env::var_os(name).filter(|v| !v.is_empty()).map(|v| v.to_string_lossy().into_owned())
}

fn home() -> String {
    env::var_os("HOME").map(|v| v.to_string_lossy().into_owned()).unwrap_or_else(|| "~".into())
}

fn config_dir() -> String {
    var("XDG_CONFIG_HOME").unwrap_or_else(|| paths::join(&home(), ".config"))
}

fn read(path: &str) -> Option<String> {
    String::from_utf8(fs::read(path).ok()?).ok()
}

struct PySpaced;

impl Formatter for PySpaced {
    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}

fn dump_with<F: Formatter>(v: &Value, f: F) -> String {
    let mut buf = Vec::new();
    let mut ser = Serializer::with_formatter(&mut buf, f);
    serde::Serialize::serialize(v, &mut ser).ok();
    String::from_utf8(buf).unwrap_or_default()
}

fn dump_spaced(v: &Value) -> String {
    dump_with(v, PySpaced)
}

fn dump_indent1(v: &Value) -> String {
    dump_with(v, PrettyFormatter::with_indent(b" "))
}

fn dump_compact(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

fn run(argv: &[&str], timeout: Duration) -> (i32, String) {
    let child = Command::new(argv[0]).args(&argv[1..]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let Ok(mut child) = child else { return (127, String::new()) };
    let mut so = child.stdout.take().unwrap();
    let mut se = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        let _ = tx.send(b);
    });
    thread::spawn(move || {
        let _ = io::copy(&mut se, &mut io::sink());
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return (127, String::new());
            }
        }
    };
    let left = deadline.saturating_duration_since(Instant::now());
    let Ok(b) = rx.recv_timeout(left) else { return (127, String::new()) };
    (status.code().unwrap_or(-1), String::from_utf8_lossy(&b).into_owned())
}

fn detect_layout() -> String {
    let v = read(&paths::join(&config_dir(), "kwick/layout")).unwrap_or_default();
    let v = paths::py_strip(&v);
    if matches!(v, "macos" | "windows" | "linux") { v.to_string() } else { "macos".into() }
}

fn colors() -> Value {
    let text = read(&paths::join(&config_dir(), "kwick/colors.json")).unwrap_or_default();
    if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(&text) {
        if v.get("dark").is_some_and(Value::is_object) {
            return v;
        }
    }
    let (code, o) = run(&["kwick-layout", "colors", "--json"], Duration::from_secs(3));
    if code == 0 {
        if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(&o) {
            return v;
        }
    }
    Value::Object(Map::new())
}

fn backend() -> String {
    env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| PROG.into())
}

fn window_config() -> Map<String, Value> {
    let layout = detect_layout();
    let appearance = if paths::py_strip(&read(&paths::join(&config_dir(), "kwick/appearance")).unwrap_or_default()) == "light" { "light" } else { "dark" };
    let (mut font, mut mono) = (String::new(), String::new());
    let (code, o) = run(&["kwick-fonts", "names", &layout], Duration::from_secs(3));
    if code == 0 {
        let lines: Vec<&str> = paths::splitlines(&o).into_iter().map(paths::py_strip).filter(|l| !l.is_empty()).collect();
        font = lines.first().map(|s| s.to_string()).unwrap_or_default();
        mono = lines.get(1).map(|s| s.to_string()).unwrap_or_default();
    }
    let mut m = Map::new();
    m.insert("layout".into(), json!(layout));
    m.insert("appearance".into(), json!(appearance));
    m.insert("colors".into(), colors());
    m.insert("font".into(), json!(font));
    m.insert("mono".into(), json!(mono));
    m.insert("backend".into(), json!(backend()));
    m
}

fn has_display() -> bool {
    var("WAYLAND_DISPLAY").is_some() || var("DISPLAY").is_some()
}

fn executable(p: &Path) -> bool {
    let Ok(c) = CString::new(p.as_os_str().as_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 }
}

fn which(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_else(|| OsString::from("/bin:/usr/bin"));
    for dir in path.as_bytes().split(|&b| b == b':') {
        let p = paths::to_path(&paths::join_bytes(dir, name.as_bytes()));
        if p.is_file() && executable(&p) {
            return Some(p);
        }
    }
    None
}

fn print_results(job: &Job, as_json: bool) -> i32 {
    if as_json {
        out(&format!("{}\n", dump_indent1(&job.snapshot())));
        return if job.files.iter().all(|f| f.state == "done") { 0 } else { 1 };
    }
    let mut s = String::new();
    let code = print_text(job, &mut s);
    out(&s);
    code
}

fn errno_text(e: &io::Error, path: &Path) -> String {
    match e.raw_os_error() {
        Some(n) => format!("[Errno {}] {}: '{}'", n, strerror(n), path.display()),
        None => e.to_string(),
    }
}

extern "C" fn on_interrupt(_: libc::c_int) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

fn open_window(args: &[Vec<u8>]) -> i32 {
    let data = var("KWICK_CHECKSUMS_DATA").unwrap_or_else(|| "/usr/share/kwick/checksums".into());
    let app = PathBuf::from(var("KWICK_SETTINGS_APP").unwrap_or_else(|| "/usr/lib/kwick/kwick-settings-app".into()));
    let view = PathBuf::from(paths::join(&data, "Checksums.qml"));
    let qml = which("qml6").or_else(|| which("qml"));
    let app_ok = executable(&app);
    if !view.exists() || !(qml.is_some() || app_ok) || !has_display() {
        let mut job = Job::new(args, None);
        job.run(&|| false);
        return print_results(&job, false);
    }
    let runtime = var("XDG_RUNTIME_DIR").or_else(|| var("TMPDIR")).unwrap_or_else(|| "/tmp".into());
    let base = PathBuf::from(paths::join(&runtime, "kwick-checksums"));
    if let Err(e) = fs::DirBuilder::new().recursive(true).mode(0o700).create(&base) {
        die(&format!("cannot create a state directory: {}", errno_text(&e, &base)), 1);
    }
    let state_dir = match unique_in(&base, "job-", |p| fs::DirBuilder::new().mode(0o700).create(p)) {
        Ok(d) => d,
        Err(e) => die(&format!("cannot create a state directory: {}", errno_text(&e, &base)), 1),
    };
    let state = state_dir.join("state.json");
    let mut job = Job::new(args, Some(state.clone()));
    job.write(true);
    let mut cfg = window_config();
    cfg.insert("state".into(), json!(state.to_string_lossy()));
    cfg.insert("count".into(), json!(job.files.len()));
    let payload = dump_compact(&Value::Object(cfg));
    let style = env::var_os("KWICK_CHECKSUMS_STYLE").unwrap_or_else(|| env::var_os("QT_QUICK_CONTROLS_STYLE").unwrap_or_default());
    let mut cmd;
    if app_ok {
        cmd = Command::new(&app);
        cmd.env("KWICK_APP_ID", APP_ID).env("KWICK_APP_NAME", "Checksums").env("KWICK_APP_ICON", APP_ID).env("KWICK_APP_QML", &view);
        cmd.arg("--").arg(&payload);
    } else {
        cmd = Command::new(qml.as_ref().unwrap());
        cmd.arg(&view).arg("--").arg(&payload);
    }
    cmd.env("KWICK_CHECKSUMS_STYLE", style).env("QT_QUICK_CONTROLS_STYLE", "Basic").env("QML_XHR_ALLOW_FILE_READ", "1");
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        libc::signal(libc::SIGINT, on_interrupt as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
    let win: Child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_dir_all(&state_dir);
            let prog = if app_ok { app.clone() } else { qml.clone().unwrap() };
            die(&format!("cannot open the window: {}", errno_text(&e, &prog)), 1);
        }
    };
    let win = RefCell::new(win);
    let gone = || matches!(win.borrow_mut().try_wait(), Ok(Some(_)) | Err(_));
    job.run(&|| INTERRUPTED.load(Ordering::SeqCst) || gone());
    loop {
        if INTERRUPTED.load(Ordering::SeqCst) {
            unsafe {
                libc::kill(win.borrow().id() as libc::pid_t, libc::SIGTERM);
            }
            break;
        }
        if gone() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = fs::remove_dir_all(&state_dir);
    0
}

fn cmd_match(args: &[Vec<u8>]) -> i32 {
    if args.len() < 2 || args[1] != b"--" {
        die("usage: kwick-checksums match STATE -- TEXT", 2);
    }
    let files = fs::read(paths::to_path(&args[0]))
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("files").cloned())
        .and_then(|v| match v {
            Value::Array(a) => Some(a),
            _ => None,
        })
        .unwrap_or_default();
    let text: Vec<String> = args[2..].iter().map(|a| paths::lossy(a)).collect();
    out(&format!("{}\n", dump_compact(&match_expected(&text.join(" "), &files))));
    0
}

fn split_files(args: &[Vec<u8>]) -> &[Vec<u8>] {
    if args.first().is_some_and(|a| a == b"--") { &args[1..] } else { args }
}

fn main_args(argv: &[Vec<u8>]) -> i32 {
    let cmd = argv.first().map(|a| a.as_slice()).unwrap_or(b"");
    if argv.is_empty() || matches!(cmd, b"-h" | b"--help" | b"help") {
        usage();
        return if argv.is_empty() { 2 } else { 0 };
    }
    match cmd {
        b"--" => {
            if argv.len() > 1 {
                open_window(&argv[1..])
            } else {
                usage();
                2
            }
        }
        b"open" => open_window(split_files(&argv[1..])),
        b"print" => {
            let rest = &argv[1..];
            let as_json = rest.first().is_some_and(|a| a == b"--json");
            let files = split_files(if as_json { &rest[1..] } else { rest });
            if files.is_empty() {
                usage();
                return 2;
            }
            let mut job = Job::new(files, None);
            job.run(&|| false);
            print_results(&job, as_json)
        }
        b"compare" => {
            if argv.len() < 3 {
                usage();
                return 2;
            }
            let mut job = Job::new(split_files(&argv[2..]), None);
            job.run(&|| false);
            let files: Vec<Value> = job.files.iter().map(|f| f.to_value()).collect();
            let r = match_expected(&paths::lossy(&argv[1]), &files);
            match r["status"].as_str() {
                Some("match") => {
                    let i = r["file"].as_u64().unwrap_or(0) as usize;
                    out(&format!("{} matches the {} of {}\n", r["value"].as_str().unwrap_or(""), r["label"].as_str().unwrap_or(""), job.files[i].path));
                    0
                }
                Some("invalid") => {
                    out("not a checksum\n");
                    1
                }
                _ => {
                    out("no match\n");
                    1
                }
            }
        }
        b"match" => cmd_match(&argv[1..]),
        b"config" => {
            out(&format!("{}\n", dump_spaced(&Value::Object(window_config()))));
            0
        }
        _ => open_window(argv),
    }
}

fn main() {
    let argv: Vec<Vec<u8>> = env::args_os().skip(1).map(|a| a.into_vec()).collect();
    exit(main_args(&argv))
}
