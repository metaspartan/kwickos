use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub fn glob(pat: &[u8], s: &[u8]) -> bool {
    let (mut p, mut i) = (0usize, 0usize);
    let (mut star, mut mark) = (usize::MAX, 0usize);
    while i < s.len() {
        if p < pat.len() {
            match pat[p] {
                b'*' => {
                    star = p;
                    mark = i;
                    p += 1;
                    continue;
                }
                b'?' => {
                    p += 1;
                    i += 1;
                    continue;
                }
                b'[' => {
                    if let Some((ok, next)) = class(&pat[p..], s[i]) {
                        if ok {
                            p += next;
                            i += 1;
                            continue;
                        }
                    } else if s[i] == b'[' {
                        p += 1;
                        i += 1;
                        continue;
                    }
                }
                c if c == s[i] => {
                    p += 1;
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }
        if star != usize::MAX {
            p = star + 1;
            mark += 1;
            i = mark;
            continue;
        }
        return false;
    }
    while p < pat.len() && pat[p] == b'*' {
        p += 1;
    }
    p == pat.len()
}

fn class(pat: &[u8], c: u8) -> Option<(bool, usize)> {
    let mut j = 1;
    let neg = j < pat.len() && (pat[j] == b'!' || pat[j] == b'^');
    if neg {
        j += 1;
    }
    let mut ok = false;
    let mut first = true;
    while j < pat.len() && (pat[j] != b']' || first) {
        first = false;
        if j + 2 < pat.len() && pat[j + 1] == b'-' && pat[j + 2] != b']' {
            if pat[j] <= c && c <= pat[j + 2] {
                ok = true;
            }
            j += 3;
        } else {
            if pat[j] == c {
                ok = true;
            }
            j += 1;
        }
    }
    if j >= pat.len() {
        return None;
    }
    Some((ok != neg, j + 1))
}

#[derive(Debug, Default)]
pub struct Aliases {
    pub by_prefix: BTreeMap<String, Vec<(String, String)>>,
}

impl Aliases {
    pub fn add(&mut self, pattern: &str, module: &str) {
        let key: String = pattern.chars().take_while(|c| *c != ':').collect();
        self.by_prefix.entry(key).or_default().push((pattern.to_string(), module.to_string()));
    }

    pub fn load(modules_dir: &Path) -> Aliases {
        let mut a = Aliases::default();
        let text = fs::read_to_string(modules_dir.join("modules.alias")).unwrap_or_default();
        for l in text.lines() {
            let mut it = l.split_whitespace();
            if it.next() != Some("alias") {
                continue;
            }
            if let (Some(p), Some(m)) = (it.next(), it.next()) {
                a.add(p, m);
            }
        }
        if let Ok(bytes) = fs::read(modules_dir.join("modules.builtin.modinfo")) {
            for rec in bytes.split(|b| *b == 0) {
                let rec = String::from_utf8_lossy(rec);
                if let Some((m, p)) = rec.split_once(".alias=") {
                    a.add(p, m);
                }
            }
        }
        a
    }

    pub fn matches(&self, modalias: &str) -> Vec<String> {
        let key: String = modalias.chars().take_while(|c| *c != ':').collect();
        let mut out: Vec<String> = Vec::new();
        if let Some(list) = self.by_prefix.get(&key) {
            for (p, m) in list {
                if glob(p.as_bytes(), modalias.as_bytes()) && !out.contains(m) {
                    out.push(m.clone());
                }
            }
        }
        out
    }

}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub bus: &'static str,
    pub slot: String,
    pub class: u32,
    pub vendor: u32,
    pub device: u32,
    pub driver: String,
    pub module: String,
    pub modalias: String,
    pub candidates: Vec<String>,
    pub name: String,
}

impl Device {
    pub fn important(&self) -> bool {
        if self.bus == "pci" {
            let base = self.class >> 16;
            let sub = (self.class >> 8) & 0xff;
            return matches!(base, 0x01 | 0x02 | 0x03 | 0x04 | 0x0d) || base == 0x0c && sub == 0x03;
        }
        matches!(self.class, 0x01 | 0x02 | 0x0a | 0x0e | 0xe0)
    }

    pub fn ignorable(&self) -> bool {
        if self.bus == "pci" {
            let base = self.class >> 16;
            return base == 0x06 || base == 0x05 || base == 0x08 && self.candidates.is_empty() || base == 0x11 && self.candidates.is_empty();
        }
        self.class == 0x09 || self.class == 0x03 && self.candidates.is_empty()
    }

    pub fn kind(&self) -> &'static str {
        if self.bus == "pci" {
            return match self.class >> 16 {
                0x01 => "storage controller",
                0x02 => "network controller",
                0x03 => "display controller",
                0x04 => "multimedia controller",
                0x0c if (self.class >> 8) & 0xff == 0x03 => "USB controller",
                0x0c => "serial bus controller",
                0x0d => "wireless controller",
                0x08 => "system peripheral",
                0x11 => "signal processing controller",
                0x12 => "processing accelerator",
                _ => "PCI device",
            };
        }
        match self.class {
            0x01 => "USB audio device",
            0x02 | 0x0a => "USB network device",
            0x03 => "USB input device",
            0x08 => "USB storage device",
            0x0e => "USB camera",
            0xe0 => "USB wireless or Bluetooth device",
            0x0b => "USB smart card reader",
            0xff => "USB device",
            _ => "USB device",
        }
    }
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).unwrap_or(0)
}

fn link_name(p: &Path) -> String {
    fs::read_link(p).ok().and_then(|t| t.file_name().map(|s| s.to_string_lossy().to_string())).unwrap_or_default()
}

pub fn read_trim(p: &Path) -> String {
    fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default()
}

fn sorted_entries(dir: &Path) -> Vec<std::fs::DirEntry> {
    let mut v: Vec<_> = fs::read_dir(dir).map(|d| d.flatten().collect()).unwrap_or_default();
    v.sort_by_key(|e| e.file_name());
    v
}

pub fn pci(root: &Path, aliases: &Aliases) -> Vec<Device> {
    let mut out = Vec::new();
    for e in sorted_entries(&root.join("sys/bus/pci/devices")) {
        let p = e.path();
        let modalias = read_trim(&p.join("modalias"));
        let driver = link_name(&p.join("driver"));
        let module = link_name(&p.join("driver/module"));
        let candidates = if driver.is_empty() && !modalias.is_empty() { aliases.matches(&modalias) } else { Vec::new() };
        out.push(Device {
            bus: "pci",
            slot: e.file_name().to_string_lossy().to_string(),
            class: hex(&read_trim(&p.join("class"))),
            vendor: hex(&read_trim(&p.join("vendor"))),
            device: hex(&read_trim(&p.join("device"))),
            driver,
            module,
            modalias,
            candidates,
            name: String::new(),
        });
    }
    out
}

pub fn usb(root: &Path, aliases: &Aliases) -> Vec<Device> {
    let mut out = Vec::new();
    for e in sorted_entries(&root.join("sys/bus/usb/devices")) {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.contains(':') {
            continue;
        }
        let p = e.path();
        let modalias = read_trim(&p.join("modalias"));
        if modalias.is_empty() {
            continue;
        }
        let driver = link_name(&p.join("driver"));
        let module = link_name(&p.join("driver/module"));
        let parent = p.parent().map(|x| x.join(name.split(':').next().unwrap_or(""))).unwrap_or_default();
        let candidates = if driver.is_empty() { aliases.matches(&modalias) } else { Vec::new() };
        out.push(Device {
            bus: "usb",
            slot: name.clone(),
            class: hex(&read_trim(&p.join("bInterfaceClass"))),
            vendor: hex(&read_trim(&parent.join("idVendor"))),
            device: hex(&read_trim(&parent.join("idProduct"))),
            driver,
            module,
            modalias,
            candidates,
            name: read_trim(&parent.join("product")),
        });
    }
    out
}

pub fn ids_names(path: &Path, wanted: &[(u32, u32)]) -> BTreeMap<(u32, u32), String> {
    let mut out = BTreeMap::new();
    if wanted.is_empty() {
        return out;
    }
    let Ok(text) = fs::read(path) else { return out };
    let text = String::from_utf8_lossy(&text);
    let mut vendor: Option<(u32, String)> = None;
    for l in text.lines() {
        if l.starts_with('#') || l.is_empty() {
            continue;
        }
        if l.starts_with("C ") {
            break;
        }
        if !l.starts_with('\t') {
            let (id, name) = l.split_at(l.find(char::is_whitespace).unwrap_or(l.len()));
            vendor = u32::from_str_radix(id, 16).ok().map(|v| (v, name.trim().to_string()));
            if let Some((v, n)) = &vendor {
                for (wv, wd) in wanted {
                    if wv == v {
                        out.entry((*wv, *wd)).or_insert_with(|| n.clone());
                    }
                }
            }
            continue;
        }
        if l.starts_with("\t\t") {
            continue;
        }
        let Some((v, vname)) = &vendor else { continue };
        let t = &l[1..];
        let (id, name) = t.split_at(t.find(char::is_whitespace).unwrap_or(t.len()));
        let Ok(d) = u32::from_str_radix(id, 16) else { continue };
        if wanted.contains(&(*v, d)) {
            out.insert((*v, d), format!("{} {}", vname, name.trim()));
        }
    }
    out
}
