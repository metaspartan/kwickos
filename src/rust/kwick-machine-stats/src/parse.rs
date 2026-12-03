use crate::json::r1;
use crate::util::{basename, clamp, is_ws, join_ws, py_float, py_int, split, splitlines, strip};

pub const PF_KTHREAD: i64 = 0x00200000;

#[derive(Clone, Default, Debug)]
pub struct CpuStat {
    pub total: Option<[i64; 8]>,
    pub ids: Vec<i64>,
    pub cores: Vec<[i64; 8]>,
    pub ctxt: i64,
    pub intr: i64,
    pub running: i64,
    pub blocked: i64,
}

fn eight(parts: &[&str]) -> [i64; 8] {
    let mut a = [0i64; 8];
    for (i, p) in parts.iter().skip(1).take(8).enumerate() {
        a[i] = py_int(p).unwrap_or(0);
    }
    a
}

pub fn parse_cpu_stat(text: &str, out: &mut CpuStat) {
    out.total = None;
    out.ids.clear();
    out.cores.clear();
    out.ctxt = 0;
    out.intr = 0;
    out.running = 0;
    out.blocked = 0;
    let mut cores: Vec<(i64, [i64; 8])> = Vec::new();
    let mut parts: Vec<&str> = Vec::with_capacity(16);
    for line in splitlines(text) {
        parts.clear();
        parts.extend(split(line));
        if parts.is_empty() {
            continue;
        }
        let key = parts[0];
        if key == "cpu" {
            out.total = Some(eight(&parts));
        } else if key.starts_with("cpu") && key.len() > 3 && key[3..].bytes().all(|c| c.is_ascii_digit()) {
            if let Ok(id) = key[3..].parse::<i64>() {
                let v = eight(&parts);
                if let Some(e) = cores.iter_mut().find(|e| e.0 == id) {
                    e.1 = v;
                } else {
                    cores.push((id, v));
                }
            }
        } else if parts.len() > 1 {
            let v = py_int(parts[1]).unwrap_or(0);
            match key {
                "ctxt" => out.ctxt = v,
                "intr" => out.intr = v,
                "procs_running" => out.running = v,
                "procs_blocked" => out.blocked = v,
                _ => {}
            }
        }
    }
    cores.sort_by_key(|e| e.0);
    for (id, v) in cores {
        out.ids.push(id);
        out.cores.push(v);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    pub total: f64,
    pub user: f64,
    pub system: f64,
    pub idle: f64,
    pub iowait: f64,
    pub steal: f64,
}

const NO_SPLIT: Split = Split { total: 0.0, user: 0.0, system: 0.0, idle: 100.0, iowait: 0.0, steal: 0.0 };

pub fn cpu_split(prev: Option<&[i64; 8]>, cur: Option<&[i64; 8]>) -> Split {
    let (p, c) = match (prev, cur) {
        (Some(p), Some(c)) => (p, c),
        _ => return NO_SPLIT,
    };
    let mut d = [0i64; 8];
    for i in 0..8 {
        d[i] = (c[i] - p[i]).max(0);
    }
    let span: i64 = d.iter().sum();
    if span <= 0 {
        return NO_SPLIT;
    }
    let span = span as f64;
    let user = (d[0] + d[1]) as f64 * 100.0 / span;
    let system = (d[2] + d[5] + d[6]) as f64 * 100.0 / span;
    let idle = d[3] as f64 * 100.0 / span;
    let iowait = d[4] as f64 * 100.0 / span;
    let steal = d[7] as f64 * 100.0 / span;
    Split { total: r1(clamp(100.0 - idle - iowait)), user: r1(user), system: r1(system), idle: r1(idle + iowait), iowait: r1(iowait), steal: r1(steal) }
}

#[derive(Clone, Default, Debug)]
pub struct MemInfo {
    pub total: Option<i64>,
    pub free: Option<i64>,
    pub avail: Option<i64>,
    pub cached: Option<i64>,
    pub buffers: Option<i64>,
    pub shmem: Option<i64>,
    pub anon: Option<i64>,
    pub sunreclaim: Option<i64>,
    pub sreclaimable: Option<i64>,
    pub kstack: Option<i64>,
    pub pagetables: Option<i64>,
    pub secpagetables: Option<i64>,
    pub mlocked: Option<i64>,
    pub swap_total: Option<i64>,
    pub swap_free: Option<i64>,
    pub swap_cached: Option<i64>,
    pub dirty: Option<i64>,
    pub committed: Option<i64>,
    pub commit_limit: Option<i64>,
    pub hugepages_total: Option<i64>,
}

impl MemInfo {
    fn slot(&mut self, k: &str) -> Option<&mut Option<i64>> {
        Some(match k {
            "MemTotal" => &mut self.total,
            "MemFree" => &mut self.free,
            "MemAvailable" => &mut self.avail,
            "Cached" => &mut self.cached,
            "Buffers" => &mut self.buffers,
            "Shmem" => &mut self.shmem,
            "AnonPages" => &mut self.anon,
            "SUnreclaim" => &mut self.sunreclaim,
            "SReclaimable" => &mut self.sreclaimable,
            "KernelStack" => &mut self.kstack,
            "PageTables" => &mut self.pagetables,
            "SecPageTables" => &mut self.secpagetables,
            "Mlocked" => &mut self.mlocked,
            "SwapTotal" => &mut self.swap_total,
            "SwapFree" => &mut self.swap_free,
            "SwapCached" => &mut self.swap_cached,
            "Dirty" => &mut self.dirty,
            "Committed_AS" => &mut self.committed,
            "CommitLimit" => &mut self.commit_limit,
            "HugePages_Total" => &mut self.hugepages_total,
            _ => return None,
        })
    }
}

pub fn parse_meminfo(text: &str) -> MemInfo {
    let mut out = MemInfo::default();
    for line in splitlines(text) {
        let (k, v) = match line.split_once(':') {
            Some(x) => x,
            None => continue,
        };
        let mut it = split(v);
        let first = match it.next() {
            Some(f) => f,
            None => continue,
        };
        let n = match py_int(first) {
            Some(n) => n,
            None => continue,
        };
        let val = match it.next() {
            Some(u) if u.to_lowercase() == "kb" => n * 1024,
            _ => n,
        };
        if let Some(s) = out.slot(strip(k)) {
            *s = Some(val);
        }
    }
    out
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Zram {
    pub devices: i64,
    pub orig: i64,
    pub compr: i64,
    pub used: i64,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Psi {
    pub some: Option<f64>,
    pub full: Option<f64>,
}

pub fn parse_psi(text: &str) -> Psi {
    let mut out = Psi::default();
    for line in splitlines(text) {
        let parts: Vec<&str> = split(line).collect();
        if parts.is_empty() || !(parts[0] == "some" || parts[0] == "full") {
            continue;
        }
        for p in &parts[1..] {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            if k == "avg10" {
                if let Some(f) = py_float(v) {
                    if parts[0] == "some" {
                        out.some = Some(f);
                    } else {
                        out.full = Some(f);
                    }
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct MemSummary {
    pub total: i64,
    pub used: i64,
    pub avail: i64,
    pub free: i64,
    pub app: i64,
    pub wired: i64,
    pub cached: i64,
    pub buffers: i64,
    pub shmem: i64,
    pub dirty: i64,
    pub compressed: i64,
    pub zram_orig: i64,
    pub zram: bool,
    pub swap_total: i64,
    pub swap_used: i64,
    pub committed: i64,
    pub commit_limit: i64,
    pub pressure: f64,
    pub level: &'static str,
    pub psi: Option<f64>,
}

pub fn memory_summary(mi: &MemInfo, zram: Option<Zram>, psi: Option<Psi>) -> MemSummary {
    let g = |v: Option<i64>| v.unwrap_or(0);
    let zram = zram.unwrap_or_default();
    let total = g(mi.total);
    let free = g(mi.free);
    let avail = mi.avail.unwrap_or(free + g(mi.cached) + g(mi.buffers));
    let used = (total - avail).max(0);
    let shmem = g(mi.shmem);
    let app = g(mi.anon) + shmem;
    let wired = g(mi.sunreclaim) + g(mi.kstack) + g(mi.pagetables) + g(mi.secpagetables) + g(mi.mlocked);
    let cached = (g(mi.cached) + g(mi.buffers) + g(mi.sreclaimable) - shmem).max(0);
    let swap_total = g(mi.swap_total);
    let swap_used = (swap_total - g(mi.swap_free) - g(mi.swap_cached)).max(0);
    let psi = psi.unwrap_or_default();
    let some = psi.some;
    let full = psi.full;
    let avail_pct = if total != 0 { avail as f64 * 100.0 / total as f64 } else { 100.0 };
    let a = 100.0 - avail_pct * 1.25;
    let b = some.unwrap_or(0.0) * 2.0;
    let c = full.unwrap_or(0.0) * 4.0;
    let mut m = a;
    if b > m {
        m = b;
    }
    if c > m {
        m = c;
    }
    let pressure = clamp(m);
    let level = if full.unwrap_or(0.0) >= 10.0 || avail_pct < 5.0 {
        "critical"
    } else if some.unwrap_or(0.0) >= 10.0 || avail_pct < 15.0 {
        "warning"
    } else {
        "normal"
    };
    MemSummary {
        total,
        used,
        avail,
        free,
        app,
        wired,
        cached,
        buffers: g(mi.buffers),
        shmem,
        dirty: g(mi.dirty),
        compressed: if zram.used != 0 { zram.used } else { zram.compr },
        zram_orig: zram.orig,
        zram: zram.devices > 0,
        swap_total,
        swap_used,
        committed: g(mi.committed),
        commit_limit: g(mi.commit_limit),
        pressure: r1(pressure),
        level,
        psi: some,
    }
}

pub fn parse_loadavg(text: &str) -> ([f64; 3], i64) {
    let f: Vec<&str> = split(text).collect();
    let mut load = [0.0; 3];
    if f.len() >= 3 {
        match (py_float(f[0]), py_float(f[1]), py_float(f[2])) {
            (Some(a), Some(b), Some(c)) => load = [a, b, c],
            _ => {}
        }
    }
    let mut threads = 0;
    if f.len() > 3 && f[3].contains('/') {
        if let Some(t) = f[3].split('/').nth(1).and_then(py_int) {
            threads = t;
        }
    }
    (load, threads)
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct DiskStat {
    pub reads: i64,
    pub rsec: i64,
    pub rms: i64,
    pub writes: i64,
    pub wsec: i64,
    pub wms: i64,
    pub busy: i64,
}

pub fn parse_diskstats(text: &str, out: &mut Vec<(String, DiskStat)>) {
    out.clear();
    let mut f: Vec<&str> = Vec::with_capacity(20);
    'l: for line in splitlines(text) {
        f.clear();
        f.extend(split(line));
        if f.len() < 14 {
            continue;
        }
        let mut v = [0i64; 11];
        for i in 0..11 {
            match py_int(f[3 + i]) {
                Some(x) => v[i] = x,
                None => continue 'l,
            }
        }
        let s = DiskStat { reads: v[0], rsec: v[2], rms: v[3], writes: v[4], wsec: v[6], wms: v[7], busy: v[9] };
        if let Some(e) = out.iter_mut().find(|e| e.0 == f[2]) {
            e.1 = s;
        } else {
            out.push((f[2].to_string(), s));
        }
    }
}

pub fn unescape(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == '\\' && i + 3 < b.len() &&(1..=3).all(|k| ('0'..='7').contains(&b[i + k])) {
            let v = (b[i + 1] as u32 - 48) * 64 + (b[i + 2] as u32 - 48) * 8 + (b[i + 3] as u32 - 48);
            out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
            i += 4;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

pub const PSEUDO_FS: &[&str] = &[
    "proc", "sysfs", "devtmpfs", "devpts", "tmpfs", "cgroup", "cgroup2", "securityfs", "pstore", "bpf", "debugfs", "tracefs", "configfs",
    "fusectl", "mqueue", "hugetlbfs", "autofs", "efivarfs", "binfmt_misc", "rpc_pipefs", "nsfs", "ramfs", "squashfs", "overlay", "fuse.portal",
    "fuse.gvfsd-fuse", "selinuxfs", "rootfs", "zfs_snapshot",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    pub source: String,
    pub point: String,
    pub fs: String,
}

pub fn parse_mounts(text: &str) -> Vec<Mount> {
    let mut out: Vec<Mount> = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for line in splitlines(text) {
        let f: Vec<&str> = split(line).collect();
        if f.len() < 3 {
            continue;
        }
        let src = unescape(f[0]);
        let point = unescape(f[1]);
        let fs = f[2];
        if PSEUDO_FS.contains(&fs)
            || !src.starts_with("/dev/") && !["nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "9p", "virtiofs"].contains(&fs)
        {
            continue;
        }
        if point.starts_with("/snap/") || point.starts_with("/var/lib/docker/") || point.starts_with("/run/credentials") {
            continue;
        }
        let key = (src.clone(), fs.to_string());
        if seen.contains(&key) && !["nfs", "nfs4", "cifs", "smb3", "9p", "virtiofs"].contains(&fs) {
            continue;
        }
        seen.push(key);
        out.push(Mount { source: src, point, fs: fs.to_string() });
    }
    out
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct NetStat {
    pub rx: i64,
    pub rxp: i64,
    pub tx: i64,
    pub txp: i64,
}

pub fn parse_net_dev(text: &str, out: &mut Vec<(String, NetStat)>) {
    out.clear();
    let mut f: Vec<&str> = Vec::with_capacity(20);
    for line in splitlines(text).into_iter().skip(2) {
        let (name, rest) = match line.split_once(':') {
            Some(x) => x,
            None => continue,
        };
        f.clear();
        f.extend(split(rest));
        if f.len() < 16 {
            continue;
        }
        let s = match (py_int(f[0]), py_int(f[1]), py_int(f[8]), py_int(f[9])) {
            (Some(rx), Some(rxp), Some(tx), Some(txp)) => NetStat { rx, rxp, tx, txp },
            _ => continue,
        };
        let name = strip(name);
        if let Some(e) = out.iter_mut().find(|e| e.0 == name) {
            e.1 = s;
        } else {
            out.push((name.to_string(), s));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PidStat {
    pub comm: (usize, usize),
    pub state: (usize, usize),
    pub ppid: i64,
    pub flags: i64,
    pub utime: i64,
    pub stime: i64,
    pub nice: i64,
    pub threads: i64,
    pub start: i64,
    pub rss: i64,
}

fn ascii_int(b: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(b).ok()?;
    if let Some(d) = s.strip_prefix('-') {
        if !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()) {
            return d.parse::<i64>().ok().map(|v| -v);
        }
    } else if !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()) {
        return s.parse().ok();
    }
    py_int(s)
}

pub fn parse_pid_stat(b: &[u8]) -> Option<PidStat> {
    let close = b.iter().rposition(|&c| c == b')')?;
    let open = b.iter().position(|&c| c == b'(')?;
    let comm = if open + 1 <= close { (open + 1, close) } else { (0, 0) };
    let rest_start = close + 2;
    if rest_start > b.len() {
        return None;
    }
    let rest = &b[rest_start..];
    let mut f: [(usize, usize); 22] = [(0, 0); 22];
    let mut n = 0;
    let mut i = 0;
    let wsb = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c | 0x1c..=0x1f);
    while i < rest.len() && n < 22 {
        while i < rest.len() && wsb(rest[i]) {
            i += 1;
        }
        if i >= rest.len() {
            break;
        }
        let s = i;
        while i < rest.len() && !wsb(rest[i]) {
            i += 1;
        }
        f[n] = (rest_start + s, rest_start + i);
        n += 1;
    }
    if n < 22 {
        return None;
    }
    let num = |k: usize| ascii_int(&b[f[k].0..f[k].1]);
    Some(PidStat {
        comm,
        state: f[0],
        ppid: num(1)?,
        flags: num(6)?,
        utime: num(11)?,
        stime: num(12)?,
        nice: num(16)?,
        threads: num(17)?,
        start: num(19)?,
        rss: num(21)?,
    })
}

pub fn parse_statm(b: &[u8]) -> (i64, i64) {
    let s = String::from_utf8_lossy(b);
    let mut it = split(&s);
    let _ = it.next();
    match (it.next().and_then(py_int), it.next().and_then(py_int)) {
        (Some(a), Some(c)) => (a, c),
        _ => (0, 0),
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct PidIo {
    pub read_bytes: Option<i64>,
    pub write_bytes: Option<i64>,
    pub rchar: Option<i64>,
    pub wchar: Option<i64>,
}

impl PidIo {
    pub fn any(&self) -> bool {
        self.read_bytes.is_some() || self.write_bytes.is_some() || self.rchar.is_some() || self.wchar.is_some()
    }
}

pub fn parse_pid_io(text: &str) -> PidIo {
    let mut out = PidIo::default();
    for line in splitlines(text) {
        let (k, v) = line.split_once(':').unwrap_or((line, ""));
        let slot = match k {
            "read_bytes" => &mut out.read_bytes,
            "write_bytes" => &mut out.write_bytes,
            "rchar" => &mut out.rchar,
            "wchar" => &mut out.wchar,
            _ => continue,
        };
        if let Some(n) = py_int(v) {
            *slot = Some(n);
        }
    }
    out
}

pub fn parse_size(value: &str, unit: &str) -> i64 {
    let m = match unit.to_lowercase().as_str() {
        "" | "b" => 1,
        "kib" | "kb" => 1024,
        "mib" | "mb" => 1048576,
        "gib" | "gb" => 1073741824,
        _ => 1,
    };
    match py_int(value) {
        Some(v) => v * m,
        None => 0,
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Fdinfo {
    pub driver: String,
    pub pdev: String,
    pub client: String,
    pub engines: Vec<(String, i64)>,
    pub capacity: Vec<(String, i64)>,
    pub mem: i64,
}

fn put_kv(v: &mut Vec<(String, i64)>, k: &str, n: i64) {
    if let Some(e) = v.iter_mut().find(|e| e.0 == k) {
        e.1 = n;
    } else {
        v.push((k.to_string(), n));
    }
}

pub fn kv_get(v: &[(String, i64)], k: &str) -> Option<i64> {
    v.iter().find(|e| e.0 == k).map(|e| e.1)
}

pub fn parse_fdinfo(text: &str) -> Fdinfo {
    let mut out = Fdinfo::default();
    let mut mems: Vec<(String, i64)> = Vec::new();
    for line in splitlines(text) {
        let (k, v) = match line.split_once(':') {
            Some(x) => x,
            None => continue,
        };
        let k = strip(k);
        let v = strip(v);
        if k == "drm-driver" {
            out.driver = v.to_string();
        } else if k == "drm-pdev" {
            out.pdev = v.to_string();
        } else if k == "drm-client-id" {
            out.client = v.to_string();
        } else if let Some(name) = k.strip_prefix("drm-engine-capacity-") {
            if let Some(n) = split(v).next().and_then(py_int) {
                put_kv(&mut out.capacity, name, n);
            }
        } else if let Some(name) = k.strip_prefix("drm-engine-") {
            if let Some(n) = split(v).next().and_then(py_int) {
                put_kv(&mut out.engines, name, n);
            }
        } else if k.starts_with("drm-memory-") || k.starts_with("drm-resident-") || k.starts_with("drm-total-") {
            let parts: Vec<&str> = split(v).collect();
            if !parts.is_empty() {
                put_kv(&mut mems, k, parse_size(parts[0], parts.get(1).copied().unwrap_or("")));
            }
        }
    }
    for key in [
        "drm-memory-vram",
        "drm-resident-vram0",
        "drm-resident-local0",
        "drm-resident-memory",
        "drm-resident-system0",
        "drm-resident-system",
        "drm-total-vram0",
        "drm-total-local0",
        "drm-total-memory",
        "drm-total-system0",
    ] {
        if let Some(v) = kv_get(&mems, key) {
            if v != 0 {
                out.mem = v;
                break;
            }
        }
    }
    if out.mem == 0 {
        if let Some(v) = kv_get(&mems, "drm-memory-gtt") {
            if v != 0 {
                out.mem = v;
            }
        }
    }
    out
}

pub fn engine_busy(prev: &[(String, i64)], cur: &[(String, i64)], elapsed_ns: i64, capacity: &[(String, i64)]) -> f64 {
    let mut best = 0.0f64;
    if elapsed_ns <= 0 {
        return 0.0;
    }
    for (name, ns) in cur {
        let p = match kv_get(prev, name) {
            Some(p) if *ns >= p => p,
            _ => continue,
        };
        let cap = kv_get(capacity, name).unwrap_or(1).max(1);
        let pct = (ns - p) as f64 * 100.0 / elapsed_ns as f64 / cap as f64;
        if pct > best {
            best = pct;
        }
    }
    clamp(best)
}

#[derive(Clone, Debug, PartialEq)]
pub struct NvLine {
    pub index: i64,
    pub name: String,
    pub busy: Option<f64>,
    pub vram_used: Option<i64>,
    pub vram_total: Option<i64>,
    pub temp: Option<f64>,
    pub power: Option<f64>,
    pub freq: Option<f64>,
    pub max_freq: Option<f64>,
    pub bus: String,
}

pub const NV_FIELDS: [&str; 10] =
    ["index", "name", "utilization.gpu", "memory.used", "memory.total", "temperature.gpu", "power.draw", "clocks.gr", "clocks.max.gr", "pci.bus_id"];

pub fn parse_nvidia_line(line: &str) -> Option<NvLine> {
    let f: Vec<&str> = line.split(',').map(strip).collect();
    if f.len() < NV_FIELDS.len() {
        return None;
    }
    let num = |s: &str, scale: f64| py_float(s).map(|v| v * scale);
    let idx = num(f[0], 1.0)?;
    if !idx.is_finite() {
        return None;
    }
    let used = num(f[3], 1048576.0);
    let total = num(f[4], 1048576.0);
    let to_i = |v: f64| if v.is_finite() { Some(v as i64) } else { None };
    Some(NvLine {
        index: idx as i64,
        name: f[1].to_string(),
        busy: num(f[2], 1.0),
        vram_used: used.and_then(to_i),
        vram_total: total.and_then(to_i),
        temp: num(f[5], 1.0),
        power: num(f[6], 1.0),
        freq: num(f[7], 1.0),
        max_freq: num(f[8], 1.0),
        bus: f[9].to_lowercase(),
    })
}

pub fn bus_match(a: &str, b: &str) -> bool {
    let a = a.to_lowercase();
    let b = b.to_lowercase();
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let tail = |s: &str| -> String {
        let c: Vec<char> = s.chars().collect();
        c[c.len().saturating_sub(7)..].iter().collect()
    };
    a.ends_with(&tail(&b)) || b.ends_with(&tail(&a))
}

fn interp_comm(c: &str) -> bool {
    let simple = ["perl", "node", "bash", "sh", "dash", "zsh", "ruby", "java", "gjs"];
    if simple.contains(&c) {
        return true;
    }
    for p in ["python", "lua"] {
        if let Some(r) = c.strip_prefix(p) {
            return r.bytes().all(|x| x.is_ascii_digit() || x == b'.');
        }
    }
    false
}

pub fn display_name(comm: &str, argv: &[String], exe: &str) -> String {
    let base = if exe.is_empty() { "" } else { basename(exe) };
    let a0 = argv.first().map(|a| basename(a)).unwrap_or("");
    if comm.chars().count() >= 15 {
        let mut cands: Vec<&str> = vec![base, a0];
        for a in argv.iter().skip(1).take(3) {
            cands.push(basename(a));
        }
        for c in cands {
            if c.starts_with(comm) {
                return c.to_string();
            }
        }
    }
    if interp_comm(comm) && argv.len() > 1 {
        let args = &argv[1..];
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            if a == "-c" || a == "-e" || a == "--eval" {
                break;
            }
            if a == "-m" && i + 1 < args.len() {
                return args[i + 1].clone();
            }
            if a.starts_with('-') {
                i += 1;
                continue;
            }
            if !a.chars().any(is_ws) {
                return basename(a).to_string();
            }
            break;
        }
    }
    let name = if !comm.is_empty() {
        comm
    } else if !base.is_empty() {
        base
    } else {
        a0
    };
    let j = join_ws(name);
    if j.is_empty() {
        name.to_string()
    } else {
        j
    }
}

pub fn strip_cpu_model(model: &str) -> String {
    let mut m = String::with_capacity(model.len());
    let mut rest = model;
    'o: while !rest.is_empty() {
        for t in ["(R)", "(TM)", "(tm)", "(r)"] {
            if rest.starts_with(t) {
                rest = &rest[t.len()..];
                continue 'o;
            }
        }
        let c = rest.chars().next().unwrap();
        m.push(c);
        rest = &rest[c.len_utf8()..];
    }
    let chars: Vec<(usize, char)> = m.char_indices().collect();
    let mut cut: Option<usize> = None;
    let mut i = 0;
    while i < chars.len() {
        if is_ws(chars[i].1) && (i == 0 || !is_ws(chars[i - 1].1)) {
            let mut j = i;
            while j < chars.len() && is_ws(chars[j].1) {
                j += 1;
            }
            let after = &m[chars.get(j).map(|c| c.0).unwrap_or(m.len())..];
            if let Some(r) = after.strip_prefix("CPU") {
                let r2 = r.trim_start_matches(is_ws);
                if r2.len() < r.len() && r2.starts_with('@') && !r2.contains('\n') {
                    cut = Some(chars[i].0);
                    break;
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    if let Some(c) = cut {
        m.truncate(c);
    }
    let t = m.trim_end_matches(is_ws);
    if let Some(head) = t.strip_suffix("-Core Processor") {
        let d = head.trim_end_matches(|c: char| c.is_ascii_digit());
        if d.len() < head.len() {
            let w = d.trim_end_matches(is_ws);
            if w.len() < d.len() {
                m.truncate(w.len());
            }
        }
    }
    m
}

pub fn friendly_gpu(vendor_name: &str, device_name: &str, vendor_id: &str, driver: &str) -> String {
    let short = vendor_short(&vendor_id.to_lowercase().replace("0x", ""));
    if !device_name.is_empty() {
        let mut model = bracket_tail(device_name).unwrap_or(device_name).to_string();
        if let Some(s) = short {
            if !model.to_lowercase().starts_with(&s.to_lowercase()) {
                model = format!("{} {}", s, model);
            }
        }
        return model;
    }
    let drv = if driver.is_empty() { String::new() } else { format!(" ({})", driver) };
    if let Some(s) = short {
        return format!("{} GPU{}", s, drv);
    }
    if !vendor_name.is_empty() {
        return vendor_name.to_string();
    }
    format!("GPU{}", drv)
}

fn bracket_tail(s: &str) -> Option<&str> {
    let t = s.trim_end_matches(is_ws);
    let close = t.len().checked_sub(1)?;
    if !t.ends_with(']') {
        return None;
    }
    let lo = t[..close].rfind(']').map(|i| i + 1).unwrap_or(0);
    let open = t[lo..close].find('[').map(|i| i + lo)?;
    if open + 1 >= close {
        return None;
    }
    Some(&t[open + 1..close])
}

pub const VENDORS: &[(&str, &str)] = &[
    ("1002", "AMD"),
    ("8086", "Intel"),
    ("10de", "NVIDIA"),
    ("1af4", "Virtio"),
    ("15ad", "VMware"),
    ("80ee", "VirtualBox"),
    ("1234", "QEMU"),
    ("1b36", "QEMU"),
    ("5143", "Qualcomm"),
    ("1414", "Microsoft"),
    ("1a03", "ASPEED"),
    ("102b", "Matrox"),
];

pub fn vendor_short(id: &str) -> Option<&'static str> {
    VENDORS.iter().find(|v| v.0 == id).map(|v| v.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{stat_line, AMD_FDINFO, I915_FDINFO, MEMINFO, NET_DEV_1, PROC_STAT_1, PROC_STAT_2};

    const DISKSTATS_1: &str = "   7       0 loop0 100 0 2000 10 0 0 0 0 0 20 30 0 0 0 0\n   8       0 sda 1000 10 20000 500 2000 20 40000 900 0 1500 1400 0 0 0 0\n";

    #[test]
    fn cpu_stat_and_split() {
        let mut a = CpuStat::default();
        let mut b = CpuStat::default();
        parse_cpu_stat(PROC_STAT_1, &mut a);
        parse_cpu_stat(PROC_STAT_2, &mut b);
        assert_eq!(&a.total.unwrap()[..4], &[1000, 0, 500, 8000]);
        assert_eq!(a.ids, vec![0, 1]);
        assert_eq!(a.ctxt, 50000);
        assert_eq!(a.running, 2);
        let u = cpu_split(a.total.as_ref(), b.total.as_ref());
        assert_eq!((u.user, u.system, u.idle, u.total), (33.3, 11.1, 55.6, 44.4));
        assert_eq!(cpu_split(Some(&a.cores[0]), Some(&b.cores[0])).total, 71.4);
        assert_eq!(cpu_split(Some(&a.cores[1]), Some(&b.cores[1])).total, 27.3);
        assert_eq!(cpu_split(None, Some(&[1, 2, 3, 4, 0, 0, 0, 0])).idle, 100.0);
        assert_eq!(cpu_split(Some(&[1; 8]), Some(&[1; 8])).total, 0.0);
    }

    #[test]
    fn loadavg() {
        assert_eq!(parse_loadavg("0.52 0.58 0.59 3/712 12345\n"), ([0.52, 0.58, 0.59], 712));
        assert_eq!(parse_loadavg(""), ([0.0, 0.0, 0.0], 0));
    }

    #[test]
    fn memory() {
        let m = parse_meminfo(MEMINFO);
        assert_eq!(m.total, Some(8000000 * 1024));
        assert_eq!(m.hugepages_total, Some(0));
        let s = memory_summary(&m, Some(Zram { devices: 1, orig: 900 << 20, compr: 300 << 20, used: 320 << 20 }), Some(Psi { some: Some(0.0), full: Some(0.0) }));
        let k = 1024;
        assert_eq!(s.total, 8000000 * k);
        assert_eq!(s.used, 5000000 * k);
        assert_eq!(s.app, (3500000 + 300000) * k);
        assert_eq!(s.wired, (150000 + 20000 + 40000 + 10000) * k);
        assert_eq!(s.cached, (2500000 + 200000 + 250000 - 300000) * k);
        assert_eq!(s.swap_used, (4000000 - 3000000 - 10000) * k);
        assert_eq!(s.compressed, 320 << 20);
        assert!(s.zram);
        assert_eq!(s.level, "normal");
        assert_eq!(s.pressure, 53.1);
        let p = |some, full| Some(Psi { some: Some(some), full: Some(full) });
        assert_eq!(memory_summary(&m, None, p(12.0, 1.0)).level, "warning");
        assert_eq!(memory_summary(&m, None, p(40.0, 15.0)).level, "critical");
        let mut low = m.clone();
        low.avail = Some(200000 * 1024);
        assert_eq!(memory_summary(&low, None, Some(Psi::default())).level, "critical");
        assert_eq!(memory_summary(&m, None, p(40.0, 15.0)).pressure, 80.0);
        assert_eq!(memory_summary(&m, None, p(10.0, 20.0)).pressure, 80.0);
        let small = parse_meminfo("MemTotal: 1000\nMemFree: 100\nCached: 200\nBuffers: 50\n");
        let s = memory_summary(&small, None, None);
        assert_eq!((s.avail, s.used, s.psi), (350, 650, None));
    }

    #[test]
    fn psi() {
        let p = parse_psi("some avg10=1.50 avg60=0.80 avg300=0.20 total=1234\nfull avg10=0.25 avg60=0.00 avg300=0.00 total=99\n");
        assert_eq!(p, Psi { some: Some(1.5), full: Some(0.25) });
        assert_eq!(parse_psi(""), Psi::default());
    }

    #[test]
    fn diskstats_mounts_net() {
        let mut d = Vec::new();
        parse_diskstats(DISKSTATS_1, &mut d);
        assert_eq!(d[1].0, "sda");
        assert_eq!((d[1].1.rsec, d[1].1.wsec, d[1].1.busy), (20000, 40000, 1500));
        assert_eq!(d[0].0, "loop0");
        let text = "/dev/sda2 / ext4 rw 0 0\nproc /proc proc rw 0 0\ntmpfs /run tmpfs rw 0 0\n/dev/sda1 /boot/efi vfat rw 0 0\n/dev/sda2 /home ext4 rw 0 0\n/dev/sdb1 /media/me/My\\040Stick exfat rw 0 0\n/dev/loop3 /snap/core/1 squashfs ro 0 0\nserver:/x /mnt/nfs nfs4 rw 0 0\n";
        let m: Vec<String> = parse_mounts(text).into_iter().map(|m| m.point).collect();
        assert_eq!(m, vec!["/", "/boot/efi", "/media/me/My Stick", "/mnt/nfs"]);
        let mut n = Vec::new();
        parse_net_dev(NET_DEV_1, &mut n);
        assert_eq!(n[1], ("eth0".to_string(), NetStat { rx: 100000, rxp: 1000, tx: 20000, txp: 200 }));
        assert_eq!(n[0].0, "lo");
    }

    #[test]
    fn pid_stat() {
        let line = stat_line(42, "Web (Content) x", 7, 30, 0, 555, 9);
        let s = parse_pid_stat(line.as_bytes()).unwrap();
        assert_eq!(&line[s.comm.0..s.comm.1], "Web (Content) x");
        assert_eq!((s.ppid, s.utime, s.threads, s.start, s.rss, s.nice), (7, 30, 9, 555, 100, 0));
        assert!(parse_pid_stat(b"garbage").is_none());
        assert!(parse_pid_stat(b"").is_none());
        assert_eq!(parse_statm(b"1000 300 100 1 0 200 0\n"), (300, 100));
        assert_eq!(parse_statm(b""), (0, 0));
        let io = parse_pid_io("rchar: 100\nwchar: 200\nsyscr: 1\nsyscw: 2\nread_bytes: 4096\nwrite_bytes: 8192\ncancelled_write_bytes: 0\n");
        assert_eq!(io, PidIo { read_bytes: Some(4096), write_bytes: Some(8192), rchar: Some(100), wchar: Some(200) });
    }

    #[test]
    fn names() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(display_name("plasma-systemmo", &v(&["/usr/bin/plasma-systemmonitor"]), "/usr/bin/plasma-systemmonitor"), "plasma-systemmonitor");
        assert_eq!(display_name("python3", &v(&["/usr/bin/python3", "-I", "/usr/bin/kwick-store", "serve"]), ""), "kwick-store");
        assert_eq!(display_name("bash", &v(&["bash"]), ""), "bash");
        assert_eq!(display_name("", &v(&[]), "/usr/bin/foo"), "foo");
        assert_eq!(display_name("python3", &v(&["python3", "-c", "import time\nwhile True: pass"]), ""), "python3");
        assert_eq!(display_name("python3", &v(&["python3", "-m", "http.server"]), ""), "http.server");
        assert_eq!(display_name("sh", &v(&["sh", "-c", "while :; do :; done"]), ""), "sh");
        assert_eq!(display_name("kwick-machine-s", &v(&["/usr/bin/python3", "-I", "/usr/bin/kwick-machine-stats", "serve"]), "/usr/bin/python3.13"), "kwick-machine-stats");
        assert_eq!(display_name("a\nb", &v(&["x y"]), ""), "a b");
        assert_eq!(display_name("python3.13", &v(&["python3", "x y"]), ""), "python3.13");
    }

    #[test]
    fn gpu_parsing() {
        let f = parse_fdinfo(AMD_FDINFO);
        assert_eq!((f.driver.as_str(), f.pdev.as_str(), f.client.as_str()), ("amdgpu", "0000:03:00.0", "17"));
        assert_eq!(kv_get(&f.engines, "gfx"), Some(5000000000));
        assert_eq!(f.mem, 123456 * 1024);
        let f = parse_fdinfo(I915_FDINFO);
        assert_eq!(f.capacity, vec![("video".to_string(), 2)]);
        assert_eq!(f.mem, 24 * 1048576);
        assert_eq!(kv_get(&f.engines, "capacity-video"), None);
        let e = |a: &[(&str, i64)]| a.iter().map(|(k, v)| (k.to_string(), *v)).collect::<Vec<_>>();
        assert_eq!(engine_busy(&e(&[("gfx", 0)]), &e(&[("gfx", 500000000)]), 1000000000, &[]), 50.0);
        assert_eq!(engine_busy(&e(&[("video", 0)]), &e(&[("video", 1000000000)]), 1000000000, &e(&[("video", 2)])), 50.0);
        assert_eq!(engine_busy(&e(&[("gfx", 10)]), &e(&[("gfx", 5)]), 1000000000, &[]), 0.0);
        assert_eq!(engine_busy(&[], &e(&[("gfx", 5)]), 0, &[]), 0.0);
        assert_eq!(engine_busy(&e(&[("gfx", 0)]), &e(&[("gfx", 5000000000)]), 1000000000, &[]), 100.0);
        assert_eq!(friendly_gpu("", "Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]", "1002", "amdgpu"), "AMD Radeon RX 6800/6800 XT / 6900 XT");
        assert_eq!(friendly_gpu("", "Alder Lake-P GT2 [Iris Xe Graphics]", "8086", "i915"), "Intel Iris Xe Graphics");
        assert_eq!(friendly_gpu("NVIDIA Corporation", "", "10de", "nvidia"), "NVIDIA GPU (nvidia)");
        assert_eq!(friendly_gpu("", "", "", "virtio_gpu"), "GPU (virtio_gpu)");
        assert_eq!(friendly_gpu("", "a [b [c]  ", "", ""), "b [c");
        assert_eq!(friendly_gpu("", "a [] [x]", "", ""), "x");
        let v = parse_nvidia_line("0, NVIDIA GeForce RTX 4070, 23, 1536, 12282, 48, 31.50, 2475, 3105, 00000000:01:00.0").unwrap();
        assert_eq!(v.name, "NVIDIA GeForce RTX 4070");
        assert_eq!(v.busy, Some(23.0));
        assert_eq!(v.vram_used, Some(1536 * 1048576));
        assert_eq!(v.vram_total, Some(12282 * 1048576));
        assert_eq!(v.power, Some(31.5));
        assert_eq!(v.bus, "00000000:01:00.0");
        let n = parse_nvidia_line("0, Tesla, [N/A], 10, 100, 40, [N/A], 100, 200, 00000000:02:00.0").unwrap();
        assert_eq!((n.busy, n.power), (None, None));
        assert!(parse_nvidia_line("garbage").is_none());
        assert!(bus_match("00000000:01:00.0", "0000:01:00.0"));
        assert!(!bus_match("00000000:01:00.0", "0000:02:00.0"));
    }

    #[test]
    fn cpu_model_strings() {
        assert_eq!(join_ws(&strip_cpu_model("Intel(R) Core(TM) i7-1165G7 CPU @ 2.80GHz")), "Intel Core i7-1165G7");
        assert_eq!(join_ws(&strip_cpu_model("AMD Ryzen 7 5800X 8-Core Processor")), "AMD Ryzen 7 5800X");
        assert_eq!(join_ws(&strip_cpu_model("AMD Ryzen 9 7950X 16-Core Processor   ")), "AMD Ryzen 9 7950X");
        assert_eq!(strip_cpu_model("ARMv8 Processor rev 1 (v8l)"), "ARMv8 Processor rev 1 (v8l)");
        assert_eq!(strip_cpu_model("X CPU@ 1"), "X CPU@ 1");
        assert_eq!(unescape("a\\040b\\134"), "a b\\");
    }
}
