use crate::json::r1;
use crate::parse::{engine_busy, kv_get, parse_fdinfo, parse_nvidia_line, NvLine, NV_FIELDS};
use crate::util::{clamp, isdir, jn, list_pids, monotonic, which, Reader};
use std::collections::HashMap;
use std::os::unix::io::AsRawFd;

pub const SLOW_EVERY: f64 = 5.0;

pub struct DevBusy {
    pub busy: f64,
    pub engines: Vec<(String, f64)>,
    pub clients: i64,
}

pub struct GpuClients {
    root: String,
    pub fds: Vec<(i64, Vec<String>)>,
    pub prev: HashMap<(String, String), Vec<(String, i64)>>,
    pub prev_t: f64,
    pub last_scan: f64,
    pids: Vec<i64>,
    rd: Reader,
}

impl GpuClients {
    pub fn new(root: &str) -> GpuClients {
        GpuClients { root: root.to_string(), fds: Vec::new(), prev: HashMap::new(), prev_t: 0.0, last_scan: 0.0, pids: Vec::new(), rd: Reader::new() }
    }

    pub fn scan(&mut self) {
        let mut pids = std::mem::take(&mut self.pids);
        list_pids(&self.root, &mut pids);
        let mut found = Vec::new();
        let mut link = [0u8; 64];
        for &pid in &pids {
            let fd_dir = jn(&[&self.root, &pid.to_string(), "fd"]);
            let rd = match std::fs::read_dir(&fd_dir) {
                Ok(r) => r,
                Err(_) => continue,
            };
            let mut hits = Vec::new();
            for e in rd.flatten() {
                let name = crate::util::decode(std::os::unix::ffi::OsStrExt::as_bytes(e.file_name().as_os_str()));
                let p = format!("{}/{}\0", fd_dir, name);
                let n = unsafe { libc::readlink(p.as_ptr() as *const libc::c_char, link.as_mut_ptr() as *mut libc::c_char, link.len()) };
                if n >= 0 && link[..n as usize].starts_with(b"/dev/dri/") {
                    hits.push(name);
                }
            }
            if !hits.is_empty() {
                found.push((pid, hits));
            }
        }
        self.pids = pids;
        self.fds = found;
        self.last_scan = monotonic();
    }

    pub fn sample(&mut self, now: f64) -> (HashMap<i64, (f64, i64)>, HashMap<String, DevBusy>) {
        if self.fds.is_empty() || now - self.last_scan > SLOW_EVERY {
            self.scan();
        }
        let elapsed_ns = if self.prev_t != 0.0 { ((now - self.prev_t) * 1e9) as i64 } else { 0 };
        let mut per_pid: HashMap<i64, (f64, i64)> = HashMap::new();
        let mut per_dev: Vec<(String, Vec<(String, f64)>, i64)> = Vec::new();
        let mut cur: HashMap<(String, String), Vec<(String, i64)>> = HashMap::new();
        for (pid, fds) in &self.fds {
            let mut seen: Vec<(String, String)> = Vec::new();
            for fd in fds {
                let path = jn(&[&self.root, &pid.to_string(), "fdinfo", fd]);
                let ok = self.rd.read(&[path.as_bytes()], 65536, false);
                let info = if ok { parse_fdinfo(&String::from_utf8_lossy(&self.rd.buf)) } else { parse_fdinfo("") };
                if info.engines.is_empty() && info.mem == 0 {
                    continue;
                }
                let client = if info.client.is_empty() { format!("{}:{}", pid, fd) } else { info.client.clone() };
                let key = (info.pdev.clone(), client);
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key.clone());
                cur.insert(key.clone(), info.engines.clone());
                let prev = self.prev.get(&key);
                let busy = match prev {
                    Some(p) => engine_busy(p, &info.engines, elapsed_ns, &info.capacity),
                    None => 0.0,
                };
                let e = per_pid.entry(*pid).or_insert((0.0, 0));
                e.0 = clamp(e.0 + busy);
                e.1 += info.mem;
                let di = match per_dev.iter().position(|d| d.0 == info.pdev) {
                    Some(i) => i,
                    None => {
                        per_dev.push((info.pdev.clone(), Vec::new(), 0));
                        per_dev.len() - 1
                    }
                };
                let dv = &mut per_dev[di];
                dv.2 += 1;
                if let Some(prev) = prev {
                    if elapsed_ns > 0 {
                        for (eng, ns) in &info.engines {
                            if let Some(pv) = kv_get(prev, eng) {
                                if *ns >= pv {
                                    let cap = kv_get(&info.capacity, eng).unwrap_or(1).max(1);
                                    let add = (ns - pv) as f64 * 100.0 / elapsed_ns as f64 / cap as f64;
                                    if let Some(x) = dv.1.iter_mut().find(|x| x.0 == *eng) {
                                        x.1 += add;
                                    } else {
                                        dv.1.push((eng.clone(), add));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        self.prev = cur;
        self.prev_t = now;
        for v in per_pid.values_mut() {
            v.0 = r1(v.0);
        }
        let mut dev = HashMap::new();
        for (k, engines, clients) in per_dev {
            let engines: Vec<(String, f64)> = engines.into_iter().map(|(e, x)| (e, r1(clamp(x)))).collect();
            let mut busy = 0.0f64;
            for (i, e) in engines.iter().enumerate() {
                if i == 0 || e.1 > busy {
                    busy = e.1;
                }
            }
            dev.insert(k, DevBusy { busy, engines, clients });
        }
        (per_pid, dev)
    }
}

pub struct Nvidia {
    exe: Option<String>,
    child: Option<std::process::Child>,
    interval: f64,
    buf: Vec<u8>,
    pub last: Vec<(String, NvLine)>,
}

impl Nvidia {
    pub fn new() -> Nvidia {
        Nvidia { exe: which("nvidia-smi"), child: None, interval: 1.0, buf: Vec::new(), last: Vec::new() }
    }

    pub fn available(&self) -> bool {
        self.exe.is_some() && isdir("/proc/driver/nvidia")
    }

    pub fn running(&self) -> bool {
        self.child.is_some()
    }

    pub fn start(&mut self, interval: f64) {
        if !self.available() {
            return;
        }
        if let Some(c) = self.child.as_mut() {
            if matches!(c.try_wait(), Ok(None)) && (self.interval - interval).abs() < 1e-6 {
                return;
            }
        }
        self.stop();
        self.interval = interval;
        let r = std::process::Command::new(self.exe.as_ref().unwrap())
            .arg(format!("--query-gpu={}", NV_FIELDS.join(",")))
            .arg("--format=csv,noheader,nounits")
            .arg("-lms")
            .arg(((interval * 1000.0) as i64).to_string())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        match r {
            Ok(c) => {
                if let Some(o) = c.stdout.as_ref() {
                    let fd = o.as_raw_fd();
                    unsafe {
                        let fl = libc::fcntl(fd, libc::F_GETFL);
                        libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
                    }
                }
                self.child = Some(c);
            }
            Err(_) => self.child = None,
        }
    }

    pub fn fileno(&self) -> Option<i32> {
        self.child.as_ref().and_then(|c| c.stdout.as_ref()).map(|o| o.as_raw_fd())
    }

    pub fn drain(&mut self) {
        let fd = match self.fileno() {
            Some(fd) => fd,
            None => return,
        };
        let mut tmp = [0u8; 65536];
        let n = unsafe { libc::read(fd, tmp.as_mut_ptr() as *mut libc::c_void, tmp.len()) };
        if n < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() == std::io::ErrorKind::WouldBlock {
                return;
            }
        }
        if n <= 0 {
            self.stop();
            return;
        }
        self.buf.extend_from_slice(&tmp[..n as usize]);
        while let Some(i) = self.buf.iter().position(|c| *c == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            let text = String::from_utf8_lossy(&line[..line.len() - 1]).into_owned();
            if let Some(v) = parse_nvidia_line(&text) {
                if let Some(e) = self.last.iter_mut().find(|e| e.0 == v.bus) {
                    e.1 = v;
                } else {
                    self.last.push((v.bus.clone(), v));
                }
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            unsafe { libc::kill(c.id() as i32, libc::SIGTERM) };
            let deadline = monotonic() + 1.0;
            loop {
                match c.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if monotonic() < deadline => std::thread::sleep(std::time::Duration::from_millis(10)),
                    _ => {
                        let _ = c.kill();
                        let _ = c.wait();
                        break;
                    }
                }
            }
        }
        self.buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{w, Tmp, AMD_FDINFO, I915_FDINFO};

    #[test]
    fn clients() {
        let t = Tmp::new();
        for (pid, text) in [(10, AMD_FDINFO), (11, I915_FDINFO)] {
            let d = t.p(&format!("proc/{}", pid));
            std::fs::create_dir_all(format!("{}/fd", d)).unwrap();
            std::os::unix::fs::symlink("/dev/dri/renderD128", format!("{}/fd/5", d)).unwrap();
            std::os::unix::fs::symlink("/dev/dri/renderD128", format!("{}/fd/6", d)).unwrap();
            std::os::unix::fs::symlink("/dev/null", format!("{}/fd/0", d)).unwrap();
            w(&format!("{}/fdinfo/5", d), text);
            w(&format!("{}/fdinfo/6", d), text);
        }
        std::fs::create_dir_all(t.p("proc/12/fd")).unwrap();
        let mut c = GpuClients::new(&t.p("proc"));
        c.scan();
        let mut fds: Vec<(i64, Vec<String>)> = c.fds.iter().map(|(p, v)| {
            let mut v = v.clone();
            v.sort();
            (*p, v)
        }).collect();
        fds.sort();
        assert_eq!(fds, vec![(10, vec!["5".to_string(), "6".to_string()]), (11, vec!["5".to_string(), "6".to_string()])]);
        let (per_pid, _) = c.sample(100.0);
        assert_eq!(per_pid[&10], (0.0, 123456 * 1024));
        w(&t.p("proc/10/fdinfo/5"), &AMD_FDINFO.replace("5000000000 ns", "5250000000 ns"));
        w(&t.p("proc/10/fdinfo/6"), &AMD_FDINFO.replace("5000000000 ns", "5250000000 ns"));
        w(&t.p("proc/11/fdinfo/5"), &I915_FDINFO.replace("800000000 ns", "1800000000 ns"));
        w(&t.p("proc/11/fdinfo/6"), &I915_FDINFO.replace("800000000 ns", "1800000000 ns"));
        c.last_scan = 100.0;
        let (per_pid, dev) = c.sample(101.0);
        assert_eq!(per_pid[&10].0, 25.0);
        assert_eq!(per_pid[&11].0, 50.0);
        assert_eq!(dev["0000:03:00.0"].busy, 25.0);
        assert_eq!(dev["0000:03:00.0"].clients, 1);
        assert_eq!(kv_get_f(&dev["0000:00:02.0"].engines, "video"), 50.0);
    }

    fn kv_get_f(v: &[(String, f64)], k: &str) -> f64 {
        v.iter().find(|e| e.0 == k).unwrap().1
    }
}
