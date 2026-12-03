mod appstream;
mod cmds;
mod ctx;
mod ext;
mod index;
mod jobs;
mod pkgs;
mod state;
mod util;
mod yaml;

use cmds::{Fail, R};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, Write};
use std::os::unix::io::FromRawFd;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const SERVED: [&str; 12] = ["home", "sources", "browse", "search", "search-arch", "app", "installed", "updates", "job", "launch", "appearance", "state"];

fn dispatch(cmd: &str, args: &[String]) -> Option<R> {
    Some(match cmd {
        "home" => cmds::cmd_home(args),
        "sources" => cmds::cmd_sources(args),
        "browse" => cmds::cmd_browse(args),
        "search" => cmds::cmd_search(args),
        "search-arch" => cmds::cmd_search_arch(args),
        "app" => cmds::cmd_app(args),
        "installed" => cmds::cmd_installed(args),
        "updates" => cmds::cmd_updates(args),
        "job" => cmds::cmd_job(args),
        "userjob" => jobs::cmd_userjob(args),
        "launch" => jobs::cmd_launch(args),
        "refresh" => cmds::cmd_refresh(args),
        "appstream" => cmds::cmd_appstream(args),
        "appearance" => cmds::cmd_appearance(args),
        "index" => cmds::cmd_index(args),
        "state" => cmds::cmd_state(args),
        _ => return None,
    })
}

const ALL: [&str; 17] = ["home", "sources", "browse", "search", "search-arch", "app", "installed", "updates", "job", "userjob", "launch", "refresh", "appstream", "appearance", "index", "state", "serve"];

static PROTO: OnceLock<Mutex<File>> = OnceLock::new();
static BUSY: AtomicUsize = AtomicUsize::new(0);
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

fn write_line(v: &Value) {
    let mut line = util::dumps(v);
    line.push('\n');
    let p = match PROTO.get() {
        Some(p) => p,
        None => std::process::exit(0),
    };
    let mut f = p.lock().unwrap_or_else(|e| e.into_inner());
    if f.write_all(line.as_bytes()).and_then(|_| f.flush()).is_err() {
        std::process::exit(0);
    }
}

fn idle(quiet: f64) {
    loop {
        let busy = BUSY.load(Ordering::SeqCst) > 0;
        let recent = LAST.lock().unwrap_or_else(|e| e.into_inner()).map(|t| t.elapsed().as_secs_f64() < quiet).unwrap_or(false);
        if !busy && !recent {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn prewarm() {
    let steps: Vec<Box<dyn Fn()>> = vec![
        Box::new(|| {
            let _ = ctx::Ctx::new(true, None);
        }),
        Box::new(|| {
            let _ = cmds::curated();
        }),
        Box::new(|| {
            if let Ok(c) = ctx::catalog() {
                c.search();
            }
        }),
        Box::new(|| {
            let _ = pkgs::pkg_data();
        }),
        Box::new(|| {
            let _ = index::full_record("");
        }),
        Box::new(|| {
            let _ = ctx::desktop_files_now();
        }),
        Box::new(|| {
            let _ = ctx::agents_now();
        }),
        Box::new(|| {
            let _ = ctx::nix_status_now();
        }),
        Box::new(|| {
            let _ = ctx::arch_now();
        }),
        Box::new(|| {
            let _ = cmds::update_status();
        }),
        Box::new(|| {
            let _ = ctx::nix_profile_now();
        }),
        Box::new(|| {
            if index::nixmod() && index::nix_on() {
                if let Some(p) = kwick_nix_index::index_path(false) {
                    let _ = kwick_nix_index::raw(&p);
                }
            }
        }),
    ];
    for s in steps {
        idle(0.3);
        s();
    }
    idle(0.3);
    for (_, remote, _) in appstream::flatpak_sources() {
        idle(2.0);
        let _ = cmds::fp_table(&remote);
    }
}

fn req_args(v: Option<&Value>) -> Option<Vec<String>> {
    match v {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::Array(a)) => Some(a.iter().map(util::py_str).collect()),
        Some(Value::String(s)) => Some(s.chars().map(|c| c.to_string()).collect()),
        Some(Value::Object(o)) => Some(o.keys().cloned().collect()),
        Some(Value::Bool(false)) => Some(Vec::new()),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Some(Vec::new()),
        _ => None,
    }
}

fn serve_req(req: &util::Obj, cancel: Arc<AtomicBool>) {
    let rid = req.get("id").cloned().unwrap_or(Value::Null);
    let cmd = match req.get("cmd") {
        Some(v) if util::truthy(v) => util::py_str(v),
        _ => String::new(),
    };
    let args = match req_args(req.get("args")) {
        Some(a) => a,
        None => return,
    };
    state::set_cancel(Some(cancel));
    let mut rc = 0;
    let res = if cmd == "invalidate" {
        state::forget(&args);
        json!({"ok": true})
    } else if cmd == "ping" {
        json!({"ok": true, "pid": std::process::id()})
    } else if SERVED.contains(&cmd.as_str()) {
        match dispatch(&cmd, &args) {
            Some(Ok(v)) => v,
            Some(Err(Fail::Cancelled)) => {
                state::set_cancel(None);
                write_line(&json!({"id": rid, "cancelled": true}));
                return;
            }
            Some(Err(Fail::Err(e))) => {
                rc = 1;
                json!({"error": e})
            }
            None => {
                rc = 2;
                json!({"error": format!("unknown command {}", cmd)})
            }
        }
    } else {
        rc = 2;
        json!({"error": format!("unknown command {}", cmd)})
    };
    state::set_cancel(None);
    write_line(&json!({"id": rid, "rc": rc, "out": res}));
    let save = req.get("save").map(util::truthy).unwrap_or(false);
    if save && rc == 0 && ["appearance", "sources", "home"].contains(&cmd.as_str()) && args.is_empty() {
        if let Value::Object(o) = &res {
            if !o.get("error").map(util::truthy).unwrap_or(false) {
                let c = &state::cfg().cache;
                if util::makedirs(c).is_ok() {
                    let _ = index::write_json(&util::join(c, &format!("ui-{}.json", cmd)), &res);
                }
            }
        }
    }
}

fn serve(args: &[String]) -> ! {
    state::set_serving(true);
    let proto = unsafe {
        let fd = libc::dup(1);
        if fd < 0 {
            std::process::exit(0);
        }
        let null = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR);
        if null >= 0 {
            libc::dup2(null, 1);
            libc::close(null);
        }
        File::from_raw_fd(fd)
    };
    let _ = PROTO.set(Mutex::new(proto));
    if !args.iter().any(|a| a == "--no-prewarm") {
        std::thread::spawn(prewarm);
    }
    let mut groups: HashMap<String, Arc<AtomicBool>> = HashMap::new();
    let stdin = std::io::stdin();
    let mut lock = stdin.lock();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match lock.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let req = match serde_json::from_str::<Value>(&String::from_utf8_lossy(&buf)) {
            Ok(Value::Object(o)) => o,
            _ => continue,
        };
        let g = req.get("group").filter(|v| util::truthy(v)).map(util::dumps);
        if req.get("cmd").and_then(|v| v.as_str()) == Some("cancel") {
            if let Some(g) = g {
                if let Some(old) = groups.remove(&g) {
                    old.store(true, Ordering::SeqCst);
                }
            }
            continue;
        }
        let cancel = Arc::new(AtomicBool::new(req.get("cancel").map(util::truthy).unwrap_or(false)));
        if let Some(g) = g {
            if let Some(old) = groups.get(&g) {
                old.store(true, Ordering::SeqCst);
            }
            groups.insert(g, cancel.clone());
        }
        BUSY.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            serve_req(&req, cancel);
            BUSY.fetch_sub(1, Ordering::SeqCst);
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        });
    }
    std::process::exit(0);
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if argv.is_empty() || !ALL.contains(&argv[0].as_str()) {
        let mut names = ALL.to_vec();
        names.sort();
        eprint!("usage: backend {{{}}} [args]\n", names.join("|"));
        std::process::exit(2);
    }
    let cmd = argv[0].as_str();
    let args = &argv[1..];
    if cmd == "serve" {
        serve(args);
    }
    let (v, rc) = match dispatch(cmd, args) {
        Some(Ok(v)) => (v, 0),
        Some(Err(Fail::Err(e))) => (json!({"error": e}), 1),
        Some(Err(Fail::Cancelled)) => (json!({"error": "Cancelled: "}), 1),
        None => (json!({"error": "unknown"}), 2),
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", util::dumps(&v));
    let _ = out.flush();
    drop(out);
    std::process::exit(rc);
}
