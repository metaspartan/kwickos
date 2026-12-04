use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::devices::{self, Aliases, Device};
use crate::fwmap;
use crate::gpu::{self, Gpu};
use crate::json::{arr, str_arr, Obj};
use crate::kmsg::{self, FwFailure};
use crate::secureboot::{self, SecureBoot};
use crate::ucode::{self, Microcode};

pub const SAVED_LOG: &str = "run/kwick/hwcheck-kmsg";

pub struct Env {
    pub root: PathBuf,
    pub live: bool,
    pub krel: String,
    pub log_file: Option<PathBuf>,
    pub renderer: Option<String>,
    pub modinfo_dir: Option<PathBuf>,
    pub nm_dir: Option<PathBuf>,
    pub iw_dir: Option<PathBuf>,
}

impl Env {
    pub fn from_env() -> Env {
        let root = std::env::var("KWICK_HWCHECK_ROOT").ok().filter(|s| !s.is_empty());
        let live = root.is_none();
        let root = PathBuf::from(root.unwrap_or_else(|| "/".into()));
        let krel = std::env::var("KWICK_HWCHECK_KREL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| devices::read_trim(&root.join("proc/sys/kernel/osrelease")));
        Env {
            root,
            live,
            krel,
            log_file: std::env::var("KWICK_HWCHECK_DMESG").ok().filter(|s| !s.is_empty()).map(PathBuf::from),
            renderer: std::env::var("KWICK_HWCHECK_RENDERER").ok(),
            modinfo_dir: std::env::var("KWICK_HWCHECK_MODINFO").ok().filter(|s| !s.is_empty()).map(PathBuf::from),
            nm_dir: std::env::var("KWICK_HWCHECK_NM").ok().filter(|s| !s.is_empty()).map(PathBuf::from),
            iw_dir: std::env::var("KWICK_HWCHECK_IW").ok().filter(|s| !s.is_empty()).map(PathBuf::from),
        }
    }

    pub fn modules_dir(&self) -> PathBuf {
        for base in ["usr/lib/modules", "lib/modules"] {
            let p = self.root.join(base).join(&self.krel);
            if p.join("modules.alias").is_file() || p.join("modules.builtin.modinfo").is_file() {
                return p;
            }
        }
        self.root.join("usr/lib/modules").join(&self.krel)
    }

    pub fn kernel_log(&self) -> (String, &'static str) {
        if let Some(f) = &self.log_file {
            return (fs::read_to_string(f).unwrap_or_default(), "file");
        }
        if self.live {
            if let Ok(o) = Command::new("dmesg").env("LC_ALL", "C").output() {
                if o.status.success() && !o.stdout.is_empty() {
                    return (String::from_utf8_lossy(&o.stdout).into_owned(), "dmesg");
                }
            }
        }
        match fs::read_to_string(self.root.join(SAVED_LOG)) {
            Ok(s) => (s, "saved"),
            Err(_) => (String::new(), "unreadable"),
        }
    }

    pub fn module_firmware(&self, module: &str) -> Vec<String> {
        if module.is_empty() || !module.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return Vec::new();
        }
        let text = if let Some(d) = &self.modinfo_dir {
            fs::read_to_string(d.join(module)).unwrap_or_default()
        } else if self.live {
            ["/usr/sbin/modinfo", "/sbin/modinfo", "/usr/bin/modinfo", "modinfo"]
                .iter()
                .filter(|p| !p.starts_with('/') || Path::new(p).exists())
                .find_map(|p| Command::new(p).args(["-F", "firmware", module]).output().ok())
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
    }

    pub fn renderer(&self) -> String {
        if let Some(r) = &self.renderer {
            return r.clone();
        }
        if !self.live {
            return String::new();
        }
        if let Ok(home) = std::env::var("HOME") {
            let cfg = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{}/.config", home));
            let text = fs::read_to_string(Path::new(&cfg).join("kwick/hwtier")).unwrap_or_default();
            if let Some(r) = text.lines().find_map(|l| l.strip_prefix("renderer=")) {
                if !r.trim().is_empty() {
                    return r.trim().to_string();
                }
            }
        }
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
            for q in ["qdbus6", "qdbus"] {
                if let Ok(o) = Command::new(q).args(["org.kde.KWin", "/KWin", "org.kde.KWin.supportInformation"]).output() {
                    if o.status.success() {
                        let t = String::from_utf8_lossy(&o.stdout);
                        if let Some(l) = t.lines().find(|l| l.to_ascii_lowercase().contains("opengl renderer string")) {
                            return l.split_once(':').map(|x| x.1.trim().to_string()).unwrap_or_default();
                        }
                    }
                }
            }
        }
        String::new()
    }
}

pub fn firmware_exists(root: &Path, file: &str) -> bool {
    let f = file.trim_start_matches('/');
    for d in ["usr/lib/firmware/updates", "usr/lib/firmware", "lib/firmware/updates", "lib/firmware"] {
        let base = root.join(d).join(f);
        for ext in ["", ".zst", ".xz"] {
            let mut p = base.clone().into_os_string();
            p.push(ext);
            if Path::new(&p).exists() {
                return true;
            }
        }
    }
    false
}

pub fn sibling_exists(root: &Path, stem: &str) -> bool {
    let (dir, prefix) = match stem.rfind('/') {
        Some(i) => (&stem[..i], &stem[i + 1..]),
        None => ("", stem),
    };
    for d in ["usr/lib/firmware/updates", "usr/lib/firmware", "lib/firmware"] {
        let Ok(rd) = fs::read_dir(root.join(d).join(dir)) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if let Some(rest) = n.strip_prefix(prefix) {
                if rest.starts_with(|c: char| c.is_ascii_digit()) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn installed_packages(root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let text = fs::read_to_string(root.join("var/lib/dpkg/status")).unwrap_or_default();
    for block in text.split("\n\n") {
        let mut name = None;
        let mut ok = false;
        for l in block.lines() {
            if let Some(n) = l.strip_prefix("Package: ") {
                name = Some(n.trim().to_string());
            } else if let Some(s) = l.strip_prefix("Status: ") {
                ok = s.trim().ends_with(" installed") && s.starts_with("install");
            }
        }
        if let (Some(n), true) = (name, ok) {
            out.insert(n);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Missing {
    pub file: String,
    pub driver: String,
    pub device: String,
    pub error: i32,
    pub source: &'static str,
    pub package: Option<&'static str>,
    pub package_installed: bool,
    pub present: bool,
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub id: String,
    pub severity: &'static str,
    pub text: String,
    pub fix: String,
    pub command: String,
}

pub struct Report {
    pub kernel: String,
    pub arch: String,
    pub log_source: &'static str,
    pub missing: Vec<Missing>,
    pub unbound: Vec<Device>,
    pub nvidia: Vec<Device>,
    pub gpu: Gpu,
    pub microcode: Microcode,
    pub secure_boot: SecureBoot,
    pub packages: Vec<String>,
    pub issues: Vec<Issue>,
    pub headless: bool,
}

pub const DRIVERS_EDITION: &str = "the headless drivers edition (kwickos-<arch>-headless-drivers.iso)";

pub fn wireless(package: &str, file: &str) -> bool {
    match package {
        "firmware-realtek" => !file.starts_with("rtl_nic/"),
        "firmware-iwlwifi" | "firmware-atheros" | "firmware-ath9k-htc" | "firmware-carl9170" | "firmware-zd1211" | "firmware-brcm80211" | "firmware-mediatek" | "firmware-libertas" | "firmware-ti-connectivity" | "bluez-firmware" | "wireless-regdb" => true,
        _ => false,
    }
}

pub fn wireless_packages(r: &Report) -> Vec<String> {
    let mut set: BTreeSet<String> = BTreeSet::new();
    for m in &r.missing {
        if m.optional || m.present || m.package_installed {
            continue;
        }
        if let Some(p) = m.package {
            if wireless(p, &m.file) {
                set.insert(p.to_string());
            }
        }
    }
    set.into_iter().collect()
}

pub fn hint(r: &Report) -> String {
    let w = wireless_packages(r);
    if w.is_empty() {
        return String::new();
    }
    format!(
        "Wi-Fi or Bluetooth hardware here needs firmware that is not installed ({}).\nConnect Ethernet and run: sudo kwick-hwcheck install\nWithout a network: copy those .deb files to a USB stick and run sudo kwick-hwcheck install --from <folder>, or use {}.\n",
        w.join(", "),
        DRIVERS_EDITION
    )
}

fn classify_missing(root: &Path, f: &FwFailure, source: &'static str, installed: &BTreeSet<String>) -> Option<Missing> {
    if let Some(stem) = fwmap::version_stem(&f.file) {
        if sibling_exists(root, &stem) {
            return None;
        }
    }
    let package = fwmap::package_for(&f.file);
    Some(Missing {
        file: f.file.clone(),
        driver: f.driver.clone(),
        device: f.device.clone(),
        error: f.error,
        source,
        package,
        package_installed: package.map(|p| installed.contains(p)).unwrap_or(false),
        present: firmware_exists(root, &f.file),
        optional: fwmap::optional(&f.file),
    })
}

fn arch_of(root: &Path) -> String {
    let os = std::env::consts::ARCH.to_string();
    let cpu = fs::read_to_string(root.join("proc/cpuinfo")).unwrap_or_default();
    if cpu.contains("vendor_id") {
        return "x86_64".into();
    }
    if cpu.contains("CPU implementer") {
        return "aarch64".into();
    }
    if cpu.contains("isa") && cpu.contains("rv64") {
        return "riscv64".into();
    }
    os
}

pub fn build(env: &Env) -> Report {
    let root = env.root.as_path();
    let installed = installed_packages(root);
    let (log, log_source) = env.kernel_log();
    let mut missing: Vec<Missing> = Vec::new();
    for f in kmsg::parse(&log) {
        if let Some(m) = classify_missing(root, &f, "kernel-log", &installed) {
            missing.push(m);
        }
    }
    let aliases = Aliases::load(&env.modules_dir());
    let mut pci = devices::pci(root, &aliases);
    let mut usb = devices::usb(root, &aliases);
    let mut checked: BTreeSet<String> = BTreeSet::new();
    let mut modules: Vec<(String, String)> = Vec::new();
    for d in pci.iter() {
        if !d.module.is_empty() {
            modules.push((d.module.clone(), d.slot.clone()));
        }
        for c in &d.candidates {
            modules.push((c.clone(), d.slot.clone()));
        }
    }
    for d in usb.iter() {
        for c in &d.candidates {
            modules.push((c.clone(), d.slot.clone()));
        }
    }
    for (m, slot) in modules {
        if !checked.insert(m.clone()) {
            continue;
        }
        let declared = env.module_firmware(&m);
        if declared.is_empty() || declared.iter().any(|f| firmware_exists(root, f)) {
            continue;
        }
        if missing.iter().any(|x| declared.contains(&x.file)) {
            continue;
        }
        let f = FwFailure { file: declared[0].clone(), driver: m.clone(), device: slot, error: 0 };
        if let Some(mut x) = classify_missing(root, &f, "module-info", &installed) {
            x.optional = x.optional || m == "r8169" || m == "tg3";
            missing.push(x);
        }
    }
    let mut wanted_pci: Vec<(u32, u32)> = Vec::new();
    let mut wanted_usb: Vec<(u32, u32)> = Vec::new();
    let unbound_pci: Vec<usize> = pci.iter().enumerate().filter(|(_, d)| d.driver.is_empty() && !d.ignorable()).map(|(i, _)| i).collect();
    let unbound_usb: Vec<usize> = usb.iter().enumerate().filter(|(_, d)| d.driver.is_empty() && !d.ignorable()).map(|(i, _)| i).collect();
    for &i in &unbound_pci {
        wanted_pci.push((pci[i].vendor, pci[i].device));
    }
    for d in pci.iter() {
        if d.vendor == 0x10de && d.class >> 16 == 0x03 {
            wanted_pci.push((d.vendor, d.device));
        }
    }
    for &i in &unbound_usb {
        if usb[i].name.is_empty() {
            wanted_usb.push((usb[i].vendor, usb[i].device));
        }
    }
    let pci_names = ids_lookup(root, &["usr/share/misc/pci.ids", "usr/share/hwdata/pci.ids"], &wanted_pci);
    let usb_names = ids_lookup(root, &["var/lib/usbutils/usb.ids", "usr/share/misc/usb.ids", "usr/share/hwdata/usb.ids"], &wanted_usb);
    for d in pci.iter_mut() {
        if let Some(n) = pci_names.get(&(d.vendor, d.device)) {
            d.name = n.clone();
        }
    }
    for d in usb.iter_mut() {
        if d.name.is_empty() {
            if let Some(n) = usb_names.get(&(d.vendor, d.device)) {
                d.name = n.clone();
            }
        }
    }
    let nvidia: Vec<Device> = pci.iter().filter(|d| d.vendor == 0x10de && d.class >> 16 == 0x03).cloned().collect();
    let mut unbound: Vec<Device> = unbound_pci.iter().map(|&i| pci[i].clone()).collect();
    unbound.extend(unbound_usb.iter().map(|&i| usb[i].clone()));
    let gpu = gpu::check(root, &env.renderer());
    let early = kmsg::microcode(&log);
    let microcode = ucode::check(root, &fs::read_to_string(root.join("proc/cpuinfo")).unwrap_or_default(), early.early, early.revision);
    let secure_boot = secureboot::check(root);
    let mut r = Report {
        kernel: env.krel.clone(),
        arch: arch_of(root),
        log_source,
        missing,
        unbound,
        nvidia,
        gpu,
        microcode,
        secure_boot,
        packages: Vec::new(),
        issues: Vec::new(),
        headless: !fs::read_to_string(root.join("etc/kwick-edition")).unwrap_or_default().to_ascii_lowercase().contains("desktop"),
    };
    r.packages = packages(&r);
    r.issues = issues(&r);
    r
}

fn ids_lookup(root: &Path, files: &[&str], wanted: &[(u32, u32)]) -> BTreeMap<(u32, u32), String> {
    if wanted.is_empty() {
        return BTreeMap::new();
    }
    for f in files {
        let p = root.join(f);
        if p.is_file() {
            return devices::ids_names(&p, wanted);
        }
    }
    BTreeMap::new()
}

pub fn packages(r: &Report) -> Vec<String> {
    let mut set: BTreeSet<String> = BTreeSet::new();
    for m in &r.missing {
        if m.optional || m.present || m.package_installed {
            continue;
        }
        if let Some(p) = m.package {
            set.insert(p.to_string());
        }
    }
    if r.microcode.status == "missing-package" {
        set.insert(r.microcode.package.to_string());
    }
    set.into_iter().collect()
}

fn device_label(d: &Device) -> String {
    if d.name.is_empty() {
        format!("{} {:04x}:{:04x}", d.kind(), d.vendor, d.device)
    } else {
        d.name.clone()
    }
}

pub fn issues(r: &Report) -> Vec<Issue> {
    let mut out: Vec<Issue> = Vec::new();
    let mut by_pkg: BTreeMap<&str, Vec<&Missing>> = BTreeMap::new();
    for m in &r.missing {
        if m.optional {
            continue;
        }
        if m.present {
            out.push(Issue {
                id: format!("firmware-restart:{}", m.file),
                severity: "info",
                text: format!("{} was missing at startup and is installed now", m.file),
                fix: "Restart to load it".into(),
                command: String::new(),
            });
            continue;
        }
        match m.package {
            Some(p) if !m.package_installed => by_pkg.entry(p).or_default().push(m),
            Some(p) => out.push(Issue {
                id: format!("firmware-unpackaged:{}", m.file),
                severity: "warning",
                text: format!("{} needs {}, which the installed {} does not include yet", if m.driver.is_empty() { "A device" } else { m.driver.as_str() }, m.file, p),
                fix: "A newer firmware release is needed: watch for updates to the firmware packages".into(),
                command: String::new(),
            }),
            None => out.push(Issue {
                id: format!("firmware-unknown:{}", m.file),
                severity: "warning",
                text: format!("{} needs firmware {}, which no known package provides", if m.driver.is_empty() { "A device" } else { m.driver.as_str() }, m.file),
                fix: "Search for the file name in the device maker's Linux downloads".into(),
                command: String::new(),
            }),
        }
    }
    let mut fw: Vec<Issue> = by_pkg
        .into_iter()
        .map(|(p, list)| {
            let fam = fwmap::family(&list[0].file);
            let drivers: BTreeSet<&str> = list.iter().map(|m| m.driver.as_str()).filter(|d| !d.is_empty()).collect();
            let who = if drivers.is_empty() { String::new() } else { format!(" ({})", drivers.into_iter().collect::<Vec<_>>().join(", ")) };
            Issue {
                id: format!("firmware:{}", p),
                severity: "warning",
                text: format!("Firmware for {}{} is missing: {}", fam, who, list.iter().map(|m| m.file.as_str()).take(3).collect::<Vec<_>>().join(", ")),
                fix: if r.headless && list.iter().any(|m| wireless(p, &m.file)) { format!("install {} once a network is up, or use {}", p, DRIVERS_EDITION) } else { format!("install {}", p) },
                command: "sudo kwick-hwcheck install".into(),
            }
        })
        .collect();
    fw.append(&mut out);
    let mut out = fw;
    for d in &r.nvidia {
        let proprietary = d.driver == "nvidia";
        if proprietary {
            continue;
        }
        let modern = d.device >= 0x1e00;
        if modern || d.driver.is_empty() {
            out.push(Issue {
                id: format!("nvidia:{}", d.slot),
                severity: "warning",
                text: format!("NVIDIA GPU {} is running {}", device_label(d), if d.driver.is_empty() { "without a driver".to_string() } else { format!("on {}", d.driver) }),
                fix: "NVIDIA GPU: install the driver with kwick-gpu".into(),
                command: "sudo kwick-gpu install".into(),
            });
        }
    }
    for d in &r.unbound {
        if d.vendor == 0x10de && d.class >> 16 == 0x03 {
            continue;
        }
        let important = d.important();
        if !important && d.candidates.is_empty() {
            continue;
        }
        let (text, fix) = if d.candidates.is_empty() {
            (format!("No driver for {} ({})", device_label(d), d.slot), "This kernel has no driver for it yet".to_string())
        } else {
            (
                format!("The {} driver did not start for {} ({})", d.candidates.join(", "), device_label(d), d.slot),
                "Check the missing firmware above, then restart".to_string(),
            )
        };
        out.push(Issue { id: format!("driver:{}:{}", d.bus, d.slot), severity: if important { "warning" } else { "info" }, text, fix, command: String::new() });
    }
    if r.gpu.accelerated == Some(false) {
        let vm = r.microcode.virtual_machine || r.gpu.cards.iter().any(|c| matches!(c.vendor, 0x1af4 | 0x15ad | 0x1234 | 0x80ee | 0x1414 | 0x1b36));
        out.push(Issue {
            id: "graphics:software".into(),
            severity: "warning",
            text: if r.gpu.renderer.is_empty() { "Graphics are drawn in software".to_string() } else { format!("Graphics are drawn in software ({})", r.gpu.renderer) },
            fix: if vm { "Turn on 3D acceleration in the virtual machine's display settings".into() } else { "Install the GPU driver and firmware with kwick-gpu".into() },
            command: if vm { String::new() } else { "sudo kwick-gpu install".into() },
        });
    }
    let m = &r.microcode;
    match m.status {
        "missing-package" => out.push(Issue {
            id: "microcode:package".into(),
            severity: "warning",
            text: format!("{} processor microcode updates are not installed", m.vendor),
            fix: format!("install {}", m.package),
            command: "sudo kwick-hwcheck install".into(),
        }),
        "not-loaded" => out.push(Issue {
            id: "microcode:early".into(),
            severity: "warning",
            text: format!(
                "A newer {} microcode (0x{:x}) is installed but the processor runs 0x{:x}: it was not loaded at startup",
                m.vendor,
                m.available.unwrap_or(0),
                m.running.unwrap_or(0)
            ),
            fix: "Rewrite the boot entries so they load ucode.img, then restart".into(),
            command: "sudo kwick-kernel sync".into(),
        }),
        _ => {}
    }
    if r.secure_boot.state == "on" && !r.secure_boot.shim {
        out.push(Issue {
            id: "secure-boot:bypassed".into(),
            severity: "info",
            text: "Secure Boot is on, but this system started without shim (for example from a USB tool that bypasses it): an installed KwickOS will not start until Secure Boot is turned off".into(),
            fix: secureboot::guidance().into(),
            command: String::new(),
        });
    }
    if r.log_source == "unreadable" {
        out.push(Issue {
            id: "log:unreadable".into(),
            severity: "info",
            text: "Kernel messages need administrator rights, so firmware load errors were not checked".into(),
            fix: "Run it as an administrator".into(),
            command: "sudo kwick-hwcheck".into(),
        });
    }
    out
}

fn device_json(d: &Device) -> String {
    Obj::new()
        .str("bus", d.bus)
        .str("slot", &d.slot)
        .str("class", &format!("0x{:06x}", d.class))
        .str("vendor", &format!("{:04x}", d.vendor))
        .str("device", &format!("{:04x}", d.device))
        .str("name", &d.name)
        .str("kind", d.kind())
        .str("driver", &d.driver)
        .str("modalias", &d.modalias)
        .raw("modules", str_arr(&d.candidates))
        .bool("important", d.important())
        .build()
}

pub fn to_json(r: &Report) -> String {
    let missing = arr(r
        .missing
        .iter()
        .map(|m| {
            Obj::new()
                .str("file", &m.file)
                .str("driver", &m.driver)
                .str("device", &m.device)
                .num("error", m.error as i64)
                .str("source", m.source)
                .opt_str("package", m.package)
                .bool("package_installed", m.package_installed)
                .bool("present", m.present)
                .bool("optional", m.optional)
                .build()
        })
        .collect());
    let cards = arr(r
        .gpu
        .cards
        .iter()
        .map(|c| {
            Obj::new()
                .str("card", &c.name)
                .str("driver", &c.driver)
                .str("vendor", &format!("{:04x}", c.vendor))
                .str("device", &format!("{:04x}", c.device))
                .str("vendor_name", gpu::vendor_name(c.vendor))
                .bool("boot_vga", c.boot_vga)
                .opt_bool("hardware", c.hardware)
                .build()
        })
        .collect());
    let m = &r.microcode;
    let hex = |v: Option<u32>| v.map(|x| format!("0x{:x}", x));
    let microcode = Obj::new()
        .bool("applicable", m.applicable)
        .str("vendor", &m.vendor)
        .str("status", m.status)
        .opt_str("running", hex(m.running).as_deref())
        .opt_str("available", hex(m.available).as_deref())
        .str("signature", &if m.applicable { format!("0x{:x}", m.signature) } else { String::new() })
        .str("package", m.package)
        .bool("package_files", m.package_files)
        .bool("early", m.early)
        .bool("virtual_machine", m.virtual_machine)
        .build();
    let s = &r.secure_boot;
    let sb = Obj::new()
        .str("state", s.state)
        .bool("efi", s.efi)
        .bool("enabled", s.enabled)
        .bool("setup_mode", s.setup_mode)
        .bool("shim", s.shim)
        .bool("shim_validation", s.shim_validation)
        .str("lockdown", &s.lockdown)
        .str("guidance", if s.efi { secureboot::guidance() } else { "" })
        .build();
    let issues = arr(r
        .issues
        .iter()
        .map(|i| Obj::new().str("id", &i.id).str("severity", i.severity).str("text", &i.text).str("fix", &i.fix).str("command", &i.command).build())
        .collect());
    let warnings = r.issues.iter().filter(|i| i.severity == "warning").count();
    Obj::new()
        .num("version", 1)
        .str("kernel", &r.kernel)
        .str("arch", &r.arch)
        .bool("ok", warnings == 0)
        .num("warnings", warnings as i64)
        .raw("packages", str_arr(&r.packages))
        .bool("headless", r.headless)
        .raw("wireless_packages", str_arr(&wireless_packages(r)))
        .raw("firmware", Obj::new().str("log", r.log_source).raw("missing", missing).build())
        .raw("devices", Obj::new().raw("unbound", arr(r.unbound.iter().map(device_json).collect())).build())
        .raw(
            "gpu",
            Obj::new()
                .raw("cards", cards)
                .str("renderer", &r.gpu.renderer)
                .str("renderer_class", r.gpu.renderer_class)
                .opt_bool("accelerated", r.gpu.accelerated)
                .build(),
        )
        .raw("microcode", microcode)
        .raw("secure_boot", sb)
        .raw("issues", issues)
        .build()
}

pub fn gpu_line(g: &Gpu) -> String {
    let main = g.cards.iter().find(|c| c.hardware == Some(true) && c.boot_vga).or_else(|| g.cards.iter().find(|c| c.hardware == Some(true))).or(g.cards.first());
    let Some(c) = main else { return "no display device".into() };
    let v = gpu::vendor_name(c.vendor);
    let acc = match g.accelerated {
        Some(true) => "hardware accelerated",
        Some(false) => "software rendering",
        None => "acceleration unknown",
    };
    let drv = if c.driver.is_empty() { "no driver".to_string() } else { c.driver.clone() };
    let who = if v.is_empty() { drv } else { format!("{} {}", v, drv) };
    if g.renderer.is_empty() {
        format!("{}, {}", who, acc)
    } else {
        format!("{}, {} ({})", who, acc, g.renderer)
    }
}

pub fn microcode_line(m: &Microcode) -> String {
    let h = |v: Option<u32>| v.map(|x| format!("0x{:x}", x)).unwrap_or_else(|| "unknown".into());
    match m.status {
        "not-applicable" => "not used on this processor".into(),
        "virtual-machine" => format!("{} in a virtual machine, the host loads it ({})", m.vendor, h(m.running)),
        "missing-package" => format!("{} {}, updates not installed ({} missing)", m.vendor, h(m.running), m.package),
        "not-loaded" => format!("{} {}, newer {} installed but not loaded", m.vendor, h(m.running), h(m.available)),
        "current" => format!("{} {}, up to date{}", m.vendor, h(m.running), if m.early { " (loaded early)" } else { "" }),
        "no-update" => format!("{} {}, no newer update for this processor{}", m.vendor, h(m.running), if m.early { " (loaded early)" } else { "" }),
        _ => format!("{} {}", m.vendor, h(m.running)),
    }
}

pub fn secure_boot_line(s: &SecureBoot) -> String {
    match s.state {
        "legacy-bios" => "not available (legacy BIOS boot)".into(),
        "on" if s.shim => format!("on, started through shim{}", if s.lockdown.is_empty() { String::new() } else { format!(", lockdown {}", s.lockdown) }),
        "on" => "on".into(),
        "off" => "off".into(),
        "setup-mode" => "off (firmware is in setup mode)".into(),
        _ => "unknown".into(),
    }
}

pub fn summary(r: &Report) -> String {
    let mut o = String::new();
    o.push_str("KwickOS hardware check\n\n");
    let real: Vec<&Missing> = r.missing.iter().filter(|m| !m.optional && !m.present).collect();
    let fw = if r.log_source == "unreadable" && real.is_empty() {
        "not checked (kernel messages need administrator rights)".to_string()
    } else if real.is_empty() {
        "nothing missing".to_string()
    } else {
        format!("{} file{} missing", real.len(), if real.len() == 1 { "" } else { "s" })
    };
    let drivers = r.unbound.iter().filter(|d| d.important()).count();
    let rows = [
        ("Firmware", fw),
        ("Drivers", if drivers == 0 { "every important device has a driver".to_string() } else { format!("{} device{} without a driver", drivers, if drivers == 1 { "" } else { "s" }) }),
        ("Graphics", gpu_line(&r.gpu)),
        ("Microcode", microcode_line(&r.microcode)),
        ("Secure Boot", secure_boot_line(&r.secure_boot)),
    ];
    for (k, v) in rows {
        o.push_str(&format!("{:<12} {}\n", k, v));
    }
    if !r.issues.is_empty() {
        o.push('\n');
        for i in &r.issues {
            o.push_str(&format!("{} {}\n", if i.severity == "warning" { "!" } else { "-" }, i.text));
            if !i.fix.is_empty() {
                if i.command.is_empty() {
                    o.push_str(&format!("  fix: {}\n", i.fix));
                } else {
                    o.push_str(&format!("  fix: {} ({})\n", i.fix, i.command));
                }
            }
        }
    }
    if !r.packages.is_empty() {
        o.push_str(&format!("\nInstall everything missing with: sudo kwick-hwcheck install\n  ({})\n", r.packages.join(" ")));
    }
    o
}
