use crate::apps::Names;
use crate::gpu::{GpuClients, Nvidia, SLOW_EVERY};
use crate::json::{own, put, r1, round_to, set_st, st, Obj, S, V};
use crate::parse::{
    bus_match, cpu_split, memory_summary, parse_cpu_stat, parse_diskstats, parse_loadavg, parse_meminfo, parse_mounts, parse_net_dev,
    parse_psi, CpuStat, DiskStat, NetStat,
};
use crate::procs::Procs;
use crate::sysinfo::{
    battery_paths, battery_sample, cpu_caches, cpu_freq_paths, cpu_model, disk_info, disk_of, find_cpu_temp, find_gpus, gpu_device_sample,
    iface_ipv4, iface_kind, milli, parse_zram, physical_disk, DiskMeta, Gpu, PCI_IDS,
};
use crate::util::{cstr, jn, py_float, read, read_int, read_str, splitlines, strip, wall, monotonic, list_pids};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct View {
    pub procs: bool,
    pub gpu: bool,
    pub gpuprocs: bool,
    pub io: bool,
    pub detail: bool,
    pub battery: bool,
    pub refresh: bool,
    pub nvidia: bool,
}

impl Default for View {
    fn default() -> View {
        View { procs: false, gpu: true, gpuprocs: false, io: false, detail: true, battery: false, refresh: false, nvidia: true }
    }
}

pub struct Sampler {
    pub proc: String,
    pub sys: String,
    prev_cpu: Option<CpuStat>,
    cur_cpu: CpuStat,
    prev_disk: Option<Vec<(String, DiskStat)>>,
    cur_disk: Vec<(String, DiskStat)>,
    prev_net: Option<Vec<(String, NetStat)>>,
    cur_net: Vec<(String, NetStat)>,
    pub prev_t: f64,
    prev_ctxt: Option<i64>,
    pub procs: Procs,
    pub gpu_clients: GpuClients,
    pub nvidia: Nvidia,
    pub gpus: Vec<Gpu>,
    temp_path: String,
    pub bats: Vec<String>,
    ac: Vec<String>,
    static_: Option<V>,
    freq_paths: Vec<String>,
    max_freq: i64,
    slow_bat: Option<V>,
    slow_t: f64,
    disk_meta: HashMap<String, Option<DiskMeta>>,
    net_meta: HashMap<String, Obj>,
    pids: Vec<i64>,
}

fn find<'a, T>(v: &'a Option<Vec<(String, T)>>, k: &str) -> Option<&'a T> {
    v.as_ref()?.iter().find(|e| e.0 == k).map(|e| &e.1)
}

pub fn hostname() -> String {
    let mut b = [0u8; 256];
    let rc = unsafe { libc::gethostname(b.as_mut_ptr() as *mut libc::c_char, b.len()) };
    if rc != 0 {
        return String::new();
    }
    let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    crate::util::decode(&b[..n])
}

impl Sampler {
    pub fn new(proc: &str, sys: &str, names: Option<Names>, me: Option<i64>) -> Sampler {
        let (bats, ac) = battery_paths(sys);
        Sampler {
            proc: proc.to_string(),
            sys: sys.to_string(),
            prev_cpu: None,
            cur_cpu: CpuStat::default(),
            prev_disk: None,
            cur_disk: Vec::new(),
            prev_net: None,
            cur_net: Vec::new(),
            prev_t: 0.0,
            prev_ctxt: None,
            procs: Procs::new(proc, names, me),
            gpu_clients: GpuClients::new(proc),
            nvidia: Nvidia::new(),
            gpus: find_gpus(sys, PCI_IDS),
            temp_path: find_cpu_temp(sys),
            bats,
            ac,
            static_: None,
            freq_paths: Vec::new(),
            max_freq: 0,
            slow_bat: None,
            slow_t: -1e9,
            disk_meta: HashMap::new(),
            net_meta: HashMap::new(),
            pids: Vec::new(),
        }
    }

    pub fn static_info(&mut self) -> V {
        if let Some(s) = &self.static_ {
            return s.clone();
        }
        let mut stat = CpuStat::default();
        parse_cpu_stat(&read(&jn(&[&self.proc, "stat"])).unwrap_or_default(), &mut stat);
        let m = cpu_model(&self.proc);
        let (fp, mf) = cpu_freq_paths(&stat.ids, &self.sys);
        self.freq_paths = fp;
        self.max_freq = mf;
        let mut cpu: Obj = Vec::new();
        put(&mut cpu, "model", own(m.model));
        put(&mut cpu, "vm", V::Bool(m.vm));
        put(&mut cpu, "sockets", V::Int(m.sockets));
        put(&mut cpu, "cores", V::Int(m.cores));
        put(&mut cpu, "mhz", V::Float(m.mhz));
        put(&mut cpu, "logical", V::Int(if stat.ids.is_empty() { 1 } else { stat.ids.len() as i64 }));
        put(&mut cpu, "caches", V::Obj(cpu_caches(&self.sys).into_iter().map(|(k, v)| (S::Own(k), V::Int(v))).collect()));
        put(&mut cpu, "max_mhz", V::Int(self.max_freq));
        let mi = parse_meminfo(&read(&jn(&[&self.proc, "meminfo"])).unwrap_or_default());
        let mut os_name = String::new();
        for line in splitlines(&read("/etc/os-release").unwrap_or_default()) {
            if line.starts_with("PRETTY_NAME=") {
                os_name = strip(line.split_once('=').unwrap().1).trim_matches('"').to_string();
            }
        }
        let gpus: Vec<V> = self
            .gpus
            .iter()
            .map(|g| {
                let mut o: Obj = Vec::new();
                put(&mut o, "card", own(g.card.clone()));
                put(&mut o, "name", own(g.name.clone()));
                put(&mut o, "vendor", own(g.vendor.clone()));
                put(&mut o, "driver", own(g.driver.clone()));
                put(&mut o, "pdev", own(g.pdev.clone()));
                V::Obj(o)
            })
            .collect();
        let mut o: Obj = Vec::new();
        put(&mut o, "cpu", V::Obj(cpu));
        put(&mut o, "mem_total", V::Int(mi.total.unwrap_or(0)));
        put(&mut o, "host", own(hostname()));
        put(&mut o, "os", own(os_name));
        put(&mut o, "gpus", V::Arr(gpus));
        put(&mut o, "battery", V::Bool(!self.bats.is_empty()));
        put(&mut o, "nvidia", V::Bool(self.nvidia.available()));
        let v = V::Obj(o);
        self.static_ = Some(v.clone());
        v
    }

    fn cpu(&mut self, detail: bool) -> V {
        let mut stat = std::mem::take(&mut self.cur_cpu);
        parse_cpu_stat(&read(&jn(&[&self.proc, "stat"])).unwrap_or_default(), &mut stat);
        let prev = self.prev_cpu.as_ref();
        let s = cpu_split(prev.and_then(|p| p.total.as_ref()), stat.total.as_ref());
        let mut o: Obj = Vec::with_capacity(16);
        put(&mut o, "total", V::Float(s.total));
        put(&mut o, "user", V::Float(s.user));
        put(&mut o, "system", V::Float(s.system));
        put(&mut o, "idle", V::Float(s.idle));
        put(&mut o, "iowait", V::Float(s.iowait));
        put(&mut o, "steal", V::Float(s.steal));
        let cores: Vec<V> = stat
            .cores
            .iter()
            .enumerate()
            .map(|(i, c)| V::Float(cpu_split(prev.and_then(|p| p.cores.get(i)), Some(c)).total))
            .collect();
        put(&mut o, "cores", V::Arr(cores));
        let (load, threads) = parse_loadavg(&read(&jn(&[&self.proc, "loadavg"])).unwrap_or_default());
        put(&mut o, "load", V::Arr(load.iter().map(|x| V::Float(*x)).collect()));
        put(&mut o, "threads", V::Int(threads));
        list_pids(&self.proc, &mut self.pids);
        put(&mut o, "procs", V::Int(self.pids.len() as i64));
        let up = read(&jn(&[&self.proc, "uptime"])).filter(|s| !s.is_empty()).unwrap_or_else(|| "0".into());
        let uptime = crate::util::split(&up).next().and_then(py_float).filter(|f| f.is_finite()).map(|f| f as i64).unwrap_or(0);
        put(&mut o, "uptime", V::Int(uptime));
        let ctxt = match self.prev_ctxt {
            Some(pc) if self.prev_t != 0.0 => {
                let dt = (monotonic() - self.prev_t).max(1e-3);
                ((stat.ctxt - pc) as f64 / dt) as i64
            }
            _ => 0,
        };
        put(&mut o, "ctxt", V::Int(ctxt));
        self.prev_ctxt = Some(stat.ctxt);
        let old = self.prev_cpu.replace(stat);
        self.cur_cpu = old.unwrap_or_default();
        if detail && !self.freq_paths.is_empty() {
            let fs: Vec<i64> = self.freq_paths.iter().map(|p| read_int(p).unwrap_or(0)).filter(|f| *f > 0).collect();
            if fs.is_empty() {
                put(&mut o, "freq", V::Null);
            } else {
                let sum: i64 = fs.iter().sum();
                put(&mut o, "freq", V::Int((sum as f64 / fs.len() as f64 / 1000.0) as i64));
            }
            put(&mut o, "freqs", V::Arr(fs.iter().map(|f| V::Int(f.div_euclid(1000))).collect()));
        } else {
            put(&mut o, "freq", V::Null);
        }
        let temp = if self.temp_path.is_empty() { None } else { milli(read_int(&self.temp_path)) };
        put(&mut o, "temp", temp.map(V::Float).unwrap_or(V::Null));
        V::Obj(o)
    }

    fn memory(&self) -> V {
        let mi = parse_meminfo(&read(&jn(&[&self.proc, "meminfo"])).unwrap_or_default());
        let psi = parse_psi(&read(&jn(&[&self.proc, "pressure", "memory"])).unwrap_or_default());
        let m = memory_summary(&mi, Some(parse_zram(&self.sys)), Some(psi));
        let mut o: Obj = Vec::with_capacity(20);
        put(&mut o, "total", V::Int(m.total));
        put(&mut o, "used", V::Int(m.used));
        put(&mut o, "avail", V::Int(m.avail));
        put(&mut o, "free", V::Int(m.free));
        put(&mut o, "app", V::Int(m.app));
        put(&mut o, "wired", V::Int(m.wired));
        put(&mut o, "cached", V::Int(m.cached));
        put(&mut o, "buffers", V::Int(m.buffers));
        put(&mut o, "shmem", V::Int(m.shmem));
        put(&mut o, "dirty", V::Int(m.dirty));
        put(&mut o, "compressed", V::Int(m.compressed));
        put(&mut o, "zram_orig", V::Int(m.zram_orig));
        put(&mut o, "zram", V::Bool(m.zram));
        put(&mut o, "swap_total", V::Int(m.swap_total));
        put(&mut o, "swap_used", V::Int(m.swap_used));
        put(&mut o, "committed", V::Int(m.committed));
        put(&mut o, "commit_limit", V::Int(m.commit_limit));
        put(&mut o, "pressure", V::Float(m.pressure));
        put(&mut o, "level", st(m.level));
        put(&mut o, "psi", m.psi.map(V::Float).unwrap_or(V::Int(-1)));
        V::Obj(o)
    }

    pub fn disks(&mut self, elapsed: f64) -> Vec<V> {
        let mut stats = std::mem::take(&mut self.cur_disk);
        parse_diskstats(&read(&jn(&[&self.proc, "diskstats"])).unwrap_or_default(), &mut stats);
        let mut out: Vec<(bool, String, V)> = Vec::new();
        for (name, s) in &stats {
            if !self.disk_meta.contains_key(name) {
                let meta = if physical_disk(name, &self.sys) { Some(disk_info(name, &self.sys)) } else { None };
                self.disk_meta.insert(name.clone(), meta);
            }
            let meta = match &self.disk_meta[name] {
                Some(m) => m,
                None => continue,
            };
            let p = find(&self.prev_disk, name);
            let (mut r, mut w, mut busy, mut resp) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            if let Some(p) = p {
                if elapsed > 0.0 {
                    r = (s.rsec - p.rsec).max(0) as f64 * 512.0 / elapsed;
                    w = (s.wsec - p.wsec).max(0) as f64 * 512.0 / elapsed;
                    busy = crate::util::clamp((s.busy - p.busy).max(0) as f64 / (elapsed * 10.0));
                    let ios = (s.reads - p.reads) + (s.writes - p.writes);
                    if ios > 0 {
                        resp = ((s.rms - p.rms) + (s.wms - p.wms)) as f64 / ios as f64;
                    }
                }
            }
            let mut o: Obj = Vec::with_capacity(11);
            put(&mut o, "name", own(meta.name.clone()));
            put(&mut o, "model", own(meta.model.clone()));
            put(&mut o, "size", V::Int(meta.size));
            put(&mut o, "kind", st(meta.kind));
            put(&mut o, "removable", V::Bool(meta.removable));
            put(&mut o, "r", V::Int(r as i64));
            put(&mut o, "w", V::Int(w as i64));
            put(&mut o, "busy", V::Float(r1(busy)));
            put(&mut o, "resp", V::Float(r1(if resp > 0.0 { resp } else { 0.0 })));
            put(&mut o, "rt", V::Int(s.rsec * 512));
            put(&mut o, "wt", V::Int(s.wsec * 512));
            out.push((meta.removable, meta.name.clone(), V::Obj(o)));
        }
        let old = self.prev_disk.replace(stats);
        self.cur_disk = old.unwrap_or_default();
        out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        out.into_iter().map(|x| x.2).collect()
    }

    pub fn network(&mut self, elapsed: f64, slow: bool) -> Vec<V> {
        let mut stats = std::mem::take(&mut self.cur_net);
        parse_net_dev(&read(&jn(&[&self.proc, "net", "dev"])).unwrap_or_default(), &mut stats);
        let mut out: Vec<(u8, String, V)> = Vec::new();
        for (name, s) in &stats {
            if name == "lo" {
                continue;
            }
            if slow || !self.net_meta.contains_key(name) {
                let kind = iface_kind(name, &self.sys);
                let base = jn(&[&self.sys, "class", "net", name]);
                let speed = read_int(&jn(&[&base, "speed"]));
                let oper = read_str(&jn(&[&base, "operstate"]));
                let mut m: Obj = Vec::with_capacity(14);
                put(&mut m, "name", own(name.clone()));
                put(&mut m, "kind", st(kind));
                put(&mut m, "up", V::Bool(oper == "up" || oper == "unknown" && kind != "virtual"));
                put(&mut m, "speed", match speed {
                    Some(s) if s > 0 => V::Int(s),
                    _ => V::Null,
                });
                put(&mut m, "mac", own(read_str(&jn(&[&base, "address"]))));
                put(&mut m, "ip", own(iface_ipv4(name)));
                self.net_meta.insert(name.clone(), m);
            }
            let meta = &self.net_meta[name];
            let p = find(&self.prev_net, name);
            let (mut rx, mut tx, mut rxp, mut txp) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            if let Some(p) = p {
                if elapsed > 0.0 {
                    rx = (s.rx - p.rx).max(0) as f64 / elapsed;
                    tx = (s.tx - p.tx).max(0) as f64 / elapsed;
                    rxp = (s.rxp - p.rxp).max(0) as f64 / elapsed;
                    txp = (s.txp - p.txp).max(0) as f64 / elapsed;
                }
            }
            let mut o = meta.clone();
            for (k, v) in [
                ("rx", rx as i64),
                ("tx", tx as i64),
                ("rxp", rxp as i64),
                ("txp", txp as i64),
                ("rxt", s.rx),
                ("txt", s.tx),
                ("rxpt", s.rxp),
                ("txpt", s.txp),
            ] {
                set_st(&mut o, k, V::Int(v));
            }
            let kind = match o[1].1.as_str() {
                Some("ethernet") => 0,
                Some("wifi") => 1,
                Some("cellular") => 2,
                Some("vpn") => 3,
                Some("virtual") => 4,
                _ => 5,
            };
            out.push((kind, name.clone(), V::Obj(o)));
        }
        let old = self.prev_net.replace(stats);
        self.cur_net = old.unwrap_or_default();
        out.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        out.into_iter().map(|x| x.2).collect()
    }

    pub fn volumes(&self) -> V {
        let mut out = Vec::new();
        for m in parse_mounts(&read(&jn(&[&self.proc, "self", "mounts"])).unwrap_or_default()) {
            let c = match cstr(&m.point) {
                Some(c) => c,
                None => continue,
            };
            let mut sv: libc::statvfs = unsafe { std::mem::zeroed() };
            if unsafe { libc::statvfs(c.as_ptr(), &mut sv) } != 0 {
                continue;
            }
            let fr = sv.f_frsize as i128;
            let total = sv.f_blocks as i128 * fr;
            if total <= 0 {
                continue;
            }
            let free = sv.f_bavail as i128 * fr;
            let used = total - sv.f_bfree as i128 * fr;
            let mut o: Obj = Vec::with_capacity(7);
            let disk = disk_of(&m.source, &self.sys);
            put(&mut o, "source", own(m.source));
            put(&mut o, "point", own(m.point));
            put(&mut o, "fs", own(m.fs));
            put(&mut o, "total", V::Int(total as i64));
            put(&mut o, "used", V::Int(used as i64));
            put(&mut o, "free", V::Int(free as i64));
            put(&mut o, "disk", own(disk));
            out.push(V::Obj(o));
        }
        V::Arr(out)
    }

    fn gpu(&mut self, want_clients: bool) -> (Vec<V>, HashMap<i64, (f64, i64)>) {
        let mut out = Vec::new();
        let (per_pid, dev_busy) = if want_clients { self.gpu_clients.sample(monotonic()) } else { (HashMap::new(), HashMap::new()) };
        let empty = Vec::new();
        let nv = if self.nvidia.running() { &self.nvidia.last } else { &empty };
        let nvidia_count = self.gpus.iter().filter(|x| x.vendor_id == "10de").count();
        for g in &self.gpus {
            let mut s = gpu_device_sample(g);
            let mut src: &'static str = if matches!(s.busy, V::Null) { "" } else { "sysfs" };
            if g.vendor_id == "10de" || g.driver == "nvidia" {
                let mut hit = None;
                for (bus, v) in nv.iter() {
                    if bus_match(bus, &g.pdev) {
                        hit = Some(v);
                    }
                }
                if hit.is_none() && nv.len() == 1 && nvidia_count == 1 {
                    hit = Some(&nv[0].1);
                }
                if let Some(h) = hit {
                    if let Some(x) = h.busy {
                        s.busy = V::Float(x);
                    }
                    if let Some(x) = h.vram_used {
                        s.vram_used = V::Int(x);
                    }
                    if let Some(x) = h.vram_total {
                        s.vram_total = V::Int(x);
                    }
                    if let Some(x) = h.temp {
                        s.temp = V::Float(x);
                    }
                    if let Some(x) = h.power {
                        s.power = V::Float(x);
                    }
                    if let Some(x) = h.freq {
                        s.freq = V::Float(x);
                    }
                    if let Some(x) = h.max_freq {
                        s.max_freq = V::Float(x);
                    }
                    src = "nvidia-smi";
                }
            }
            let db = dev_busy.get(&g.pdev);
            if matches!(s.busy, V::Null) {
                if let Some(d) = db {
                    s.busy = V::Float(d.busy);
                    src = "fdinfo";
                }
            }
            let shared = matches!(s.vram_total, V::Null);
            let mut o: Obj = Vec::with_capacity(17);
            put(&mut o, "busy", s.busy);
            put(&mut o, "vram_used", s.vram_used);
            put(&mut o, "vram_total", s.vram_total);
            put(&mut o, "gtt_used", s.gtt_used);
            put(&mut o, "gtt_total", s.gtt_total);
            put(&mut o, "freq", s.freq);
            put(&mut o, "max_freq", s.max_freq);
            put(&mut o, "temp", s.temp);
            put(&mut o, "power", s.power);
            if let Some(d) = db {
                put(&mut o, "engines", V::Obj(d.engines.iter().map(|(k, v)| (S::Own(k.clone()), V::Float(*v))).collect()));
                put(&mut o, "clients", V::Int(d.clients));
            }
            put(&mut o, "card", own(g.card.clone()));
            put(&mut o, "name", own(g.name.clone()));
            put(&mut o, "vendor", own(g.vendor.clone()));
            put(&mut o, "driver", own(g.driver.clone()));
            put(&mut o, "src", st(if !src.is_empty() { src } else if want_clients { "fdinfo" } else { "" }));
            put(&mut o, "shared", V::Bool(shared));
            out.push(V::Obj(o));
        }
        (out, per_pid)
    }

    pub fn tick(&mut self, view: &View, interval: f64, now: Option<f64>) -> Obj {
        let now = now.unwrap_or_else(monotonic);
        let elapsed = if self.prev_t != 0.0 { now - self.prev_t } else { 0.0 };
        let slow = now - self.slow_t >= SLOW_EVERY || view.refresh;
        let mut out: Obj = Vec::with_capacity(14);
        put(&mut out, "type", st("tick"));
        put(&mut out, "t", V::Float(round_to(wall(), 3)));
        put(&mut out, "dt", if elapsed != 0.0 { V::Float(r1(elapsed)) } else { V::Int(0) });
        let cpu = self.cpu(view.detail);
        put(&mut out, "cpu", cpu);
        let mem = self.memory();
        put(&mut out, "mem", mem);
        let disks = self.disks(elapsed);
        put(&mut out, "disks", V::Arr(disks));
        let net = self.network(elapsed, slow);
        put(&mut out, "net", V::Arr(net));
        let want_gpu_procs = view.gpuprocs;
        let per_pid = if view.gpu {
            if self.nvidia.available() && view.nvidia {
                self.nvidia.start(interval);
            }
            let (g, p) = self.gpu(want_gpu_procs);
            put(&mut out, "gpus", V::Arr(g));
            p
        } else {
            self.nvidia.stop();
            HashMap::new()
        };
        if slow {
            let vols = self.volumes();
            let bat = battery_sample(&self.bats, &self.ac).unwrap_or(V::Null);
            self.slow_bat = Some(bat);
            self.slow_t = now;
            put(&mut out, "volumes", vols);
        } else if view.battery && !self.bats.is_empty() {
            self.slow_bat = Some(battery_sample(&self.bats, &self.ac).unwrap_or(V::Null));
        }
        put(&mut out, "battery", self.slow_bat.clone().unwrap_or(V::Null));
        if !want_gpu_procs {
            self.gpu_clients.prev.clear();
            self.gpu_clients.prev_t = 0.0;
            self.gpu_clients.fds.clear();
        }
        if view.procs {
            let pids = std::mem::take(&mut self.pids);
            let rows = self.procs.sample(now, view.io, &per_pid, Some(&pids));
            self.pids = pids;
            put(&mut out, "procs", V::Arr(rows));
            let named = self.procs.names.as_ref().is_some_and(|n| n.ready);
            put(&mut out, "named", V::Bool(named));
        } else {
            self.procs.prev.clear();
            self.procs.prev_t = 0.0;
        }
        self.prev_t = now;
        out
    }

    pub fn prime(&mut self, view: &View) {
        let now = monotonic();
        if view.procs && self.procs.prev.is_empty() {
            self.procs.sample(now, view.io, &HashMap::new(), None);
        }
        if view.gpuprocs && self.gpu_clients.prev_t == 0.0 {
            self.gpu_clients.sample(now);
        }
    }

    pub fn close(&mut self) {
        self.nvidia.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{w, Tmp, MEMINFO, NET_DEV_1, NET_DEV_2, PROC_STAT_1, PROC_STAT_2};

    const DISKSTATS_1: &str = "   7       0 loop0 100 0 2000 10 0 0 0 0 0 20 30 0 0 0 0\n   8       0 sda 1000 10 20000 500 2000 20 40000 900 0 1500 1400 0 0 0 0\n   8       1 sda1 900 10 18000 450 1900 20 38000 850 0 1400 1300 0 0 0 0\n 259       0 nvme0n1 10 0 80 1 0 0 0 0 0 1 1 0 0 0 0\n 252       0 zram0 50 0 400 0 60 0 480 0 0 2 2 0 0 0 0\n";
    const DISKSTATS_2: &str = "   7       0 loop0 100 0 2000 10 0 0 0 0 0 20 30 0 0 0 0\n   8       0 sda 1100 10 22048 600 2100 20 44096 1000 0 2000 1600 0 0 0 0\n   8       1 sda1 1000 10 20048 550 2000 20 42096 950 0 1900 1500 0 0 0 0\n 259       0 nvme0n1 10 0 80 1 0 0 0 0 0 1 1 0 0 0 0\n 252       0 zram0 50 0 400 0 60 0 480 0 0 2 2 0 0 0 0\n";

    fn g<'a>(v: &'a V, k: &str) -> &'a V {
        v.get(k).unwrap()
    }

    #[test]
    fn disk_rates() {
        let t = Tmp::new();
        for (n, size) in [("sda", 2000), ("nvme0n1", 0)] {
            w(&t.p(&format!("sys/block/{}/size", n)), &size.to_string());
            w(&t.p(&format!("sys/block/{}/device/model", n)), "Disk");
        }
        let mut s = Sampler::new(&t.p("proc"), &t.p("sys"), None, None);
        w(&t.p("proc/diskstats"), DISKSTATS_1);
        s.disks(0.0);
        w(&t.p("proc/diskstats"), DISKSTATS_2);
        let out = s.disks(2.0);
        assert_eq!(out.len(), 1);
        let d = &out[0];
        assert_eq!(g(d, "name").as_str(), Some("sda"));
        assert_eq!(g(d, "r").as_i64(), Some(2048 * 512 / 2));
        assert_eq!(g(d, "w").as_i64(), Some(4096 * 512 / 2));
        assert_eq!(g(d, "busy").as_f64(), Some(25.0));
        assert_eq!(g(d, "resp").as_f64(), Some(1.0));
    }

    #[test]
    fn net_rates() {
        let t = Tmp::new();
        for n in ["eth0", "wlan0"] {
            std::fs::create_dir_all(t.p(&format!("sys/class/net/{}/device", n))).unwrap();
            w(&t.p(&format!("sys/class/net/{}/operstate", n)), if n == "eth0" { "up" } else { "down" });
            w(&t.p(&format!("sys/class/net/{}/speed", n)), if n == "eth0" { "1000" } else { "-1" });
        }
        std::fs::create_dir_all(t.p("sys/class/net/wlan0/wireless")).unwrap();
        let mut s = Sampler::new(&t.p("proc"), &t.p("sys"), None, None);
        w(&t.p("proc/net/dev"), NET_DEV_1);
        s.network(0.0, true);
        w(&t.p("proc/net/dev"), NET_DEV_2);
        let out = s.network(2.0, false);
        assert_eq!(out.len(), 2);
        let e = &out[0];
        assert_eq!(g(e, "name").as_str(), Some("eth0"));
        assert_eq!(
            (g(e, "rx").as_i64(), g(e, "tx").as_i64(), g(e, "rxp").as_i64(), g(e, "txp").as_i64()),
            (Some(100000), Some(5000), Some(100), Some(25))
        );
        assert!(g(e, "up").truthy());
        assert_eq!(g(e, "speed").as_i64(), Some(1000));
        assert!(!g(&out[1], "up").truthy());
        assert!(matches!(g(&out[1], "speed"), V::Null));
        assert_eq!(g(&out[1], "kind").as_str(), Some("wifi"));
    }

    #[test]
    fn tick_shape() {
        let t = Tmp::new();
        w(&t.p("proc/stat"), PROC_STAT_1);
        w(&t.p("proc/meminfo"), MEMINFO);
        w(&t.p("proc/loadavg"), "0.1 0.2 0.3 1/100 5\n");
        w(&t.p("proc/uptime"), "1234.5 100.0\n");
        w(&t.p("proc/diskstats"), "");
        w(&t.p("proc/net/dev"), NET_DEV_1);
        w(&t.p("proc/self/mounts"), "");
        std::fs::create_dir_all(t.p("sys")).unwrap();
        let mut s = Sampler::new(&t.p("proc"), &t.p("sys"), None, None);
        let info = s.static_info();
        assert_eq!(g(g(&info, "cpu"), "logical").as_i64(), Some(2));
        assert!(!g(&info, "battery").truthy());
        assert_eq!(g(&info, "gpus").to_json(), "[]");
        s.tick(&View::default(), 1.0, Some(1.0));
        w(&t.p("proc/stat"), PROC_STAT_2);
        let v = View { procs: true, ..View::default() };
        let tk = V::Obj(s.tick(&v, 1.0, Some(2.0)));
        assert_eq!(g(&tk, "type").as_str(), Some("tick"));
        assert_eq!(g(g(&tk, "cpu"), "total").as_f64(), Some(44.4));
        assert_eq!(g(g(&tk, "cpu"), "cores").to_json(), "[71.4,27.3]");
        assert_eq!(g(g(&tk, "cpu"), "threads").as_i64(), Some(100));
        assert_eq!(g(g(&tk, "cpu"), "uptime").as_i64(), Some(1234));
        assert_eq!(g(g(&tk, "mem"), "total").as_i64(), Some(8000000 * 1024));
        assert_eq!(g(&tk, "gpus").to_json(), "[]");
        assert!(matches!(g(&tk, "battery"), V::Null));
        assert_eq!(g(&tk, "procs").to_json(), "[]");
        assert_eq!(g(&tk, "dt").to_json(), "1.0");
        let keys: Vec<&str> = match &tk {
            V::Obj(o) => o.iter().map(|e| e.0.as_str()).collect(),
            _ => vec![],
        };
        assert_eq!(keys, vec!["type", "t", "dt", "cpu", "mem", "disks", "net", "gpus", "battery", "procs", "named"]);
    }
}
