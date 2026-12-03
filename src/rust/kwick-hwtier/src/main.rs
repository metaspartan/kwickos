use std::env;
use std::fs;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod gpu;
mod scale;

use gpu::{classify_renderer, intel_class, IntelClass, Render};

#[derive(Debug, Default, Clone)]
pub struct Cpu {
    pub model: String,
    pub threads: usize,
    pub max_mhz: u32,
}

#[derive(Debug, Default, Clone)]
pub struct Gpu {
    pub driver: String,
    pub vendor: u32,
    pub device: u32,
    pub render: Render,
}

#[derive(Debug, Default, Clone)]
pub struct Probe {
    pub cpu: Cpu,
    pub ram_mb: u64,
    pub gpu: Option<Gpu>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub efficient: bool,
    pub reasons: Vec<&'static str>,
}

fn sys_root() -> PathBuf {
    PathBuf::from(env::var("KWICK_HWTIER_ROOT").unwrap_or_else(|_| "/".into()))
}

fn read(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel.trim_start_matches('/'))).unwrap_or_default()
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).unwrap_or(0)
}

pub fn parse_cpuinfo(text: &str) -> (String, usize) {
    let mut model = String::new();
    let mut threads = 0;
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let k = k.trim();
        let v = v.trim();
        if k == "processor" {
            threads += 1;
        }
        if model.is_empty() && (k == "model name" || k == "Model" || k == "uarch" || k == "cpu model") {
            model = v.to_string();
        }
    }
    (model, threads.max(1))
}

pub fn parse_meminfo(text: &str) -> u64 {
    text.lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
        .map(|kb| kb / 1024)
        .unwrap_or(0)
}

fn probe_cpu(root: &Path) -> Cpu {
    let (model, threads) = parse_cpuinfo(&read(root, "proc/cpuinfo"));
    let mut max_khz = 0u32;
    if let Ok(dir) = fs::read_dir(root.join("sys/devices/system/cpu")) {
        for e in dir.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.starts_with("cpu") || !name[3..].chars().all(|c| c.is_ascii_digit()) || name.len() == 3 {
                continue;
            }
            let v = fs::read_to_string(e.path().join("cpufreq/cpuinfo_max_freq")).unwrap_or_default();
            max_khz = max_khz.max(v.trim().parse().unwrap_or(0));
        }
    }
    Cpu { model, threads, max_mhz: max_khz / 1000 }
}

extern "C" {
    fn ioctl(fd: std::os::raw::c_int, request: std::os::raw::c_ulong, ...) -> std::os::raw::c_int;
}

#[repr(C)]
struct VirtgpuGetparam {
    param: u64,
    value: u64,
}

fn virtio_has_3d(node: &Path) -> Option<bool> {
    let f = fs::OpenOptions::new().read(true).write(true).open(node).ok()?;
    let mut out: i32 = 0;
    let mut req = VirtgpuGetparam { param: 1, value: &mut out as *mut i32 as u64 };
    let r = unsafe { ioctl(f.as_raw_fd(), 0xC010_6443, &mut req as *mut VirtgpuGetparam) };
    if r != 0 {
        return None;
    }
    Some(out != 0)
}

fn probe_gpu(root: &Path) -> Option<Gpu> {
    if let Ok(forced) = env::var("KWICK_HWTIER_RENDER") {
        let render = match forced.as_str() {
            "software" => Render::Software,
            "hardware" => Render::Hardware,
            _ => Render::Unknown,
        };
        return Some(Gpu { driver: "forced".into(), vendor: 0, device: 0, render });
    }
    let dir = fs::read_dir(root.join("sys/class/drm")).ok()?;
    let mut cards: Vec<(bool, String, Gpu)> = Vec::new();
    for e in dir.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = e.path().join("device");
        let mut driver = fs::read_link(dev.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
            .unwrap_or_default();
        if driver == "virtio-pci" {
            driver = "virtio_gpu".into();
        }
        let vendor = hex(&fs::read_to_string(dev.join("vendor")).unwrap_or_default());
        let device = hex(&fs::read_to_string(dev.join("device")).unwrap_or_default());
        let boot = fs::read_to_string(dev.join("boot_vga")).map(|s| s.trim() == "1").unwrap_or(false);
        let mut render = gpu::driver_render(&driver);
        if driver == "virtio_gpu" || driver == "virtio-gpu" {
            let node = root.join("dev/dri").join(&name);
            render = match virtio_has_3d(&node) {
                Some(true) => Render::Hardware,
                Some(false) => Render::Software,
                None => Render::Unknown,
            };
        }
        cards.push((boot, name, Gpu { driver, vendor, device, render }));
    }
    cards.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let hw = cards.iter().find(|c| c.2.render == Render::Hardware && c.0).or_else(|| cards.iter().find(|c| c.2.render == Render::Hardware));
    hw.or_else(|| cards.first()).map(|c| c.2.clone())
}

pub fn probe(root: &Path) -> Probe {
    Probe { cpu: probe_cpu(root), ram_mb: parse_meminfo(&read(root, "proc/meminfo")), gpu: probe_gpu(root) }
}

pub fn cpu_low(cpu: &Cpu) -> bool {
    let m = cpu.model.to_ascii_lowercase();
    const LOW: [&str; 16] = [
        "atom", "celeron", "pentium(r) silver", "pentium silver", "pentium(r) cpu n", "pentium(r) cpu j", "pentium n", "pentium j",
        "amd e-", "amd e1-", "amd e2-", "amd a4-", "amd a6-", "amd gx-", "athlon silver", "cortex-a53",
    ];
    if LOW.iter().any(|p| m.contains(p)) {
        return true;
    }
    if cpu.threads <= 2 {
        return true;
    }
    cpu.max_mhz > 0 && cpu.max_mhz < 1900
}

pub fn gpu_low(g: &Gpu) -> bool {
    if g.vendor == 0x8086 {
        return matches!(intel_class(g.device), IntelClass::Old | IntelClass::Gen8 | IntelClass::Gen9Lp);
    }
    matches!(g.driver.as_str(), "radeon" | "lima" | "etnaviv" | "vc4" | "v3d" | "gma500" | "i810" | "mgag200" | "ast")
}

pub fn verdict(p: &Probe) -> Verdict {
    let mut reasons = Vec::new();
    match &p.gpu {
        None => reasons.push("software"),
        Some(g) => {
            if g.render == Render::Software {
                reasons.push("software");
            } else if gpu_low(g) {
                reasons.push("gpu");
            }
        }
    }
    if cpu_low(&p.cpu) {
        reasons.push("cpu");
    }
    if p.ram_mb > 0 && p.ram_mb < 3000 {
        reasons.push("ram");
    }
    Verdict { efficient: !reasons.is_empty(), reasons }
}

fn forced_tier(root: &Path) -> Option<String> {
    if let Ok(v) = env::var("KWICK_TIER") {
        if v == "efficient" || v == "standard" {
            return Some(v);
        }
    }
    let v = read(root, "etc/kwick/tier").trim().to_string();
    (v == "efficient" || v == "standard").then_some(v)
}

fn gpu_label(g: &Option<Gpu>) -> String {
    match g {
        None => "none".into(),
        Some(g) => {
            let gen = if g.vendor == 0x8086 { format!(" {}", intel_class(g.device).label()) } else { String::new() };
            format!("{} {:04x}:{:04x}{}", if g.driver.is_empty() { "unknown" } else { &g.driver }, g.vendor, g.device, gen)
        }
    }
}

fn info(root: &Path) -> String {
    let p = probe(root);
    let v = verdict(&p);
    let tier = forced_tier(root).unwrap_or_else(|| if v.efficient { "efficient".into() } else { "standard".into() });
    let render = p.gpu.as_ref().map(|g| g.render.label()).unwrap_or("software");
    format!(
        "tier={}\nreasons={}\ncpu={}\nthreads={}\ncpu_mhz={}\nram_mb={}\ngpu={}\nrender={}\n",
        tier,
        v.reasons.join(","),
        p.cpu.model.replace('\n', " "),
        p.cpu.threads,
        p.cpu.max_mhz,
        p.ram_mb,
        gpu_label(&p.gpu),
        render
    )
}

fn usage() -> &'static str {
    "usage: hwtier [info|tier|ini|renderer STRING|scale]\n  info      hardware summary and the effects tier (efficient or standard)\n  tier      just the tier\n  ini       the tier as an INI file for ~/.config/kwick/performance\n  renderer  classify an OpenGL renderer string: software, low or ok\n  scale     recommended display scale per connected output\n"
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = sys_root();
    match args.first().map(String::as_str).unwrap_or("info") {
        "info" => print!("{}", info(&root)),
        "tier" => {
            let text = info(&root);
            println!("{}", text.lines().next().unwrap_or("tier=standard").trim_start_matches("tier="));
        }
        "ini" => {
            let text = info(&root);
            print!("[General]\n{}", text);
        }
        "renderer" => {
            let s = args[1..].join(" ");
            println!("{}", classify_renderer(&s));
        }
        "scale" => {
            for o in scale::outputs(&root) {
                println!(
                    "{} {} {}x{} {}x{}mm {} {}",
                    o.name,
                    scale::fmt(o.scale),
                    o.px.0,
                    o.px.1,
                    o.mm.0,
                    o.mm.1,
                    o.dpi.round() as i64,
                    if o.internal { "internal" } else { "external" }
                );
            }
        }
        "-h" | "--help" | "help" => print!("{}", usage()),
        _ => {
            eprint!("{}", usage());
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests;
