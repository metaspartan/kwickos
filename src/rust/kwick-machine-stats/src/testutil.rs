use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

pub struct Tmp {
    pub dir: String,
}

impl Tmp {
    pub fn new() -> Tmp {
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = format!("{}/kwick-machine-test-{}-{}", std::env::temp_dir().display(), std::process::id(), n);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Tmp { dir }
    }

    pub fn p(&self, rel: &str) -> String {
        format!("{}/{}", self.dir, rel)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn w(path: &str, text: &str) {
    if let Some(p) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

pub fn stat_line(pid: i64, comm: &str, ppid: i64, utime: i64, flags: i64, start: i64, threads: i64) -> String {
    let mut f: Vec<String> = vec!["S".into(), ppid.to_string(), "0".into(), "0".into(), "0".into(), "0".into(), flags.to_string()];
    f.extend(["0", "0", "0", "0"].iter().map(|s| s.to_string()));
    f.push(utime.to_string());
    f.push("0".into());
    f.push("0".into());
    f.push("0".into());
    f.push("20".into());
    f.push("0".into());
    f.push(threads.to_string());
    f.push("0".into());
    f.push(start.to_string());
    f.push("1000000".into());
    f.push("100".into());
    for _ in 0..30 {
        f.push("0".into());
    }
    format!("{} ({}) {}\n", pid, comm, f.join(" "))
}

pub const AMD_FDINFO: &str = "pos:\t0\nflags:\t02100002\nmnt_id:\t26\nino:\t1067\ndrm-driver:\tamdgpu\ndrm-client-id:\t17\ndrm-pdev:\t0000:03:00.0\npasid:\t32790\ndrm-memory-vram:\t123456 KiB\ndrm-memory-gtt: \t2048 KiB\ndrm-memory-cpu: \t0 KiB\namd-memory-visible-vram:\t100 KiB\ndrm-engine-gfx:\t5000000000 ns\ndrm-engine-compute:\t0 ns\ndrm-engine-dec:\t0 ns\n";

pub const I915_FDINFO: &str = "pos:\t0\nflags:\t02100002\ndrm-driver:\ti915\ndrm-client-id:\t4\ndrm-pdev:\t0000:00:02.0\ndrm-total-system0:\t32 MiB\ndrm-resident-system0:\t24 MiB\ndrm-engine-render:\t2000000000 ns\ndrm-engine-copy:\t0 ns\ndrm-engine-video:\t800000000 ns\ndrm-engine-capacity-video:\t2\n";

pub const PROC_STAT_1: &str = "cpu  1000 0 500 8000 100 0 0 0 0 0\ncpu0 500 0 250 4000 50 0 0 0 0 0\ncpu1 500 0 250 4000 50 0 0 0 0 0\nintr 12345 0 0\nctxt 50000\nbtime 1700000000\nprocesses 900\nprocs_running 2\nprocs_blocked 0\n";

pub const PROC_STAT_2: &str = "cpu  1300 0 600 8500 100 0 0 0 0 0\ncpu0 700 0 300 4100 50 0 0 0 0 0\ncpu1 600 0 300 4400 50 0 0 0 0 0\nintr 12400 0 0\nctxt 51000\nprocs_running 1\nprocs_blocked 0\n";

pub const MEMINFO: &str = "MemTotal:        8000000 kB\nMemFree:         1000000 kB\nMemAvailable:    3000000 kB\nBuffers:          200000 kB\nCached:          2500000 kB\nSwapCached:        10000 kB\nActive:          3000000 kB\nAnonPages:       3500000 kB\nMlocked:           10000 kB\nSwapTotal:       4000000 kB\nSwapFree:        3000000 kB\nDirty:              1000 kB\nShmem:            300000 kB\nSlab:             400000 kB\nSReclaimable:     250000 kB\nSUnreclaim:       150000 kB\nKernelStack:       20000 kB\nPageTables:        40000 kB\nCommitted_AS:   10000000 kB\nCommitLimit:     8000000 kB\nHugePages_Total:       0\n";

pub const NET_DEV_1: &str = "Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n    lo:  5000      50    0    0    0     0          0         0     5000      50    0    0    0     0       0          0\n  eth0: 100000    1000    0    0    0     0          0         0    20000     200    0    0    0     0       0          0\n wlan0:      0       0    0    0    0     0          0         0        0       0    0    0    0     0       0          0\n";

pub const NET_DEV_2: &str = "Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo:  9000      90    0    0    0     0          0         0     9000      90    0    0    0     0       0          0
  eth0: 300000    1200    0    0    0     0          0         0    30000     250    0    0    0     0       0          0
 wlan0:   1000       4    0    0    0     0          0         0     2000       8    0    0    0     0       0          0
";
