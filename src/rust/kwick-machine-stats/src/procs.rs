use crate::apps::{fallback_session, Names};
use crate::json::{put, r1, rcs, st, Obj, S, V};
use crate::parse::{display_name, parse_pid_io, parse_pid_stat, parse_statm, PF_KTHREAD};
use crate::util::{basename, decode, join, list_pids, pw_field, readlink, Reader};
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;

pub type Key = (i64, i64);

pub struct App {
    pub id: Rc<str>,
    pub name: Rc<str>,
    pub icon: Rc<str>,
    pub lead: bool,
}

pub struct Info {
    pub token: Rc<str>,
    pub name: Rc<str>,
    pub base: Rc<str>,
    pub comm: Rc<str>,
    pub argv: Vec<String>,
    pub uid: i64,
    pub user: Rc<str>,
    pub kernel: bool,
    pub app: Option<Rc<App>>,
    pub appdone: bool,
    pub session: Option<bool>,
    pub cmd: Rc<str>,
}

struct TRow {
    pid: i64,
    key: Key,
    state: S,
    ppid: i64,
    utime: i64,
    stime: i64,
    nice: i64,
    threads: i64,
}

pub struct Procs {
    root: String,
    base: Vec<u8>,
    pub names: Option<Names>,
    me: i64,
    uid: i64,
    pub prev: HashMap<Key, i64>,
    cur: HashMap<Key, i64>,
    pub prev_t: f64,
    pub info: HashMap<Key, Info>,
    energy: HashMap<Key, (f64, i64)>,
    io_prev: HashMap<Key, (i64, i64)>,
    mem: HashMap<Key, i64>,
    round: i64,
    rd: Reader,
    pids: Vec<i64>,
    table: Vec<TRow>,
    idx: HashMap<i64, usize>,
    users: HashMap<i64, Rc<str>>,
    numbuf: String,
}

pub fn hz() -> f64 {
    let v = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if v > 0 {
        v as f64
    } else {
        100.0
    }
}

pub fn page() -> i64 {
    let v = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if v > 0 {
        v as i64
    } else {
        4096
    }
}

fn state_s(b: &[u8]) -> S {
    const ST: [&str; 13] = ["R", "S", "D", "Z", "T", "t", "X", "x", "K", "W", "P", "I", "L"];
    if b.len() == 1 {
        for s in ST {
            if s.as_bytes()[0] == b[0] {
                return S::St(s);
            }
        }
    }
    S::Own(decode(b))
}

impl Procs {
    pub fn new(root: &str, names: Option<Names>, me: Option<i64>) -> Procs {
        let mut base = root.trim_end_matches('/').as_bytes().to_vec();
        base.push(b'/');
        Procs {
            root: root.to_string(),
            base,
            names,
            me: me.unwrap_or_else(|| std::process::id() as i64),
            uid: unsafe { libc::getuid() } as i64,
            prev: HashMap::new(),
            cur: HashMap::new(),
            prev_t: 0.0,
            info: HashMap::new(),
            energy: HashMap::new(),
            io_prev: HashMap::new(),
            mem: HashMap::new(),
            round: 0,
            rd: Reader::new(),
            pids: Vec::with_capacity(512),
            table: Vec::with_capacity(512),
            idx: HashMap::new(),
            users: HashMap::new(),
            numbuf: String::with_capacity(24),
        }
    }

    fn user_name(&mut self, uid: i64) -> Rc<str> {
        if let Some(u) = self.users.get(&uid) {
            return u.clone();
        }
        let name = if (0..=u32::MAX as i64).contains(&uid) { pw_field(uid as u32, false) } else { None };
        let v: Rc<str> = Rc::from(name.unwrap_or_else(|| uid.to_string()));
        self.users.insert(uid, v.clone());
        v
    }

    fn ident(&mut self, pid: i64, key: Key, comm: &str, flags: i64, ppid: i64) {
        if self.info.contains_key(&key) {
            return;
        }
        let d = join(&self.root, &pid.to_string());
        let uid = std::fs::metadata(&d).map(|m| m.uid() as i64).unwrap_or(-1);
        let mut raw: Vec<u8> = Vec::new();
        if let Ok(f) = std::fs::File::open(join(&d, "cmdline")) {
            let _ = std::io::Read::read_to_end(&mut std::io::Read::take(f, 4096), &mut raw);
        }
        let argv: Vec<String> = raw.split(|c| *c == 0).filter(|a| !a.is_empty()).map(decode).collect();
        let exe = readlink(&join(&d, "exe")).map(|e| e.replace(" (deleted)", "")).unwrap_or_default();
        let kernel = flags & PF_KTHREAD != 0 || (argv.is_empty() && (ppid == 0 || ppid == 2));
        let base = if !exe.is_empty() {
            basename(&exe).to_string()
        } else if let Some(a) = argv.first() {
            basename(a).to_string()
        } else {
            comm.to_string()
        };
        let name = display_name(comm, &argv, &exe);
        let user: Rc<str> = if uid >= 0 { self.user_name(uid) } else { Rc::from("") };
        let cmd: String = argv.join(" ").chars().take(160).collect();
        let info = Info {
            token: Rc::from(format!("{}:{}", pid, key.1)),
            name: Rc::from(name),
            base: Rc::from(base),
            comm: Rc::from(comm),
            argv: argv.into_iter().take(3).collect(),
            uid,
            user,
            kernel,
            app: None,
            appdone: false,
            session: None,
            cmd: Rc::from(cmd),
        };
        self.info.insert(key, info);
    }

    fn is_session(&mut self, key: Key) -> bool {
        let info = self.info.get(&key).unwrap();
        if let Some(s) = info.session {
            return s;
        }
        let s = match &self.names {
            Some(n) => n.session(&info.comm, &info.base, &info.argv),
            None => fallback_session(&info.comm, &info.base),
        };
        self.info.get_mut(&key).unwrap().session = Some(s);
        s
    }

    fn app_of(&mut self, i: usize) -> Option<Rc<App>> {
        let key = self.table[i].key;
        let (base, comm, uid) = {
            let info = self.info.get(&key).unwrap();
            if info.appdone {
                return info.app.clone();
            }
            let ready = self.names.as_ref().is_some_and(|n| n.ready);
            if !ready || info.kernel {
                return None;
            }
            (info.base.clone(), info.comm.clone(), info.uid)
        };
        let mut hit = self.names.as_ref().unwrap().find(&base, &comm);
        let mut lead = true;
        let mut cur = i;
        if hit.is_some() {
            if let Some(&pi) = self.idx.get(&self.table[i].ppid) {
                let p = self.info.get(&self.table[pi].key).unwrap();
                if p.uid == uid && self.names.as_ref().unwrap().find(&p.base, &p.comm) == hit {
                    lead = false;
                }
            }
        }
        let mut steps = 0;
        while hit.is_none() && steps < 8 {
            let ppid = self.table[cur].ppid;
            let pi = match self.idx.get(&ppid) {
                Some(&pi) if ppid > 1 => pi,
                _ => break,
            };
            let pkey = self.table[pi].key;
            let (pu, pb, pc) = {
                let p = self.info.get(&pkey).unwrap();
                (p.uid, p.base.clone(), p.comm.clone())
            };
            if pu != uid || self.is_session(pkey) {
                break;
            }
            hit = self.names.as_ref().unwrap().find(&pb, &pc);
            cur = pi;
            lead = false;
            steps += 1;
        }
        let app = match hit {
            Some(h) => {
                let names = self.names.as_mut().unwrap();
                let e = names.entry(h).clone();
                let icon = names.icon(&e.icon);
                if !e.no_display {
                    let id = if e.id.is_empty() { e.name.clone() } else { e.id.clone() };
                    Some(Rc::new(App { id: Rc::from(id), name: Rc::from(e.name), icon, lead }))
                } else {
                    Some(Rc::new(App { id: Rc::from(""), name: Rc::from(""), icon, lead }))
                }
            }
            None => None,
        };
        let info = self.info.get_mut(&key).unwrap();
        info.app = app.clone();
        info.appdone = true;
        app
    }

    pub fn sample(&mut self, now: f64, want_io: bool, gpu: &HashMap<i64, (f64, i64)>, pids: Option<&[i64]>) -> Vec<V> {
        if let Some(n) = self.names.as_mut() {
            n.poll();
        }
        let hz = hz();
        let page = page();
        let elapsed = if self.prev_t != 0.0 { now - self.prev_t } else { 0.0 };
        if !want_io {
            self.io_prev.clear();
        }
        self.round += 1;
        let mut list = std::mem::take(&mut self.pids);
        match pids {
            Some(p) => {
                list.clear();
                list.extend_from_slice(p);
            }
            None => list_pids(&self.root, &mut list),
        }
        self.table.clear();
        self.idx.clear();
        for &pid in &list {
            self.numbuf.clear();
            use std::fmt::Write;
            let _ = write!(self.numbuf, "{}", pid);
            let base = std::mem::take(&mut self.base);
            let ok = self.rd.read(&[&base, self.numbuf.as_bytes(), b"/stat"], 8192, true);
            self.base = base;
            if !ok {
                continue;
            }
            let s = match parse_pid_stat(&self.rd.buf) {
                Some(s) => s,
                None => continue,
            };
            let key = (pid, s.start);
            if !self.info.contains_key(&key) {
                let comm = decode(&self.rd.buf[s.comm.0..s.comm.1]);
                self.ident(pid, key, &comm, s.flags, s.ppid);
            }
            let row = TRow {
                pid,
                key,
                state: state_s(&self.rd.buf[s.state.0..s.state.1]),
                ppid: s.ppid,
                utime: s.utime,
                stime: s.stime,
                nice: s.nice,
                threads: s.threads,
            };
            if let Some(&old) = self.idx.get(&pid) {
                self.table[old] = row;
            } else {
                self.idx.insert(pid, self.table.len());
                self.table.push(row);
            }
        }
        self.pids = list;
        let mut rows: Vec<V> = Vec::with_capacity(self.table.len() + 1);
        let (mut kc, mut kth, mut kn) = (0.0f64, 0i64, 0i64);
        self.cur.clear();
        for i in 0..self.table.len() {
            let (pid, key, ticks, threads) = {
                let t = &self.table[i];
                (t.pid, t.key, t.utime + t.stime, t.threads)
            };
            self.cur.insert(key, ticks);
            let mut cpu = match self.prev.get(&key) {
                Some(&p) if elapsed > 0.0 => (ticks - p) as f64 * 100.0 / (elapsed * hz),
                _ => 0.0,
            };
            if !(cpu > 0.0) {
                cpu = 0.0;
            }
            if self.info[&key].kernel {
                kc += cpu;
                kth += threads;
                kn += 1;
                continue;
            }
            let mem = match self.mem.get(&key) {
                Some(&m) if !(cpu > 0.0 || (self.round + pid).rem_euclid(5) == 0) => m,
                _ => {
                    self.numbuf.clear();
                    use std::fmt::Write;
                    let _ = write!(self.numbuf, "{}", pid);
                    let base = std::mem::take(&mut self.base);
                    let ok = self.rd.read(&[&base, self.numbuf.as_bytes(), b"/statm"], 8192, true);
                    self.base = base;
                    let (res, shared) = if ok { parse_statm(&self.rd.buf) } else { (0, 0) };
                    let m = (res - shared).max(0) * page;
                    self.mem.insert(key, m);
                    m
                }
            };
            let g = gpu.get(&pid);
            let gp = g.map(|g| g.0).unwrap_or(0.0);
            let e = cpu + gp * 1.5;
            let ea = match self.energy.get(&key) {
                Some(&(s, n)) => (s + e, n + 1),
                None => (e, 1),
            };
            self.energy.insert(key, ea);
            let app = self.app_of(i);
            let sys = self.is_session(key) || {
                let info = &self.info[&key];
                info.uid == 0 && app.is_none()
            };
            let info = &self.info[&key];
            let t = &self.table[i];
            let mut o: Obj = Vec::with_capacity(26);
            put(&mut o, "p", V::Int(pid));
            put(&mut o, "t", rcs(&info.token));
            put(&mut o, "n", rcs(&info.name));
            put(&mut o, "u", rcs(&info.user));
            put(&mut o, "c", V::Float(r1(cpu)));
            put(&mut o, "ct", V::Int((ticks as f64 / hz) as i64));
            put(&mut o, "m", V::Int(mem));
            put(&mut o, "th", V::Int(t.threads));
            put(&mut o, "s", V::Str(t.state.clone()));
            put(&mut o, "ni", V::Int(t.nice));
            put(&mut o, "e", V::Float(r1(e)));
            put(&mut o, "ea", V::Float(r1(ea.0 / ea.1 as f64)));
            put(&mut o, "g", V::Float(r1(gp)));
            put(&mut o, "gm", V::Int(g.map(|g| g.1).unwrap_or(0)));
            put(&mut o, "cmd", rcs(&info.cmd));
            put(&mut o, "sys", V::Bool(sys));
            put(&mut o, "mine", V::Bool(info.uid == self.uid));
            put(&mut o, "self", V::Bool(pid == self.me));
            if let Some(a) = &app {
                if !a.icon.is_empty() {
                    put(&mut o, "i", rcs(&a.icon));
                }
                if !a.id.is_empty() {
                    put(&mut o, "a", rcs(&a.id));
                    put(&mut o, "an", rcs(&a.name));
                    put(&mut o, "lead", V::Bool(a.lead));
                    if a.lead && !a.name.is_empty() {
                        o[2].1 = rcs(&a.name);
                    }
                }
            }
            if want_io {
                self.numbuf.clear();
                use std::fmt::Write;
                let _ = write!(self.numbuf, "{}", pid);
                let base = std::mem::take(&mut self.base);
                let ok = self.rd.read(&[&base, self.numbuf.as_bytes(), b"/io"], 8192, true);
                self.base = base;
                let io = if ok { parse_pid_io(&String::from_utf8_lossy(&self.rd.buf)) } else { Default::default() };
                if io.any() {
                    let rb = io.read_bytes.unwrap_or(0);
                    let wb = io.write_bytes.unwrap_or(0);
                    let pr = self.io_prev.get(&key).copied();
                    put(&mut o, "rb", V::Int(rb));
                    put(&mut o, "wb", V::Int(wb));
                    let rr = match pr {
                        Some(p) if elapsed > 0.0 && rb >= p.0 => ((rb - p.0) as f64 / elapsed) as i64,
                        _ => 0,
                    };
                    let wr = match pr {
                        Some(p) if elapsed > 0.0 && wb >= p.1 => ((wb - p.1) as f64 / elapsed) as i64,
                        _ => 0,
                    };
                    put(&mut o, "rr", V::Int(rr));
                    put(&mut o, "wr", V::Int(wr));
                    self.io_prev.insert(key, (rb, wb));
                }
            }
            rows.push(V::Obj(o));
        }
        if kn > 0 {
            let c = r1(kc);
            let mut o: Obj = Vec::with_capacity(22);
            put(&mut o, "p", V::Int(0));
            put(&mut o, "pp", V::Int(0));
            put(&mut o, "t", st("0:0"));
            put(&mut o, "n", st("kernel"));
            put(&mut o, "u", st("root"));
            put(&mut o, "uid", V::Int(0));
            put(&mut o, "c", V::Float(c));
            put(&mut o, "ct", V::Int(0));
            put(&mut o, "m", V::Int(0));
            put(&mut o, "rss", V::Int(0));
            put(&mut o, "th", V::Int(kth));
            put(&mut o, "s", st("S"));
            put(&mut o, "ni", V::Int(0));
            put(&mut o, "e", V::Float(c));
            put(&mut o, "ea", V::Float(c));
            put(&mut o, "g", V::Float(0.0));
            put(&mut o, "gm", V::Int(0));
            put(&mut o, "cmd", V::Str(S::Own(format!("{} kernel threads", kn))));
            put(&mut o, "sys", V::Bool(true));
            put(&mut o, "mine", V::Bool(false));
            put(&mut o, "self", V::Bool(false));
            put(&mut o, "kernel", V::Bool(true));
            rows.push(V::Obj(o));
        }
        std::mem::swap(&mut self.prev, &mut self.cur);
        self.prev_t = now;
        let alive = &self.prev;
        if self.info.len() > alive.len() {
            self.info.retain(|k, _| alive.contains_key(k));
            self.energy.retain(|k, _| alive.contains_key(k));
            self.io_prev.retain(|k, _| alive.contains_key(k));
            self.mem.retain(|k, _| alive.contains_key(k));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{stat_line, w, Tmp};

    fn add(t: &Tmp, pid: i64, comm: &str, argv: &[&str], ppid: i64, utime: i64, flags: i64, start: i64, threads: i64, rss: i64) {
        let d = t.p(&format!("proc/{}", pid));
        w(&format!("{}/stat", d), &stat_line(pid, comm, ppid, utime, flags, start, threads));
        w(&format!("{}/statm", d), &format!("{} {} {} 1 0 1 0\n", rss * 2, rss, 10));
        let mut c = argv.join("\0");
        if !argv.is_empty() {
            c.push('\0');
        }
        w(&format!("{}/cmdline", d), &c);
    }

    fn by_pid(rows: &[V]) -> HashMap<i64, V> {
        rows.iter().map(|r| (r.get("p").unwrap().as_i64().unwrap(), r.clone())).collect()
    }

    fn f(r: &V, k: &str) -> f64 {
        r.get(k).unwrap().as_f64().unwrap()
    }

    #[test]
    fn gone_and_reused() {
        let t = Tmp::new();
        add(&t, 100, "a", &["a"], 1, 0, 0, 1000, 1, 100);
        add(&t, 101, "b", &["b"], 1, 0, 0, 1000, 1, 100);
        let mut p = Procs::new(&t.p("proc"), None, Some(999));
        p.sample(1.0, false, &HashMap::new(), None);
        std::fs::remove_dir_all(t.p("proc/101")).unwrap();
        let rows = p.sample(2.0, false, &HashMap::new(), None);
        assert_eq!(rows.len(), 1);
        assert_eq!(p.info.len(), 1);
        assert_eq!(&*p.info[&(100, 1000)].token, "100:1000");
        add(&t, 100, "a", &["a"], 1, 1000, 0, 1, 1, 100);
        let mut p = Procs::new(&t.p("proc"), None, Some(999));
        p.sample(1.0, false, &HashMap::new(), None);
        add(&t, 100, "b", &["b"], 1, 10, 0, 2, 1, 100);
        let rows = p.sample(2.0, false, &HashMap::new(), None);
        assert_eq!(rows[0].get("n").unwrap().as_str(), Some("b"));
        assert_eq!(f(&rows[0], "c"), 0.0);
    }

    #[test]
    fn io_and_gpu() {
        let t = Tmp::new();
        add(&t, 100, "a", &["a"], 1, 0, 0, 1000, 1, 100);
        w(&t.p("proc/100/io"), "read_bytes: 1000\nwrite_bytes: 0\n");
        let mut p = Procs::new(&t.p("proc"), None, Some(999));
        p.sample(1.0, true, &HashMap::new(), None);
        w(&t.p("proc/100/io"), "read_bytes: 5000\nwrite_bytes: 2000\n");
        let r = &p.sample(3.0, true, &HashMap::new(), None)[0];
        let g = |k: &str| r.get(k).unwrap().as_i64().unwrap();
        assert_eq!((g("rr"), g("wr"), g("rb"), g("wb")), (2000, 1000, 5000, 2000));
        let mut gpu = HashMap::new();
        gpu.insert(100, (40.0, 4096));
        let mut p = Procs::new(&t.p("proc"), None, Some(999));
        let r = &p.sample(1.0, false, &gpu, None)[0];
        assert_eq!((f(r, "g"), g_i(r, "gm"), f(r, "e")), (40.0, 4096, 60.0));
    }

    fn g_i(r: &V, k: &str) -> i64 {
        r.get(k).unwrap().as_i64().unwrap()
    }

    #[test]
    fn cpu_memory_and_apps() {
        let t = Tmp::new();
        let hz = hz() as i64;
        w(&t.p("share/applications/firefox-esr.desktop"), "[Desktop Entry]\nType=Application\nName=Firefox\nIcon=firefox-esr\nExec=firefox-esr\n");
        w(&t.p("share/applications/kwick-helper.desktop"), "[Desktop Entry]\nType=Application\nName=Helper\nIcon=helper\nExec=kwick-helper\nNoDisplay=true\n");
        w(&t.p("share/icons/hicolor/scalable/apps/firefox-esr.svg"), "<svg/>");
        w(&t.p("fq"), "");
        std::env::set_var("XDG_DATA_HOME", t.p("share"));
        std::env::set_var("XDG_DATA_DIRS", t.p("none"));
        std::env::set_var("HOME", t.p("home"));
        let mut names = Names::new(&t.p("fq"));
        names.load_now();
        add(&t, 100, "firefox-esr", &["/usr/lib/firefox-esr/firefox-esr"], 1, 100, 0, 1000, 40, 1000);
        add(&t, 101, "Isolated Web Co", &["/usr/lib/firefox-esr/firefox-esr", "-contentproc"], 100, 10, 0, 1000, 20, 500);
        add(&t, 200, "kworker/0:1", &[], 2, 5, PF_KTHREAD, 1000, 1, 100);
        add(&t, 201, "kthreadd", &[], 0, 1, 0, 1000, 1, 100);
        add(&t, 300, "plasmashell", &["/usr/bin/plasmashell"], 1, 50, 0, 1000, 1, 100);
        add(&t, 400, "kwick-helper", &["/usr/bin/kwick-helper"], 1, 0, 0, 1000, 1, 100);
        let mut p = Procs::new(&t.p("proc"), Some(names), Some(999));
        let first = p.sample(10.0, false, &HashMap::new(), None);
        assert!(first.iter().all(|r| f(r, "c") == 0.0));
        add(&t, 100, "firefox-esr", &["/usr/lib/firefox-esr/firefox-esr"], 1, 100 + hz, 0, 1000, 40, 1000);
        add(&t, 101, "Isolated Web Co", &["/usr/lib/firefox-esr/firefox-esr", "-contentproc"], 100, 10 + hz / 2, 0, 1000, 20, 500);
        add(&t, 200, "kworker/0:1", &[], 2, 5 + hz / 4, PF_KTHREAD, 1000, 1, 100);
        let rows = by_pid(&p.sample(11.0, false, &HashMap::new(), None));
        assert_eq!(f(&rows[&100], "c"), 100.0);
        assert_eq!(f(&rows[&101], "c"), 50.0);
        assert_eq!(rows[&100].get("n").unwrap().as_str(), Some("Firefox"));
        assert_eq!(rows[&100].get("a").unwrap().as_str(), Some("firefox-esr"));
        assert!(rows[&100].get("lead").unwrap().truthy());
        assert_eq!(rows[&101].get("a").unwrap().as_str(), Some("firefox-esr"));
        assert!(!rows[&101].get("lead").unwrap().truthy());
        assert_eq!(rows[&101].get("n").unwrap().as_str(), Some("Isolated Web Co"));
        assert_eq!(rows[&101].get("i").unwrap().as_str(), Some(t.p("share/icons/hicolor/scalable/apps/firefox-esr.svg").as_str()));
        assert_eq!(g_i(&rows[&100], "m"), (1000 - 10) * page());
        assert_eq!(g_i(&rows[&100], "th"), 40);
        assert!(!rows.contains_key(&200));
        assert!(!rows.contains_key(&201));
        assert!(rows[&0].get("kernel").unwrap().truthy());
        assert_eq!(f(&rows[&0], "c"), 25.0);
        assert!(rows[&300].get("sys").unwrap().truthy());
        assert!(rows[&400].get("a").is_none());
        assert_eq!(f(&rows[&100], "e"), 100.0);
        assert_eq!(f(&rows[&100], "ea"), 50.0);
        assert_eq!(rows[&100].get("t").unwrap().as_str(), Some("100:1000"));
    }
}
