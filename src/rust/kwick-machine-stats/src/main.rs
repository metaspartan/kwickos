mod apps;
mod gpu;
mod json;
mod parse;
mod procs;
mod sampler;
mod sysinfo;
#[cfg(test)]
mod testutil;
mod util;

use apps::{run_capture, Names};
use json::{oget, own, parse, put, set_st, st, Obj, V};
use parse::{parse_pid_stat, PF_KTHREAD};
use sampler::{Sampler, View};
use util::{env_nonempty, env_or, home, join, jn, monotonic, py_int, read, read_str, which};

const PROG: &str = "kwick-machine-stats";
const INTERVALS: [f64; 4] = [0.5, 1.0, 2.0, 5.0];

struct Env {
    proc: String,
    sys: String,
    force_quit: String,
    config: String,
}

fn env() -> Env {
    let home = home();
    Env {
        proc: env_or("KWICK_PROC", "/proc"),
        sys: env_or("KWICK_SYS", "/sys"),
        force_quit: env_or("KWICK_FORCE_QUIT", "/usr/bin/kwick-force-quit"),
        config: env_nonempty("XDG_CONFIG_HOME").unwrap_or_else(|| join(&home, ".config")),
    }
}

fn write_all(fd: i32, mut b: &[u8]) -> bool {
    while !b.is_empty() {
        let n = unsafe { libc::write(fd, b.as_ptr() as *const libc::c_void, b.len()) };
        if n < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return false;
        }
        b = &b[n as usize..];
    }
    true
}

fn print(s: &str) {
    let mut b = Vec::with_capacity(s.len() + 1);
    b.extend_from_slice(s.as_bytes());
    b.push(b'\n');
    if !write_all(1, &b) {
        std::process::exit(1);
    }
}

fn eprint(s: &str) {
    write_all(2, s.as_bytes());
}

fn same_process(pid: i64, start: &str, proc: &str) -> bool {
    let text = match read(&jn(&[proc, &pid.to_string(), "stat"])) {
        Some(t) => t,
        None => return false,
    };
    match parse_pid_stat(text.as_bytes()) {
        Some(s) => s.start.to_string() == start && s.flags & PF_KTHREAD == 0,
        None => false,
    }
}

enum Pid {
    Num(i64),
    Huge(bool),
    Bad,
}

fn pid_of(v: &V) -> Pid {
    let from_str = |s: &str| -> Pid {
        if let Some(i) = py_int(s) {
            return Pid::Num(i);
        }
        let t = util::strip(s);
        let (neg, body) = match t.as_bytes().first() {
            Some(b'-') => (true, &t[1..]),
            Some(b'+') => (false, &t[1..]),
            _ => (false, t),
        };
        if !body.is_empty() && body.bytes().all(|c| c.is_ascii_digit() || c == b'_') && !body.starts_with('_') && !body.ends_with('_') && !body.contains("__") {
            Pid::Huge(neg)
        } else {
            Pid::Bad
        }
    };
    match v {
        V::Int(i) => Pid::Num(*i),
        V::Bool(b) => Pid::Num(*b as i64),
        V::Float(f) if f.is_finite() => {
            let t = f.trunc();
            if t.abs() < 9.2e18 {
                Pid::Num(t as i64)
            } else {
                Pid::Huge(t < 0.0)
            }
        }
        V::Big(s) => from_str(s),
        V::Str(s) => from_str(s.as_str()),
        _ => Pid::Bad,
    }
}

fn send_signal(pid: &V, start: &str, force: bool, proc: &str, me: i64) -> String {
    let pid = match pid_of(pid) {
        Pid::Num(p) => p,
        Pid::Huge(neg) => {
            return if neg { "This process can’t be ended.".into() } else { String::new() };
        }
        Pid::Bad => return "That process could not be found.".into(),
    };
    if pid <= 1 || pid == me {
        return "This process can’t be ended.".into();
    }
    if !same_process(pid, start, proc) {
        return String::new();
    }
    if pid > i32::MAX as i64 {
        return String::new();
    }
    let rc = unsafe { libc::kill(pid as i32, if force { libc::SIGKILL } else { libc::SIGTERM }) };
    if rc == 0 {
        return String::new();
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::ESRCH) => String::new(),
        Some(libc::EPERM) => "perm".into(),
        Some(code) => {
            let m = unsafe { std::ffi::CStr::from_ptr(libc::strerror(code)) }.to_string_lossy().into_owned();
            format!("{}.", m.trim_end_matches('.'))
        }
        None => "Error.".into(),
    }
}

fn appearance(config: &str) -> Obj {
    let layout = read_str(&jn(&[config, "kwick", "layout"]));
    let layout = if ["macos", "windows", "linux"].contains(&layout.as_str()) { layout } else { "macos".into() };
    let look = if read_str(&jn(&[config, "kwick", "appearance"])) == "light" { "light" } else { "dark" };
    let colors = match parse(&read(&jn(&[config, "kwick", "colors.json"])).unwrap_or_default()) {
        Some(V::Obj(o)) => V::Obj(o),
        _ => V::Obj(Vec::new()),
    };
    let mut o: Obj = Vec::new();
    put(&mut o, "layout", own(layout));
    put(&mut o, "appearance", st(look));
    put(&mut o, "colors", colors);
    o
}

struct Server {
    sampler: Sampler,
    env: Env,
    interval: f64,
    view: View,
    buf: Vec<u8>,
    running: bool,
    kick: bool,
    out: Vec<u8>,
    me: i64,
}

impl Server {
    fn emit(&mut self, obj: &V) {
        self.out.clear();
        json::write(&mut self.out, obj, None, 0);
        self.out.push(b'\n');
        if !write_all(1, &self.out) {
            self.running = false;
        }
    }

    fn handle(&mut self, line: &str) {
        let req = match parse(line) {
            Some(V::Obj(o)) => o,
            _ => return,
        };
        let cmd = oget(&req, "cmd").and_then(|c| c.as_str()).unwrap_or("").to_string();
        match cmd.as_str() {
            "interval" => {
                let v = match oget(&req, "value") {
                    Some(V::Int(i)) => *i as f64,
                    Some(V::Bool(b)) => *b as i64 as f64,
                    Some(V::Float(f)) => *f,
                    Some(V::Big(s)) => s.parse::<f64>().unwrap_or(f64::NAN),
                    Some(V::Str(s)) => match util::py_float(s.as_str()) {
                        Some(f) => f,
                        None => return,
                    },
                    _ => return,
                };
                if INTERVALS.contains(&v) {
                    self.interval = v;
                }
            }
            "view" => {
                for k in ["procs", "gpu", "gpuprocs", "io", "detail", "battery"] {
                    if let Some(v) = oget(&req, k) {
                        let b = v.truthy();
                        match k {
                            "procs" => self.view.procs = b,
                            "gpu" => self.view.gpu = b,
                            "gpuprocs" => self.view.gpuprocs = b,
                            "io" => self.view.io = b,
                            "detail" => self.view.detail = b,
                            _ => self.view.battery = b,
                        }
                    }
                }
                if self.view.procs {
                    if let Some(n) = self.sampler.procs.names.as_mut() {
                        if !n.started {
                            n.started = true;
                            n.start();
                        }
                    }
                }
                self.view.refresh = true;
                self.kick = true;
            }
            "signal" => {
                let force = oget(&req, "force").is_some_and(|v| v.truthy());
                let mut results: Vec<V> = Vec::new();
                let mut any_perm = false;
                let mut first_err = String::new();
                if let Some(V::Arr(targets)) = oget(&req, "targets") {
                    for t in targets {
                        let pair = match t {
                            V::Arr(a) if a.len() == 2 => a,
                            _ => continue,
                        };
                        let err = send_signal(&pair[0], &pair[1].py_str(), force, &self.sampler.proc, self.me);
                        let perm = err == "perm";
                        let e = if perm { String::new() } else { err };
                        any_perm |= perm;
                        if first_err.is_empty() && !e.is_empty() {
                            first_err = e.clone();
                        }
                        let mut o: Obj = Vec::new();
                        put(&mut o, "pid", pair[0].clone());
                        put(&mut o, "error", own(e));
                        put(&mut o, "perm", V::Bool(perm));
                        results.push(V::Obj(o));
                    }
                }
                let mut o: Obj = Vec::new();
                put(&mut o, "type", st("signal"));
                put(&mut o, "id", oget(&req, "id").cloned().unwrap_or(V::Null));
                put(&mut o, "force", V::Bool(force));
                put(&mut o, "results", V::Arr(results));
                put(&mut o, "perm", V::Bool(any_perm));
                put(&mut o, "error", own(first_err));
                self.emit(&V::Obj(o));
            }
            "battery-history" => self.battery_history(),
            "appearance" => {
                let mut o = appearance(&self.env.config);
                put(&mut o, "type", st("appearance"));
                self.emit(&V::Obj(o));
            }
            "quit" => self.running = false,
            _ => {}
        }
    }

    fn battery_history(&mut self) {
        let exe = which("kwick-power");
        let mut h = V::Null;
        if let (Some(exe), false) = (exe, self.sampler.bats.is_empty()) {
            if let Some((0, out)) = run_capture(&[&exe, "history", "--hours", "24", "--json"], 10.0) {
                h = parse(&out).unwrap_or(V::Null);
            }
        }
        let mut o: Obj = Vec::new();
        put(&mut o, "type", st("battery-history"));
        put(&mut o, "history", h);
        self.emit(&V::Obj(o));
    }

    fn read_input(&mut self) {
        let mut tmp = [0u8; 65536];
        let n = unsafe { libc::read(0, tmp.as_mut_ptr() as *mut libc::c_void, tmp.len()) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock {
            return;
        }
        if n <= 0 {
            self.running = false;
            return;
        }
        self.buf.extend_from_slice(&tmp[..n as usize]);
        while let Some(i) = self.buf.iter().position(|c| *c == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            let l = pytrim(&line[..line.len() - 1]);
            if !l.is_empty() {
                let text = String::from_utf8_lossy(l).into_owned();
                self.handle(&text);
            }
        }
    }

    fn run(&mut self) {
        let mut hello = appearance(&self.env.config);
        put(&mut hello, "type", st("hello"));
        let info = self.sampler.static_info();
        put(&mut hello, "info", info);
        put(&mut hello, "interval", V::Float(self.interval));
        self.emit(&V::Obj(hello));
        let v = self.view.clone();
        self.sampler.tick(&v, self.interval, None);
        let mut due = monotonic() + self.interval.min(0.5);
        while self.running {
            let now = monotonic();
            let timeout = (due - now).max(0.0);
            let nv = self.sampler.nvidia.fileno();
            let mut fds = [
                libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 },
                libc::pollfd { fd: nv.unwrap_or(-1), events: libc::POLLIN, revents: 0 },
            ];
            let n = if nv.is_some() { 2 } else { 1 };
            let ts = libc::timespec { tv_sec: timeout.trunc() as libc::time_t, tv_nsec: ((timeout - timeout.trunc()) * 1e9) as libc::c_long };
            let rc = unsafe { libc::ppoll(fds.as_mut_ptr(), n as libc::nfds_t, &ts, std::ptr::null()) };
            if rc < 0 {
                if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            if fds[0].revents & libc::POLLNVAL != 0 {
                break;
            }
            if fds[0].revents != 0 {
                self.read_input();
                if self.kick {
                    self.kick = false;
                    let v = self.view.clone();
                    self.sampler.prime(&v);
                }
            }
            if nv.is_some() && fds[1].revents != 0 {
                self.sampler.nvidia.drain();
            }
            if !self.running {
                break;
            }
            if monotonic() >= due {
                let v = self.view.clone();
                let mut tick = self.sampler.tick(&v, self.interval, None);
                self.view.refresh = false;
                set_st(&mut tick, "interval", V::Float(self.interval));
                self.emit(&V::Obj(tick));
                due += self.interval;
                let m = monotonic();
                if due < m {
                    due = m + self.interval;
                }
            }
        }
        self.sampler.close();
    }
}

fn pytrim(b: &[u8]) -> &[u8] {
    let ws = |c: &u8| matches!(*c, 9..=13 | 32);
    let s = b.iter().position(|c| !ws(c)).unwrap_or(b.len());
    let e = b.iter().rposition(|c| !ws(c)).map(|i| i + 1).unwrap_or(s);
    &b[s..e.max(s)]
}

fn fmt_bytes(n: f64) -> String {
    let mut n = n;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if n.abs() < 1000.0 || unit == "TB" {
            return if unit == "B" { format!("{:.0} {}", n, unit) } else { format!("{:.1} {}", n, unit) };
        }
        n /= 1000.0;
    }
    format!("{:.1} TB", n)
}

fn num(v: Option<&V>) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0)
}

fn text(v: Option<&V>) -> String {
    v.and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn cmd_snapshot(args: &[String], env: &Env) -> i32 {
    let names = if args.iter().any(|a| a == "--names") { Some(Names::new(&env.force_quit)) } else { None };
    let mut s = Sampler::new(&env.proc, &env.sys, names, None);
    let info = s.static_info();
    let view = View { procs: true, gpu: true, gpuprocs: true, io: false, detail: true, battery: true, refresh: false, nvidia: false };
    s.tick(&view, 1.0, None);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let mut t = s.tick(&view, 1.0, None);
    s.close();
    if args.iter().any(|a| a == "--json") {
        put(&mut t, "info", info);
        let mut out = Vec::new();
        json::write(&mut out, &V::Obj(t), Some(1), 0);
        print(&String::from_utf8_lossy(&out));
        return 0;
    }
    let t = V::Obj(t);
    let c = t.get("cpu");
    let m = t.get("mem");
    let ic = info.get("cpu");
    let g = |v: Option<&V>, k: &str| v.and_then(|x| x.get(k)).cloned();
    print(&format!(
        "CPU      {}, {} logical processors: {:.1}% (user {:.1}%, system {:.1}%)",
        text(g(ic, "model").as_ref()),
        num(g(ic, "logical").as_ref()) as i64,
        num(g(c, "total").as_ref()),
        num(g(c, "user").as_ref()),
        num(g(c, "system").as_ref())
    ));
    print(&format!(
        "Memory   {} of {} used, {} cached, swap {}",
        fmt_bytes(num(g(m, "used").as_ref())),
        fmt_bytes(num(g(m, "total").as_ref())),
        fmt_bytes(num(g(m, "cached").as_ref())),
        fmt_bytes(num(g(m, "swap_used").as_ref()))
    ));
    if let Some(V::Arr(gs)) = t.get("gpus") {
        for gp in gs {
            let busy = match gp.get("busy").and_then(|b| b.as_f64()) {
                Some(b) => format!("{:.0}%", b),
                None => "utilization not available".into(),
            };
            print(&format!("GPU      {}: {}", text(gp.get("name")), busy));
        }
    }
    if let Some(V::Arr(ds)) = t.get("disks") {
        for d in ds {
            print(&format!(
                "Disk     {} {}: read {}/s, write {}/s",
                text(d.get("name")),
                text(d.get("model")),
                fmt_bytes(num(d.get("r"))),
                fmt_bytes(num(d.get("w")))
            ));
        }
    }
    if let Some(V::Arr(ns)) = t.get("net") {
        for n in ns {
            print(&format!(
                "Network  {} ({}): in {}/s, out {}/s",
                text(n.get("name")),
                text(n.get("kind")),
                fmt_bytes(num(n.get("rx"))),
                fmt_bytes(num(n.get("tx")))
            ));
        }
    }
    if let Some(b) = t.get("battery").filter(|b| b.truthy()) {
        print(&format!("Battery  {}% {}", num(b.get("level")) as i64, text(b.get("status")).to_lowercase()));
    }
    let mut top: Vec<&V> = match t.get("procs") {
        Some(V::Arr(p)) => p.iter().collect(),
        _ => Vec::new(),
    };
    top.sort_by(|a, b| num(b.get("c")).partial_cmp(&num(a.get("c"))).unwrap_or(std::cmp::Ordering::Equal));
    for p in top.into_iter().take(8) {
        let n: String = text(p.get("n")).chars().take(24).collect();
        print(&format!("  {:6} {:<24} {:5.1}% {:>10}", num(p.get("p")) as i64, n, num(p.get("c")), fmt_bytes(num(p.get("m")))));
    }
    0
}

fn token(a: &str) -> Option<(i64, String)> {
    let (p, s) = a.split_once(':')?;
    let ok = |x: &str, max: usize| !x.is_empty() && x.len() <= max && x.bytes().all(|c| c.is_ascii_digit());
    if !ok(p, 10) || !ok(s, 20) {
        return None;
    }
    Some((p.parse().ok()?, s.to_string()))
}

fn cmd_signal(args: &[String], env: &Env) -> i32 {
    let force = args.iter().any(|a| a == "--force");
    let me = std::process::id() as i64;
    let mut code = 0;
    for a in args.iter().filter(|a| *a != "--force") {
        let (pid, start) = match token(a) {
            Some(t) => t,
            None => {
                eprint(&format!("{}: not a PID:START token: {}\n", PROG, a));
                code = 2;
                continue;
            }
        };
        let err = send_signal(&V::Int(pid), &start, force, &env.proc, me);
        if !err.is_empty() {
            eprint(&format!("{}: {}: {}\n", PROG, a, if err == "perm" { "permission denied" } else { &err }));
            code = 1;
        }
    }
    code
}

fn usage() {
    print(
        "usage: kwick-machine-stats serve                    JSON lines for Machine Monitor (commands on stdin)\n       kwick-machine-stats snapshot [--json] [--names]  CPU, memory, GPU, disks, network and the busiest processes\n       kwick-machine-stats signal [--force] PID:START...  end processes (SIGTERM, or SIGKILL with --force)",
    );
}

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| util::decode(std::os::unix::ffi::OsStrExt::as_bytes(a.as_os_str()))).collect();
    let code = run(&argv);
    std::process::exit(code);
}

fn run(argv: &[String]) -> i32 {
    if argv.is_empty() || ["-h", "--help", "help"].contains(&argv[0].as_str()) {
        usage();
        return 0;
    }
    let env = env();
    match argv[0].as_str() {
        "serve" => {
            unsafe {
                libc::signal(libc::SIGPIPE, libc::SIG_DFL);
                *libc::__errno_location() = 0;
                libc::nice(5);
            }
            let names = Names::new(&env.force_quit);
            let sampler = Sampler::new(&env.proc, &env.sys, Some(names), None);
            let mut s = Server {
                sampler,
                env,
                interval: 1.0,
                view: View::default(),
                buf: Vec::new(),
                running: true,
                kick: false,
                out: Vec::with_capacity(65536),
                me: std::process::id() as i64,
            };
            s.run();
            0
        }
        "snapshot" => cmd_snapshot(&argv[1..], &env),
        "signal" => cmd_signal(&argv[1..], &env),
        _ => {
            usage();
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{stat_line, w, Tmp};

    #[test]
    fn signals() {
        let t = Tmp::new();
        let proc = t.p("proc");
        w(&t.p("proc/4242/stat"), &stat_line(4242, "x", 1, 0, 0, 77, 1));
        w(&t.p("proc/9/stat"), &stat_line(9, "kworker", 2, 0, PF_KTHREAD, 5, 1));
        assert_ne!(send_signal(&V::Int(1), "1", false, &proc, 999), "");
        assert_ne!(send_signal(&V::Int(55), "1", false, &proc, 55), "");
        assert_eq!(send_signal(&V::Str("x".to_string().into()), "1", false, &proc, 999), "That process could not be found.");
        assert!(same_process(4242, "77", &proc));
        assert!(!same_process(4242, "78", &proc));
        assert!(!same_process(9, "5", &proc));
        assert_eq!(send_signal(&V::Int(4242), "78", true, &proc, 999), "");
        assert_eq!(token("12:34"), Some((12, "34".to_string())));
        assert_eq!(token("12:x"), None);
        assert_eq!(V::Float(77.0).py_str(), "77.0");
    }

    #[test]
    fn really_signals_child() {
        let mut child = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id() as i64;
        let text = read(&format!("/proc/{}/stat", pid)).unwrap();
        let st = parse_pid_stat(text.as_bytes()).unwrap();
        assert_eq!(send_signal(&V::Int(pid), &st.start.to_string(), false, "/proc", 1), "");
        let status = child.wait().unwrap();
        assert_eq!(std::os::unix::process::ExitStatusExt::signal(&status), Some(15));
    }

    #[test]
    fn bytes_format() {
        assert_eq!(fmt_bytes(0.0), "0 B");
        assert_eq!(fmt_bytes(999.0), "999 B");
        assert_eq!(fmt_bytes(1500.0), "1.5 KB");
        assert_eq!(fmt_bytes(8192000000.0), "8.2 GB");
        assert_eq!(fmt_bytes(5e15), "5000.0 TB");
    }

    #[test]
    fn server_handles_commands() {
        let t = Tmp::new();
        w(&t.p("proc/4242/stat"), &stat_line(4242, "x", 1, 0, 0, 77, 1));
        let sampler = Sampler::new(&t.p("proc"), &t.p("sys"), None, None);
        let mut s = Server {
            sampler,
            env: Env { proc: t.p("proc"), sys: t.p("sys"), force_quit: t.p("fq"), config: t.p("config") },
            interval: 1.0,
            view: View::default(),
            buf: Vec::new(),
            running: true,
            kick: false,
            out: Vec::new(),
            me: 999,
        };
        s.handle("{\"cmd\":\"interval\",\"value\":2}");
        assert_eq!(s.interval, 2.0);
        s.handle("{\"cmd\":\"interval\",\"value\":3}");
        assert_eq!(s.interval, 2.0);
        s.handle("{\"cmd\":\"interval\",\"value\":\"0.5\"}");
        assert_eq!(s.interval, 0.5);
        s.handle("{\"cmd\":\"view\",\"procs\":true,\"gpuprocs\":1}");
        assert!(s.view.procs && s.view.gpuprocs && s.kick && s.view.refresh);
        s.handle("not json");
        s.handle("[1]");
        assert!(s.running);
        s.handle("{\"cmd\":\"quit\"}");
        assert!(!s.running);
    }
}
