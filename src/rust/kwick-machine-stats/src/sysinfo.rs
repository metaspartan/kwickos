use crate::json::{put, r1, Obj, V};
use crate::parse::{friendly_gpu, strip_cpu_model, vendor_short, Zram};
use crate::util::{
    basename, dirname, exists, isdir, jn, join_ws, listdir, py_float, read, read_int, read_int_or, read_str, realpath, sorted, split, splitlines,
    strip,
};
use std::io::BufRead;

pub const PCI_IDS: &[&str] = &["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids", "/usr/share/pci.ids"];
const CPU_SENSORS: &[&str] = &["coretemp", "k10temp", "zenpower", "cpu_thermal", "cpu0_thermal", "soc_thermal", "cpu-thermal", "acpitz"];
const ZONE_TYPES: &[&str] =
    &["x86_pkg_temp", "cpu-thermal", "cpu_thermal", "cpu0-thermal", "soc-thermal", "soc_thermal", "cluster0-thermal", "acpitz"];

pub fn parse_zram(sys: &str) -> Zram {
    let base = jn(&[sys, "block"]);
    let mut z = Zram::default();
    for name in sorted(listdir(&base)) {
        if !name.starts_with("zram") {
            continue;
        }
        let t = match read(&jn(&[&base, &name, "mm_stat"])) {
            Some(t) if !t.is_empty() => t,
            _ => continue,
        };
        let f: Vec<&str> = split(&t).collect();
        let g = |i: usize| f.get(i).and_then(|s| crate::util::py_int(s));
        let a = match g(0) {
            Some(a) => a,
            None => continue,
        };
        z.orig += a;
        let b = match g(1) {
            Some(b) => b,
            None => continue,
        };
        z.compr += b;
        let c = match g(2) {
            Some(c) => c,
            None => continue,
        };
        z.used += c;
        z.devices += 1;
    }
    z
}

pub struct CpuModel {
    pub model: String,
    pub vm: bool,
    pub sockets: i64,
    pub cores: i64,
    pub mhz: f64,
}

pub fn cpu_model(proc: &str) -> CpuModel {
    let info = read(&jn(&[proc, "cpuinfo"])).unwrap_or_default();
    let mut model = String::new();
    let mut hyper = false;
    let mut sockets: Vec<String> = Vec::new();
    let mut cores: Vec<(String, String)> = Vec::new();
    let mut mhz = 0.0f64;
    let mut phys = "0".to_string();
    for line in splitlines(&info) {
        let (k, v) = line.split_once(':').unwrap_or((line, ""));
        let k = strip(k).to_lowercase();
        let v = strip(v);
        if (k == "model name" || k == "cpu model" || k == "hardware") && model.is_empty() {
            model = v.to_string();
        } else if k == "uarch" && model.is_empty() {
            model = v.to_string();
        } else if k == "isa" && model.is_empty() {
            model = format!("RISC-V {}", v.split('_').next().unwrap_or(""));
        } else if k == "flags" && format!(" {}", v).contains(" hypervisor") {
            hyper = true;
        } else if k == "physical id" {
            phys = v.to_string();
            if !sockets.iter().any(|s| s == v) {
                sockets.push(v.to_string());
            }
        } else if k == "core id" {
            let key = (phys.clone(), v.to_string());
            if !cores.contains(&key) {
                cores.push(key);
            }
        } else if k == "cpu mhz" && mhz == 0.0 {
            if let Some(f) = py_float(v) {
                mhz = f;
            }
        }
    }
    if model.is_empty() {
        model = read_str(&jn(&[proc, "device-tree", "model"])).trim_matches('\0').to_string();
    }
    let m = join_ws(&strip_cpu_model(&model));
    CpuModel { model: if m.is_empty() { "Processor".into() } else { m }, vm: hyper, sockets: (sockets.len() as i64).max(1), cores: cores.len() as i64, mhz }
}

fn is_cpu_dir(n: &str) -> bool {
    n.len() > 3 && n.starts_with("cpu") && n[3..].bytes().all(|c| c.is_ascii_digit())
}

pub fn cpu_caches(sys: &str) -> Vec<(String, i64)> {
    let base = jn(&[sys, "devices", "system", "cpu"]);
    let mut seen: Vec<(String, String, String)> = Vec::new();
    let mut totals: Vec<(String, i64)> = Vec::new();
    for cpu in listdir(&base) {
        if !is_cpu_dir(&cpu) {
            continue;
        }
        let cdir = jn(&[&base, &cpu, "cache"]);
        for idx in listdir(&cdir) {
            let d = jn(&[&cdir, &idx]);
            let level = read_str(&jn(&[&d, "level"]));
            let ctype = read_str(&jn(&[&d, "type"]));
            let mut shared = read_str(&jn(&[&d, "shared_cpu_list"]));
            if shared.is_empty() {
                shared = cpu.clone();
            }
            let size = read_str(&jn(&[&d, "size"]));
            if level.is_empty() || ctype == "Instruction" && level != "1" {
                continue;
            }
            let key = (level.clone(), ctype.clone(), shared);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let digits: String = size.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                continue;
            }
            let unit = match size[digits.len()..].chars().next() {
                Some('K') => 1024,
                Some('M') => 1048576,
                Some('G') => 1073741824,
                _ => 1,
            };
            let n = match digits.parse::<i64>() {
                Ok(v) => v * unit,
                Err(_) => continue,
            };
            let name = format!("L{}", level);
            if let Some(e) = totals.iter_mut().find(|e| e.0 == name) {
                e.1 += n;
            } else {
                totals.push((name, n));
            }
        }
    }
    totals
}

pub fn cpu_freq_paths(ids: &[i64], sys: &str) -> (Vec<String>, i64) {
    let base = jn(&[sys, "devices", "system", "cpu"]);
    let mut cur = Vec::new();
    let mut maxf = 0i64;
    for i in ids {
        let d = jn(&[&base, &format!("cpu{}", i), "cpufreq"]);
        let mut p = jn(&[&d, "scaling_cur_freq"]);
        if !exists(&p) {
            p = jn(&[&d, "cpuinfo_cur_freq"]);
        }
        if exists(&p) {
            cur.push(p);
        }
        let m = read_int(&jn(&[&d, "cpuinfo_max_freq"])).unwrap_or(0);
        if m > maxf {
            maxf = m;
        }
    }
    (cur, maxf.div_euclid(1000))
}

fn is_temp_input(n: &str) -> bool {
    n.strip_prefix("temp").and_then(|r| r.strip_suffix("_input")).is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()))
}

pub fn find_cpu_temp(sys: &str) -> String {
    let hw = jn(&[sys, "class", "hwmon"]);
    let mut best: Option<(usize, String)> = None;
    for h in sorted(listdir(&hw)) {
        let name = read_str(&jn(&[&hw, &h, "name"]));
        let rank = match CPU_SENSORS.iter().position(|s| *s == name) {
            Some(r) => r,
            None => continue,
        };
        let mut inputs: Vec<String> = listdir(&jn(&[&hw, &h])).into_iter().filter(|n| is_temp_input(n)).collect();
        inputs.sort();
        if inputs.is_empty() {
            continue;
        }
        let mut pick = inputs[0].clone();
        for n in &inputs {
            let label = read_str(&jn(&[&hw, &h, &n.replace("_input", "_label")])).to_lowercase();
            if label.starts_with("package") || label.starts_with("tctl") || label.starts_with("tdie") {
                pick = n.clone();
                break;
            }
        }
        if best.as_ref().is_none_or(|b| rank < b.0) {
            best = Some((rank, jn(&[&hw, &h, &pick])));
        }
    }
    if let Some(b) = best {
        return b.1;
    }
    let tz = jn(&[sys, "class", "thermal"]);
    for z in sorted(listdir(&tz)) {
        if ZONE_TYPES.contains(&read_str(&jn(&[&tz, &z, "type"])).as_str()) {
            return jn(&[&tz, &z, "temp"]);
        }
    }
    String::new()
}

pub fn milli(v: Option<i64>) -> Option<f64> {
    v.map(|v| r1(v as f64 / 1000.0))
}

pub fn pci_name(vendor: &str, device: &str, paths: &[&str]) -> (String, String) {
    let vendor = vendor.to_lowercase().replace("0x", "");
    let device = device.to_lowercase().replace("0x", "");
    if vendor.is_empty() {
        return (String::new(), String::new());
    }
    let prefix = format!("{}  ", vendor);
    for path in paths {
        let f = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        let mut r = std::io::BufReader::with_capacity(65536, f);
        let mut vname = String::new();
        let mut inside = false;
        let mut raw = Vec::with_capacity(256);
        loop {
            raw.clear();
            match r.read_until(b'\n', &mut raw) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if !inside && !raw.starts_with(prefix.as_bytes()) {
                continue;
            }
            let mut line = String::from_utf8_lossy(&raw).into_owned();
            if line.ends_with("\r\n") {
                line.truncate(line.len() - 2);
                line.push('\n');
            }
            if !inside {
                if line.starts_with(&prefix) {
                    vname = strip(&line[prefix.len()..]).to_string();
                    inside = true;
                }
                continue;
            }
            if line.starts_with("\t\t") || line.starts_with('#') {
                continue;
            }
            if !line.starts_with('\t') {
                break;
            }
            let c: Vec<char> = line.chars().collect();
            let id: String = c.iter().skip(1).take(4).collect();
            if id.to_lowercase() == device {
                let rest: String = c.iter().skip(5).collect();
                return (vname, strip(&rest).to_string());
            }
        }
        if !vname.is_empty() {
            return (vname, String::new());
        }
    }
    (String::new(), String::new())
}

#[derive(Clone, Debug)]
pub struct Gpu {
    pub card: String,
    pub path: String,
    pub pdev: String,
    pub vendor: String,
    pub vendor_id: String,
    pub driver: String,
    pub name: String,
    pub hwmon: String,
}

fn card_key(n: &str) -> i64 {
    let t = n.get(4..).unwrap_or("");
    if !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit()) {
        t.parse().unwrap_or(999)
    } else {
        999
    }
}

pub fn find_gpus(sys: &str, ids: &[&str]) -> Vec<Gpu> {
    let drm = jn(&[sys, "class", "drm"]);
    let mut cards = listdir(&drm);
    cards.sort_by_key(|n| card_key(n));
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for card in cards {
        let ok = card.len() > 4 && card.starts_with("card") && card[4..].bytes().all(|c| c.is_ascii_digit());
        if !ok {
            continue;
        }
        let dev = jn(&[&drm, &card, "device"]);
        let real = realpath(&dev);
        if seen.contains(&real) {
            continue;
        }
        seen.push(real.clone());
        let uevent = read(&jn(&[&dev, "uevent"])).unwrap_or_default();
        let mut driver = String::new();
        for line in splitlines(&uevent) {
            if let Some(d) = line.strip_prefix("DRIVER=") {
                driver = strip(d).to_string();
            }
        }
        let vendor = read_str(&jn(&[&dev, "vendor"])).replace("0x", "");
        let device = read_str(&jn(&[&dev, "device"])).replace("0x", "");
        let (vname, mut dname) = if !vendor.is_empty() { pci_name(&vendor, &device, ids) } else { (String::new(), String::new()) };
        if vendor.is_empty() {
            let compat = read_str(&jn(&[&dev, "of_node", "compatible"]));
            let first = compat.split('\0').next().unwrap_or("").to_string();
            dname = if first.is_empty() { String::new() } else { first.rsplit(',').next().unwrap_or("").to_uppercase() };
        }
        let name = friendly_gpu(&vname, &dname, &vendor, &driver);
        let mut hw = sorted(listdir(&jn(&[&dev, "hwmon"])));
        let hwmon = if hw.is_empty() { String::new() } else { jn(&[&dev, "hwmon", &hw.remove(0)]) };
        if driver.is_empty() && vendor.is_empty() {
            continue;
        }
        let vend = match vendor_short(&vendor) {
            Some(s) => s.to_string(),
            None if !vname.is_empty() => vname.clone(),
            None => driver.clone(),
        };
        out.push(Gpu { card: card.clone(), path: dev, pdev: basename(&real).to_string(), vendor: vend, vendor_id: vendor, driver, name, hwmon });
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct GpuSample {
    pub busy: V,
    pub vram_used: V,
    pub vram_total: V,
    pub gtt_used: V,
    pub gtt_total: V,
    pub freq: V,
    pub max_freq: V,
    pub temp: V,
    pub power: V,
}

impl Default for V {
    fn default() -> V {
        V::Null
    }
}

fn oiv(v: Option<i64>) -> V {
    v.map(V::Int).unwrap_or(V::Null)
}

pub fn gpu_device_sample(g: &Gpu) -> GpuSample {
    let dev = g.path.as_str();
    let mut out = GpuSample {
        busy: oiv(read_int(&jn(&[dev, "gpu_busy_percent"]))),
        vram_used: oiv(read_int(&jn(&[dev, "mem_info_vram_used"]))),
        vram_total: oiv(read_int(&jn(&[dev, "mem_info_vram_total"]))),
        gtt_used: oiv(read_int(&jn(&[dev, "mem_info_gtt_used"]))),
        gtt_total: oiv(read_int(&jn(&[dev, "mem_info_gtt_total"]))),
        ..Default::default()
    };
    let card = dirname(dev);
    let mut have = false;
    for (cur, mx) in [
        ("gt_act_freq_mhz", "gt_max_freq_mhz"),
        ("gt_cur_freq_mhz", "gt_max_freq_mhz"),
        ("gt/gt0/rps_act_freq_mhz", "gt/gt0/rps_max_freq_mhz"),
    ] {
        if let Some(v) = read_int(&jn(&[card, cur])) {
            out.freq = V::Int(v);
            out.max_freq = oiv(read_int(&jn(&[card, mx])));
            have = true;
            break;
        }
    }
    if !have {
        for t in ["tile0/gt0/freq0", "tile0/gt0/freq"] {
            let a = read_int(&jn(&[dev, t, "act_freq"]));
            let v = match a {
                Some(x) if x != 0 => Some(x),
                _ => read_int(&jn(&[dev, t, "cur_freq"])),
            };
            if let Some(v) = v {
                out.freq = V::Int(v);
                out.max_freq = oiv(read_int(&jn(&[dev, t, "max_freq"])));
                have = true;
                break;
            }
        }
    }
    if !have {
        let df = jn(&[dev, "devfreq"]);
        for d in listdir(&df) {
            if let Some(v) = read_int(&jn(&[&df, &d, "cur_freq"])) {
                out.freq = V::Int(v.div_euclid(1000000));
                let m = read_int_or(&jn(&[&df, &d, "max_freq"]), 0).div_euclid(1000000);
                out.max_freq = if m != 0 { V::Int(m) } else { V::Null };
                have = true;
                break;
            }
        }
    }
    let h = g.hwmon.as_str();
    if !h.is_empty() {
        if !have {
            if let Some(f) = read_int(&jn(&[h, "freq1_input"])) {
                out.freq = V::Int(f.div_euclid(1000000));
            }
        }
        out.temp = milli(read_int(&jn(&[h, "temp1_input"]))).map(V::Float).unwrap_or(V::Null);
        let p = read_int(&jn(&[h, "power1_average"])).or_else(|| read_int(&jn(&[h, "power1_input"])));
        if let Some(p) = p {
            out.power = V::Float(r1(p as f64 / 1000000.0));
        }
    }
    out
}

pub fn battery_paths(sys: &str) -> (Vec<String>, Vec<String>) {
    let base = jn(&[sys, "class", "power_supply"]);
    let mut bats = Vec::new();
    let mut ac = Vec::new();
    for n in sorted(listdir(&base)) {
        let d = jn(&[&base, &n]);
        let t = read_str(&jn(&[&d, "type"]));
        if t == "Battery" && read_str(&jn(&[&d, "scope"])) != "Device" {
            bats.push(d);
        } else if ["Mains", "USB", "USB_C", "USB_PD"].contains(&t.as_str()) {
            ac.push(d);
        }
    }
    (bats, ac)
}

fn nz(v: Option<i64>) -> Option<i64> {
    v.filter(|x| *x != 0)
}

pub fn battery_sample(bats: &[String], ac: &[String]) -> Option<V> {
    if bats.is_empty() {
        return None;
    }
    let (mut now, mut full, mut design, mut power) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut cap_sum = 0i64;
    let mut status = String::new();
    let mut cycles: Option<i64> = None;
    let mut model = String::new();
    for d in bats {
        let r = |n: &str| read_int(&jn(&[d, n]));
        let volt = nz(r("voltage_now")).or(nz(r("voltage_min_design"))).unwrap_or(0) as f64 / 1e6;
        let (n, f, ds);
        if let Some(e) = r("energy_now") {
            n = e as f64 / 1e6;
            f = r("energy_full").unwrap_or(0) as f64 / 1e6;
            ds = r("energy_full_design").unwrap_or(0) as f64 / 1e6;
        } else {
            n = r("charge_now").unwrap_or(0) as f64 / 1e6 * volt;
            f = r("charge_full").unwrap_or(0) as f64 / 1e6 * volt;
            ds = r("charge_full_design").unwrap_or(0) as f64 / 1e6 * volt;
        }
        now += n;
        full += f;
        design += ds;
        if let Some(p) = r("power_now") {
            power += (p as f64).abs() / 1e6;
        } else if let Some(c) = r("current_now") {
            power += (c as f64).abs() / 1e6 * volt;
        }
        cap_sum += r("capacity").unwrap_or(0);
        let st = read_str(&jn(&[d, "status"]));
        if !st.is_empty() && (status.is_empty() || st == "Charging" || st == "Discharging") {
            status = st;
        }
        if let Some(c) = r("cycle_count") {
            if c > 0 {
                cycles = Some(c);
            }
        }
        if model.is_empty() {
            let parts: Vec<String> = [read_str(&jn(&[d, "manufacturer"])), read_str(&jn(&[d, "model_name"]))].into_iter().filter(|x| !x.is_empty()).collect();
            model = parts.join(" ");
        }
    }
    let level = if full > 0.0 { (now * 100.0 / full).round_ties_even() } else { (cap_sum as f64 / bats.len() as f64).round_ties_even() };
    let plugged = ac.iter().any(|a| read_int(&jn(&[a, "online"])).unwrap_or(0) != 0) || ["Charging", "Full", "Not charging"].contains(&status.as_str());
    let mut remaining: Option<i64> = None;
    if power > 0.05 {
        if status == "Discharging" {
            remaining = Some((now / power * 3600.0) as i64);
        } else if status == "Charging" && full > now {
            remaining = Some(((full - now) / power * 3600.0) as i64);
        }
    }
    let level = if level < 0.0 {
        0
    } else if level > 100.0 {
        100
    } else {
        level as i64
    };
    let mut o: Obj = Vec::with_capacity(11);
    put(&mut o, "level", V::Int(level));
    put(&mut o, "status", V::Str(if status.is_empty() { "Unknown".to_string() } else { status }.into()));
    put(&mut o, "plugged", V::Bool(plugged));
    put(&mut o, "power", if power != 0.0 { V::Float(r1(power)) } else { V::Null });
    put(&mut o, "remaining", oiv(remaining));
    put(
        &mut o,
        "health",
        if design > 0.0 && full > 0.0 { V::Int((full * 100.0 / design).round_ties_even() as i64) } else { V::Null },
    );
    put(&mut o, "cycles", oiv(cycles));
    put(&mut o, "energy", if now != 0.0 { V::Float(r1(now)) } else { V::Null });
    put(&mut o, "full", if full != 0.0 { V::Float(r1(full)) } else { V::Null });
    put(&mut o, "design", if design != 0.0 { V::Float(r1(design)) } else { V::Null });
    put(&mut o, "model", V::Str(model.into()));
    Some(V::Obj(o))
}

pub fn physical_disk(name: &str, sys: &str) -> bool {
    for p in ["loop", "ram", "zram", "fd", "sr", "nbd", "dm-", "md", "drbd"] {
        if name.starts_with(p) {
            return false;
        }
    }
    let base = jn(&[sys, "block", name]);
    if !isdir(&base) {
        return false;
    }
    if read_int(&jn(&[&base, "size"])).unwrap_or(0) <= 0 {
        return false;
    }
    exists(&jn(&[&base, "device"])) || ["nvme", "mmcblk", "sd", "vd", "xvd", "hd"].iter().any(|p| name.starts_with(p))
}

#[derive(Clone, Debug)]
pub struct DiskMeta {
    pub name: String,
    pub model: String,
    pub size: i64,
    pub kind: &'static str,
    pub removable: bool,
}

pub fn disk_info(name: &str, sys: &str) -> DiskMeta {
    let base = jn(&[sys, "block", name]);
    let mut model = read_str(&jn(&[&base, "device", "model"]));
    if model.is_empty() {
        model = read_str(&jn(&[&base, "device", "name"]));
    }
    let vendor = read_str(&jn(&[&base, "device", "vendor"]));
    if !vendor.is_empty() && !model.is_empty() && !model.to_lowercase().starts_with(&vendor.to_lowercase()) {
        let up = vendor.to_uppercase();
        if up != "ATA" && up != "VIRTIO" {
            model = format!("{} {}", vendor, model);
        }
    }
    let rot = read_int(&jn(&[&base, "queue", "rotational"])).unwrap_or(0);
    let removable = read_int(&jn(&[&base, "removable"])).unwrap_or(0);
    let kind = if name.starts_with("nvme") {
        "NVMe SSD"
    } else if name.starts_with("mmcblk") {
        if read_str(&jn(&[&base, "device", "type"])) == "MMC" {
            "eMMC"
        } else {
            "SD card"
        }
    } else if name.starts_with("vd") || name.starts_with("xvd") {
        "Virtual disk"
    } else if removable != 0 {
        "Removable"
    } else if rot != 0 {
        "HDD"
    } else {
        "SSD"
    };
    DiskMeta { name: name.to_string(), model: join_ws(&model), size: read_int(&jn(&[&base, "size"])).unwrap_or(0) * 512, kind, removable: removable != 0 }
}

pub fn disk_of(source: &str, sys: &str) -> String {
    if !source.starts_with("/dev/") {
        return String::new();
    }
    let mut name = basename(&realpath(source)).to_string();
    for _ in 0..4 {
        let cls = jn(&[sys, "class", "block", &name]);
        if isdir(&jn(&[sys, "block", &name])) {
            let slaves = listdir(&jn(&[sys, "block", &name, "slaves"]));
            if !slaves.is_empty() && (name.starts_with("dm-") || name.starts_with("md")) {
                name = slaves[0].clone();
                continue;
            }
            return name;
        }
        let parent = basename(dirname(&realpath(&cls))).to_string();
        if parent == name || parent.is_empty() {
            return String::new();
        }
        name = parent;
    }
    name
}

pub fn iface_kind(name: &str, sys: &str) -> &'static str {
    let base = jn(&[sys, "class", "net", name]);
    if isdir(&jn(&[&base, "wireless"])) || exists(&jn(&[&base, "phy80211"])) {
        return "wifi";
    }
    if name.starts_with("wwan") || name.starts_with("ww") {
        return "cellular";
    }
    if !exists(&jn(&[&base, "device"])) {
        for p in ["tun", "tap", "wg", "ppp", "vpn", "tailscale", "zt"] {
            if name.starts_with(p) {
                return "vpn";
            }
        }
        return "virtual";
    }
    "ethernet"
}

pub fn iface_ipv4(name: &str) -> String {
    let n: String = name.chars().take(15).collect();
    let nb = n.as_bytes();
    if nb.contains(&0) {
        return String::new();
    }
    let mut buf = [0u8; 256];
    let k = nb.len().min(256);
    buf[..k].copy_from_slice(&nb[..k]);
    unsafe {
        let s = libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0);
        if s < 0 {
            return String::new();
        }
        let rc = libc::ioctl(s, 0x8915 as _, buf.as_mut_ptr());
        libc::close(s);
        if rc < 0 {
            return String::new();
        }
    }
    format!("{}.{}.{}.{}", buf[20], buf[21], buf[22], buf[23])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{w, Tmp};

    #[test]
    fn cpu_models() {
        let t = Tmp::new();
        w(&t.p("proc/cpuinfo"), "processor\t: 0\nmodel name\t: Intel(R) Core(TM) i7-1165G7 CPU @ 2.80GHz\nphysical id\t: 0\ncore id\t: 0\ncpu MHz\t\t: 2800.000\nflags\t\t: fpu vme hypervisor sse\n\nprocessor\t: 1\nmodel name\t: Intel(R) Core(TM) i7-1165G7 CPU @ 2.80GHz\nphysical id\t: 0\ncore id\t: 1\n");
        let m = cpu_model(&t.p("proc"));
        assert_eq!(m.model, "Intel Core i7-1165G7");
        assert!(m.vm);
        assert_eq!((m.cores, m.sockets, m.mhz), (2, 1, 2800.0));
        w(&t.p("proc/cpuinfo"), "model name\t: AMD Ryzen 7 5800X 8-Core Processor\n");
        assert_eq!(cpu_model(&t.p("proc")).model, "AMD Ryzen 7 5800X");
        w(&t.p("proc/cpuinfo"), "processor\t: 0\nhart\t\t: 0\nisa\t\t: rv64imafdcv_zicbom\nmmu\t\t: sv39\nuarch\t\t: spacemit,x60\n");
        assert_eq!(cpu_model(&t.p("proc")).model, "RISC-V rv64imafdcv");
        w(&t.p("proc/cpuinfo"), "processor\t: 0\nBogoMIPS\t: 48.00\n");
        w(&t.p("proc/device-tree/model"), "Raspberry Pi 5 Model B Rev 1.0\0");
        assert_eq!(cpu_model(&t.p("proc")).model, "Raspberry Pi 5 Model B Rev 1.0");
    }

    #[test]
    fn caches_count_shared_once() {
        let t = Tmp::new();
        for cpu in ["cpu0", "cpu1"] {
            for (idx, level, ctype, size, shared) in [
                ("index0", "1", "Data", "48K", &cpu[3..]),
                ("index1", "1", "Instruction", "32K", &cpu[3..]),
                ("index2", "2", "Unified", "1280K", &cpu[3..]),
                ("index3", "3", "Unified", "12288K", "0-1"),
            ] {
                let d = t.p(&format!("sys/devices/system/cpu/{}/cache/{}", cpu, idx));
                w(&format!("{}/level", d), level);
                w(&format!("{}/type", d), ctype);
                w(&format!("{}/size", d), size);
                w(&format!("{}/shared_cpu_list", d), shared);
            }
        }
        let c = cpu_caches(&t.p("sys"));
        let g = |k: &str| c.iter().find(|e| e.0 == k).unwrap().1;
        assert_eq!(g("L1"), 2 * (48 + 32) * 1024);
        assert_eq!(g("L2"), 2 * 1280 * 1024);
        assert_eq!(g("L3"), 12288 * 1024);
    }

    #[test]
    fn temps_and_freq() {
        let t = Tmp::new();
        assert_eq!(find_cpu_temp(&t.p("sys")), "");
        w(&t.p("sys/class/thermal/thermal_zone0/type"), "cpu-thermal");
        w(&t.p("sys/class/thermal/thermal_zone0/temp"), "52000");
        assert_eq!(find_cpu_temp(&t.p("sys")), t.p("sys/class/thermal/thermal_zone0/temp"));
        w(&t.p("sys/class/hwmon/hwmon0/name"), "acpitz");
        w(&t.p("sys/class/hwmon/hwmon0/temp1_input"), "40000");
        w(&t.p("sys/class/hwmon/hwmon1/name"), "coretemp");
        w(&t.p("sys/class/hwmon/hwmon1/temp1_input"), "61000");
        w(&t.p("sys/class/hwmon/hwmon1/temp1_label"), "Core 0");
        w(&t.p("sys/class/hwmon/hwmon1/temp2_input"), "65000");
        w(&t.p("sys/class/hwmon/hwmon1/temp2_label"), "Package id 0");
        let p = find_cpu_temp(&t.p("sys"));
        assert_eq!(p, t.p("sys/class/hwmon/hwmon1/temp2_input"));
        assert_eq!(milli(read_int(&p)), Some(65.0));
        for (i, (cur, mx)) in [(1200000, 3000000), (2400000, 4200000)].iter().enumerate() {
            let d = t.p(&format!("sys/devices/system/cpu/cpu{}/cpufreq", i));
            w(&format!("{}/scaling_cur_freq", d), &cur.to_string());
            w(&format!("{}/cpuinfo_max_freq", d), &mx.to_string());
        }
        let (paths, maxf) = cpu_freq_paths(&[0, 1], &t.p("sys"));
        assert_eq!((paths.len(), maxf), (2, 4200));
    }

    #[test]
    fn zram() {
        let t = Tmp::new();
        w(&t.p("sys/block/zram0/mm_stat"), "104857600 31457280 33554432 0 33554432 10 0 100 0\n");
        w(&t.p("sys/block/zram1/mm_stat"), "garbage\n");
        w(&t.p("sys/block/sda/size"), "100");
        assert_eq!(parse_zram(&t.p("sys")), Zram { devices: 1, orig: 104857600, compr: 31457280, used: 33554432 });
    }

    fn block(t: &Tmp, name: &str, size: i64, model: &str, rot: i64, removable: i64, device: bool) {
        let b = t.p(&format!("sys/block/{}", name));
        w(&format!("{}/size", b), &size.to_string());
        w(&format!("{}/queue/rotational", b), &rot.to_string());
        w(&format!("{}/removable", b), &removable.to_string());
        if device {
            w(&format!("{}/device/model", b), model);
        }
    }

    #[test]
    fn disks() {
        let t = Tmp::new();
        let sys = t.p("sys");
        block(&t, "sda", 2000, "WDC WD10EZEX", 1, 0, true);
        w(&t.p("sys/block/sda/device/vendor"), "ATA     ");
        block(&t, "nvme0n1", 0, "Empty", 0, 0, true);
        block(&t, "nvme1n1", 4000, "Samsung SSD 980 PRO 1TB", 0, 0, true);
        block(&t, "vda", 4000, "", 0, 0, false);
        block(&t, "loop0", 100, "", 0, 0, false);
        block(&t, "zram0", 100, "", 0, 0, false);
        assert!(physical_disk("sda", &sys));
        assert!(!physical_disk("nvme0n1", &sys));
        assert!(!physical_disk("loop0", &sys));
        assert!(!physical_disk("zram0", &sys));
        assert!(!physical_disk("sdz", &sys));
        let i = disk_info("sda", &sys);
        assert_eq!((i.model.as_str(), i.kind, i.size), ("WDC WD10EZEX", "HDD", 2000 * 512));
        assert_eq!(disk_info("nvme1n1", &sys).kind, "NVMe SSD");
        assert_eq!(disk_info("vda", &sys).kind, "Virtual disk");
        let dev = t.p("sys/devices/pci/block/sda/sda1");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::create_dir_all(t.p("sys/class/block")).unwrap();
        std::os::unix::fs::symlink(&dev, t.p("sys/class/block/sda1")).unwrap();
        w(&t.p("dev/sda1"), "");
        assert_eq!(disk_of(&t.p("dev/sda1"), &sys), "");
        assert_eq!(disk_of("/dev/sda1", &sys), "sda");
        assert_eq!(disk_of("server:/x", &sys), "");
        assert_eq!(disk_of("/dev/nonexistent-kwick", &sys), "");
    }

    #[test]
    fn iface_kinds() {
        let t = Tmp::new();
        let sys = t.p("sys");
        for n in ["eth0/device", "wlan0/device", "wlan0/wireless", "docker0", "wg0"] {
            std::fs::create_dir_all(t.p(&format!("sys/class/net/{}", n))).unwrap();
        }
        assert_eq!(iface_kind("eth0", &sys), "ethernet");
        assert_eq!(iface_kind("wlan0", &sys), "wifi");
        assert_eq!(iface_kind("docker0", &sys), "virtual");
        assert_eq!(iface_kind("wg0", &sys), "vpn");
    }

    const PCI: &str = "# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]\n\t\t1002 0e3a  Radeon RX 6900 XT\n\t744c  Navi 31 [Radeon RX 7900 XT/7900 XTX/7900M]\n8086  Intel Corporation\n\t46a6  Alder Lake-P GT2 [Iris Xe Graphics]\n10de  NVIDIA Corporation\n";

    #[test]
    fn pci_names() {
        let t = Tmp::new();
        let ids = t.p("pci.ids");
        w(&ids, PCI);
        let i: &[&str] = &[&ids];
        assert_eq!(pci_name("0x1002", "0x73bf", i), ("Advanced Micro Devices, Inc. [AMD/ATI]".into(), "Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]".into()));
        assert_eq!(pci_name("8086", "46a6", i).1, "Alder Lake-P GT2 [Iris Xe Graphics]");
        assert_eq!(pci_name("10de", "2684", i), ("NVIDIA Corporation".into(), "".into()));
        assert_eq!(pci_name("ffff", "0001", i), ("".into(), "".into()));
        let missing = t.p("missing");
        assert_eq!(pci_name("1002", "73bf", &[&missing]), ("".into(), "".into()));
    }

    #[test]
    fn amd_gpu() {
        let t = Tmp::new();
        let ids = t.p("pci.ids");
        w(&ids, PCI);
        let dev = t.p("sys/devices/pci0000:00/0000:03:00.0");
        w(&format!("{}/uevent", dev), "DRIVER=amdgpu\nPCI_ID=1002:73BF\n");
        w(&format!("{}/vendor", dev), "0x1002");
        w(&format!("{}/device", dev), "0x73bf");
        w(&format!("{}/gpu_busy_percent", dev), "37");
        w(&format!("{}/mem_info_vram_used", dev), &(2i64 << 30).to_string());
        w(&format!("{}/mem_info_vram_total", dev), &(16i64 << 30).to_string());
        w(&format!("{}/hwmon/hwmon3/temp1_input", dev), "54000");
        w(&format!("{}/hwmon/hwmon3/power1_average", dev), "45000000");
        w(&format!("{}/hwmon/hwmon3/freq1_input", dev), "2100000000");
        for d in ["card1", "card1-DP-1", "renderD128"] {
            std::fs::create_dir_all(t.p(&format!("sys/class/drm/{}", d))).unwrap();
        }
        std::os::unix::fs::symlink(&dev, t.p("sys/class/drm/card1/device")).unwrap();
        let gpus = find_gpus(&t.p("sys"), &[&ids]);
        assert_eq!(gpus.len(), 1);
        let g = &gpus[0];
        assert_eq!((g.card.as_str(), g.vendor.as_str(), g.driver.as_str(), g.pdev.as_str()), ("card1", "AMD", "amdgpu", "0000:03:00.0"));
        assert_eq!(g.name, "AMD Radeon RX 6800/6800 XT / 6900 XT");
        let s = gpu_device_sample(g);
        assert!(matches!(s.busy, V::Int(37)));
        assert!(matches!(s.vram_total, V::Int(v) if v == 16 << 30));
        assert!(matches!(s.temp, V::Float(v) if v == 54.0));
        assert!(matches!(s.power, V::Float(v) if v == 45.0));
        assert!(matches!(s.freq, V::Int(2100)));
        assert!(find_gpus(&t.p("nosys"), &[]).is_empty());
    }

    #[test]
    fn intel_freq_from_card() {
        let t = Tmp::new();
        let dev = t.p("sys/devices/pci0000:00/0000:00:02.0");
        w(&format!("{}/uevent", dev), "DRIVER=i915\n");
        w(&format!("{}/vendor", dev), "0x8086");
        w(&format!("{}/device", dev), "0x46a6");
        w(&t.p("sys/class/drm/card0/gt_act_freq_mhz"), "650");
        w(&t.p("sys/class/drm/card0/gt_max_freq_mhz"), "1300");
        std::os::unix::fs::symlink(&dev, t.p("sys/class/drm/card0/device")).unwrap();
        let g = &find_gpus(&t.p("sys"), &[])[0];
        assert_eq!(g.name, "Intel GPU (i915)");
        let s = gpu_device_sample(g);
        assert!(matches!(s.busy, V::Null));
        assert!(matches!((s.freq, s.max_freq), (V::Int(650), V::Int(1300))));
        assert!(matches!(s.vram_total, V::Null));
    }

    fn supply(t: &Tmp, name: &str, kv: &[(&str, &str)]) {
        for (k, v) in kv {
            w(&t.p(&format!("sys/class/power_supply/{}/{}", name, k)), v);
        }
    }

    #[test]
    fn batteries() {
        let t = Tmp::new();
        supply(&t, "AC", &[("type", "Mains"), ("online", "1")]);
        let (b, a) = battery_paths(&t.p("sys"));
        assert!(battery_sample(&b, &a).is_none());
        supply(
            &t,
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("capacity", "50"),
                ("energy_now", "25000000"),
                ("energy_full", "50000000"),
                ("energy_full_design", "60000000"),
                ("power_now", "10000000"),
                ("cycle_count", "120"),
                ("manufacturer", "SMP"),
                ("model_name", "L19M3PD6"),
            ],
        );
        supply(&t, "AC", &[("type", "Mains"), ("online", "0")]);
        supply(&t, "hidpp_battery_0", &[("type", "Battery"), ("scope", "Device"), ("capacity", "10")]);
        let (b, a) = battery_paths(&t.p("sys"));
        assert_eq!(b.len(), 1);
        let v = battery_sample(&b, &a).unwrap();
        assert_eq!(v.to_json(), "{\"level\":50,\"status\":\"Discharging\",\"plugged\":false,\"power\":10.0,\"remaining\":9000,\"health\":83,\"cycles\":120,\"energy\":25.0,\"full\":50.0,\"design\":60.0,\"model\":\"SMP L19M3PD6\"}");
        let t = Tmp::new();
        supply(
            &t,
            "BAT1",
            &[
                ("type", "Battery"),
                ("status", "Charging"),
                ("capacity", "80"),
                ("charge_now", "4000000"),
                ("charge_full", "5000000"),
                ("charge_full_design", "5000000"),
                ("current_now", "1000000"),
                ("voltage_now", "10000000"),
            ],
        );
        supply(&t, "ADP1", &[("type", "Mains"), ("online", "1")]);
        let (b, a) = battery_paths(&t.p("sys"));
        let v = battery_sample(&b, &a).unwrap();
        assert_eq!(v.to_json(), "{\"level\":80,\"status\":\"Charging\",\"plugged\":true,\"power\":10.0,\"remaining\":3600,\"health\":100,\"cycles\":null,\"energy\":40.0,\"full\":50.0,\"design\":50.0,\"model\":\"\"}");
    }
}
