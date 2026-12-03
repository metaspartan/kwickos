use std::ffi::OsStr;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub struct Out {
    pub rc: i32,
    pub out: String,
    pub err: String,
}

pub fn run(args: &[String], timeout: f64) -> Out {
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let msg = if e.kind() == std::io::ErrorKind::NotFound {
                format!("[Errno 2] No such file or directory: '{}'", args[0])
            } else {
                e.to_string()
            };
            return Out { rc: 127, out: String::new(), err: msg };
        }
    };
    let pid = child.id() as libc::pid_t;
    let state = Arc::new(Mutex::new((false, false)));
    let (tx, rx) = mpsc::channel::<()>();
    let st2 = state.clone();
    let dur = Duration::from_secs_f64(timeout.max(0.0));
    let watchdog = thread::spawn(move || {
        if let Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(dur) {
            let mut g = st2.lock().unwrap();
            if !g.0 {
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                }
                g.1 = true;
            }
        }
    });
    let mut errpipe = child.stderr.take();
    let errt = thread::spawn(move || {
        let mut v = Vec::new();
        if let Some(p) = errpipe.as_mut() {
            let _ = p.read_to_end(&mut v);
        }
        v
    });
    let mut outv = Vec::new();
    if let Some(mut p) = child.stdout.take() {
        let _ = p.read_to_end(&mut outv);
    }
    let errv = errt.join().unwrap_or_default();
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        loop {
            let r = libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOWAIT);
            if r == 0 || *libc::__errno_location() != libc::EINTR {
                break;
            }
        }
    }
    let killed = {
        let mut g = state.lock().unwrap();
        g.0 = true;
        g.1
    };
    let status = child.wait();
    let _ = tx.send(());
    let _ = watchdog.join();
    if killed {
        return Out {
            rc: 127,
            out: String::new(),
            err: format!("Command '{:?}' timed out after {} seconds", args, timeout),
        };
    }
    let rc = match status {
        Ok(s) => match s.code() {
            Some(c) => c,
            None => {
                use std::os::unix::process::ExitStatusExt;
                -s.signal().unwrap_or(0)
            }
        },
        Err(_) => 127,
    };
    Out {
        rc,
        out: String::from_utf8_lossy(&outv).into_owned(),
        err: String::from_utf8_lossy(&errv).into_owned(),
    }
}

pub fn sv(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

pub fn have(name: &str) -> bool {
    if name.contains('/') {
        return is_exec(Path::new(name));
    }
    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
    for dir in std::env::split_paths(&path) {
        let d = if dir.as_os_str().is_empty() { std::path::PathBuf::from(".") } else { dir };
        if is_exec(&d.join(name)) {
            return true;
        }
    }
    false
}

pub fn is_exec(p: &Path) -> bool {
    match fs::metadata(p) {
        Ok(m) => m.is_file() && access_x(p),
        Err(_) => false,
    }
}

pub fn access_x(p: &Path) -> bool {
    let c = match std::ffi::CString::new(p.as_os_str().as_bytes()) {
        Ok(c) => c,
        Err(_) => return false,
    };
    unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 }
}

pub fn spawn(args: &[String]) -> Option<Child> {
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn().ok()
}

pub fn spawn_piped(args: &[String]) -> std::io::Result<Child> {
    let mut cmd = Command::new(&args[0]);
    cmd.args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong, 0, 0, 0);
            Ok(())
        });
    }
    cmd.spawn()
}

pub fn stop_child(child: &mut Child, grace: f64) {
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
    }
    let end = now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => {}
            Err(_) => return,
        }
        if now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn read_text(path: &str) -> String {
    match fs::read(path) {
        Ok(b) => match String::from_utf8(b) {
            Ok(s) => s,
            Err(_) => String::new(),
        },
        Err(_) => String::new(),
    }
}

pub fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) => "/",
        Some(i) => &path[..i],
        None => "",
    }
}

pub fn write_text(path: &str, text: &str) -> std::io::Result<()> {
    let d = dirname(path);
    if !d.is_empty() {
        fs::create_dir_all(d)?;
    }
    let tmp = format!("{}.{}.tmp", path, std::process::id());
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
    }
    fs::rename(&tmp, path)
}

pub fn remove(path: &str) -> bool {
    fs::remove_file(path).is_ok()
}

pub fn isfile(path: &str) -> bool {
    fs::metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

pub fn exists(path: &str) -> bool {
    fs::symlink_metadata(path).is_ok() && fs::metadata(path).is_ok()
}

pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn sleep(secs: f64) {
    if secs > 0.0 {
        thread::sleep(Duration::from_secs_f64(secs));
    }
}

pub fn join(a: &str, b: &str) -> String {
    if b.starts_with('/') {
        b.to_string()
    } else if a.is_empty() || a.ends_with('/') {
        format!("{}{}", a, b)
    } else {
        format!("{}/{}", a, b)
    }
}

pub fn ext_of(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    let trimmed = base.trim_start_matches('.');
    match trimmed.rfind('.') {
        Some(i) => trimmed[i..].to_string(),
        None => String::new(),
    }
}

pub fn osstr(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

static STOP: AtomicBool = AtomicBool::new(false);
static SIGNO: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_signal(sig: libc::c_int) {
    SIGNO.store(sig, Ordering::SeqCst);
    STOP.store(true, Ordering::SeqCst);
}

pub fn catch_signals() {
    unsafe {
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_signal as *const () as usize;
            sa.sa_flags = 0;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(s, &sa, std::ptr::null_mut());
        }
    }
}

pub fn stopping() -> bool {
    STOP.load(Ordering::SeqCst)
}

pub fn reraise() {
    let s = SIGNO.load(Ordering::SeqCst);
    if s == libc::SIGINT {
        std::process::exit(130);
    }
    if s != 0 {
        unsafe {
            libc::signal(s, libc::SIG_DFL);
            libc::raise(s);
        }
    }
}

pub fn poll_in(fd: i32, timeout_ms: i32) -> i32 {
    let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let r = unsafe { libc::poll(&mut p, 1, timeout_ms) };
    if r < 0 {
        return -1;
    }
    r
}

pub fn read_fd(fd: i32, buf: &mut [u8]) -> isize {
    loop {
        let r = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
        if r < 0 && unsafe { *libc::__errno_location() } == libc::EINTR && !stopping() {
            continue;
        }
        return r;
    }
}

pub fn getppid() -> i32 {
    unsafe { libc::getppid() }
}

pub fn getuid() -> u32 {
    unsafe { libc::getuid() }
}
