use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CpuId {
    pub vendor: String,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub revision: Option<u32>,
    pub hypervisor: bool,
}

pub fn parse_cpuinfo(text: &str) -> Option<CpuId> {
    let mut c = CpuId::default();
    let mut seen = false;
    for line in text.lines() {
        if line.trim().is_empty() && seen {
            break;
        }
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "vendor_id" => {
                c.vendor = v.to_string();
                seen = true;
            }
            "cpu family" => c.family = v.parse().unwrap_or(0),
            "model" => c.model = v.parse().unwrap_or(0),
            "stepping" => c.stepping = v.parse().unwrap_or(0),
            "microcode" => c.revision = u32::from_str_radix(v.trim_start_matches("0x"), 16).ok(),
            "flags" => c.hypervisor = v.split_whitespace().any(|f| f == "hypervisor"),
            _ => {}
        }
    }
    (seen && !c.vendor.is_empty()).then_some(c)
}

pub fn signature(c: &CpuId) -> u32 {
    let (fam, ext_fam) = if c.family >= 0xf { (0xf, c.family - 0xf) } else { (c.family, 0) };
    (ext_fam << 20) | ((c.model >> 4) << 16) | (fam << 8) | ((c.model & 0xf) << 4) | (c.stepping & 0xf)
}

pub fn intel_file(c: &CpuId) -> String {
    format!("{:02x}-{:02x}-{:02x}", c.family, c.model, c.stepping)
}

fn le32(b: &[u8], o: usize) -> u32 {
    if o + 4 > b.len() {
        return 0;
    }
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn le16(b: &[u8], o: usize) -> u32 {
    if o + 2 > b.len() {
        return 0;
    }
    u16::from_le_bytes([b[o], b[o + 1]]) as u32
}

pub fn intel_revisions(data: &[u8], sig: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut o = 0usize;
    while o + 48 <= data.len() {
        let hdr_ver = le32(data, o);
        if hdr_ver != 1 {
            break;
        }
        let rev = le32(data, o + 4);
        let s = le32(data, o + 12);
        let data_size = le32(data, o + 28);
        let total = le32(data, o + 32);
        let total = if data_size == 0 { 2048 } else { total as usize };
        if total < 48 {
            break;
        }
        if s == sig {
            out.push(rev);
        }
        let ext_off = o + 48 + if data_size == 0 { 2000 } else { data_size as usize };
        if total > 48 + data_size as usize && ext_off + 20 <= data.len() {
            let count = le32(data, ext_off) as usize;
            for k in 0..count.min(64) {
                let e = ext_off + 20 + k * 12;
                if le32(data, e) == sig && !out.contains(&rev) {
                    out.push(rev);
                }
            }
        }
        o += total;
    }
    out
}

pub fn amd_revisions(data: &[u8], sig: u32) -> Vec<u32> {
    let mut out = Vec::new();
    if data.len() < 12 || le32(data, 0) != 0x0041_4d44 {
        return out;
    }
    if le32(data, 4) != 0 {
        return out;
    }
    let eq_len = le32(data, 8) as usize;
    let eq_start = 12;
    let mut equiv = None;
    let mut e = eq_start;
    while e + 16 <= eq_start + eq_len && e + 16 <= data.len() {
        let cpu = le32(data, e);
        if cpu == 0 {
            break;
        }
        if cpu == sig {
            equiv = Some(le16(data, e + 12));
        }
        e += 16;
    }
    let Some(equiv) = equiv else { return out };
    let mut o = eq_start + eq_len;
    while o + 8 <= data.len() {
        let ty = le32(data, o);
        let len = le32(data, o + 4) as usize;
        if ty != 1 || len < 28 {
            break;
        }
        let p = o + 8;
        let rev = le32(data, p + 4);
        let proc_rev = le16(data, p + 24);
        if proc_rev == equiv {
            out.push(rev);
        }
        o = p + len;
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Microcode {
    pub applicable: bool,
    pub vendor: String,
    pub virtual_machine: bool,
    pub signature: u32,
    pub running: Option<u32>,
    pub available: Option<u32>,
    pub package: &'static str,
    pub package_files: bool,
    pub early: bool,
    pub status: &'static str,
}

fn firmware_dirs(root: &Path) -> Vec<std::path::PathBuf> {
    ["usr/lib/firmware/updates", "usr/lib/firmware", "lib/firmware"].iter().map(|d| root.join(d)).collect()
}

pub fn check(root: &Path, cpuinfo: &str, early: bool, log_revision: Option<u32>) -> Microcode {
    let mut m = Microcode { status: "not-applicable", ..Default::default() };
    let Some(c) = parse_cpuinfo(cpuinfo) else { return m };
    let intel = c.vendor == "GenuineIntel";
    let amd = c.vendor == "AuthenticAMD" || c.vendor == "HygonGenuine";
    if !intel && !amd {
        return m;
    }
    m.applicable = true;
    m.vendor = if intel { "Intel".into() } else { "AMD".into() };
    m.package = if intel { "intel-microcode" } else { "amd64-microcode" };
    m.virtual_machine = c.hypervisor;
    m.signature = signature(&c);
    m.early = early;
    let sysfs = fs::read_to_string(root.join("sys/devices/system/cpu/cpu0/microcode/version")).ok();
    m.running = sysfs
        .and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
        .or(c.revision)
        .or(log_revision);
    if m.virtual_machine {
        m.status = "virtual-machine";
        return m;
    }
    let mut revs = Vec::new();
    for d in firmware_dirs(root) {
        if intel {
            let dir = d.join("intel-ucode");
            if dir.is_dir() {
                m.package_files = true;
            }
            for name in [intel_file(&c), format!("{}.initramfs", intel_file(&c))] {
                if let Ok(b) = fs::read(dir.join(&name)) {
                    revs.extend(intel_revisions(&b, m.signature));
                }
            }
        } else {
            let dir = d.join("amd-ucode");
            let Ok(rd) = fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if !n.starts_with("microcode_amd") || !n.ends_with(".bin") {
                    continue;
                }
                m.package_files = true;
                if let Ok(b) = fs::read(e.path()) {
                    revs.extend(amd_revisions(&b, m.signature));
                }
            }
        }
    }
    m.available = revs.iter().copied().max();
    m.status = match (m.package_files, m.available, m.running) {
        (false, _, _) => "missing-package",
        (true, Some(a), Some(r)) if a > r => "not-loaded",
        (true, Some(_), Some(_)) => "current",
        (true, None, _) => "no-update",
        (true, Some(_), None) => "unknown",
    };
    m
}
