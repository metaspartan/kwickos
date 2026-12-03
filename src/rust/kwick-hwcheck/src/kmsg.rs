#[derive(Debug, Clone, PartialEq)]
pub struct FwFailure {
    pub file: String,
    pub driver: String,
    pub device: String,
    pub error: i32,
}

pub fn strip_prefix(line: &str) -> &str {
    let mut l = line.trim_start();
    if l.starts_with('<') {
        if let Some(i) = l.find('>') {
            if l[1..i].chars().all(|c| c.is_ascii_digit()) {
                l = &l[i + 1..];
            }
        }
    }
    let l = l.trim_start();
    if l.starts_with('[') {
        if let Some(i) = l.find(']') {
            if l[1..i].trim().chars().all(|c| c.is_ascii_digit() || c == '.') {
                return l[i + 1..].trim_start();
            }
        }
    }
    if let Some(i) = l.find(" kernel: ") {
        return strip_prefix(&l[i + 9..]);
    }
    l
}

fn source(line: &str) -> (String, String) {
    let Some(i) = line.find(": ") else { return (String::new(), String::new()) };
    let head = &line[..i];
    if head == "Bluetooth" {
        let rest = &line[i + 2..];
        let dev = rest.split(':').next().unwrap_or("").trim();
        return ("bluetooth".into(), dev.into());
    }
    let mut parts = head.splitn(2, ' ');
    let driver = parts.next().unwrap_or("").to_string();
    let device = parts.next().unwrap_or("").trim().to_string();
    if driver.contains(['[', '(']) {
        return (String::new(), String::new());
    }
    (driver, device)
}

fn token(s: &str) -> String {
    let s = s.trim_start().trim_start_matches(['"', '\'']);
    let end = s.find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '(' || c == ')').unwrap_or(s.len());
    s[..end].trim_end_matches([':', ',', '.']).to_string()
}

fn errno(s: &str) -> i32 {
    let t: String = s.trim_start().trim_start_matches('(').chars().take_while(|c| *c == '-' || c.is_ascii_digit()).collect();
    t.parse().unwrap_or(-2)
}

fn plausible(f: &str) -> bool {
    !f.is_empty() && f.len() < 200 && (f.contains('/') || f.contains('.') || f.starts_with("iwlwifi-")) && !f.contains("..") && !f.starts_with('/')
}

pub fn parse_line(raw: &str) -> Option<FwFailure> {
    let line = strip_prefix(raw);
    let (mut driver, mut device) = source(line);
    let mut hit = |file: String, error: i32| -> Option<FwFailure> {
        if !plausible(&file) {
            return None;
        }
        Some(FwFailure { file, driver: std::mem::take(&mut driver), device: std::mem::take(&mut device), error })
    };
    if let Some(i) = line.find("Direct firmware load for ") {
        let rest = &line[i + 25..];
        let file = token(rest);
        let error = rest.find("error ").map(|j| errno(&rest[j + 6..])).unwrap_or(-2);
        return hit(file, error);
    }
    if let Some(i) = line.find("firmware: failed to load ") {
        let rest = &line[i + 25..];
        let file = token(rest);
        let error = rest.find('(').map(|j| errno(&rest[j..])).unwrap_or(-2);
        return hit(file, error);
    }
    if let Some(i) = line.find("Failed to request file: ") {
        let rest = &line[i + 24..];
        let file = token(rest);
        let error = rest.find('(').map(|j| errno(&rest[j..])).unwrap_or(-2);
        return hit(file, error);
    }
    if let Some(i) = line.find("unable to load firmware patch ") {
        let rest = &line[i + 30..];
        let error = rest.find('(').map(|j| errno(&rest[j..])).unwrap_or(-2);
        return hit(token(rest), error);
    }
    if let Some(i) = line.find("maximum version supported: ") {
        let base = token(&line[i + 27..]);
        if base.starts_with("iwlwifi-") {
            return hit(format!("{}.ucode", base), -2);
        }
        return None;
    }
    if let Some(i) = line.find("firmware file ") {
        let rest = &line[i + 14..];
        let file = token(rest);
        if rest.contains("not found") || rest.contains("(-") || line.contains("Failed") || line.contains("failed") {
            let error = rest.find("(-").map(|j| errno(&rest[j..])).unwrap_or(-2);
            return hit(file, error);
        }
        return None;
    }
    if line.contains("fetch failed") || line.contains("failed to fetch") {
        if let Some(i) = line.find(" firmware ") {
            let file = token(&line[i + 10..]);
            let error = line.find("error ").map(|j| errno(&line[j + 6..])).unwrap_or(-2);
            return hit(file, error);
        }
    }
    None
}

pub fn parse(log: &str) -> Vec<FwFailure> {
    let mut out: Vec<FwFailure> = Vec::new();
    for raw in log.lines() {
        if let Some(f) = parse_line(raw) {
            if let Some(prev) = out.iter_mut().find(|p| p.file == f.file) {
                if prev.driver.is_empty() || prev.driver == "bluetooth" && !f.driver.is_empty() && f.driver != "bluetooth" {
                    prev.driver = f.driver;
                    prev.device = f.device;
                }
                continue;
            }
            out.push(f);
        }
    }
    out
}

pub fn wanted(raw: &str) -> bool {
    let l = strip_prefix(raw);
    parse_line(raw).is_some()
        || l.contains("microcode")
        || l.contains("no suitable firmware found")
        || l.contains("Secure boot")
        || l.contains("Kernel is locked down")
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EarlyUcode {
    pub early: bool,
    pub revision: Option<u32>,
}

pub fn microcode(log: &str) -> EarlyUcode {
    let mut r = EarlyUcode::default();
    for raw in log.lines() {
        let l = strip_prefix(raw);
        let Some(i) = l.find("microcode: ") else { continue };
        let m = &l[i + 11..];
        if m.contains("updated early") || m.contains("Updated early") {
            r.early = true;
        }
        for key in ["Current revision: ", "revision=", "patch_level=", "to revision 0x", "revision: 0x"] {
            if let Some(j) = m.rfind(key) {
                let v = m[j + key.len()..].trim_start_matches("0x");
                let hex: String = v.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                if let Ok(n) = u32::from_str_radix(&hex, 16) {
                    r.revision = Some(n);
                }
            }
        }
    }
    r
}
