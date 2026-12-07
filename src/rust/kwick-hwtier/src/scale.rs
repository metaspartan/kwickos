use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub name: String,
    pub px: (u32, u32),
    pub mm: (u32, u32),
    pub dpi: f64,
    pub internal: bool,
    pub scale: f64,
}

fn edid_cm(edid: &[u8]) -> (u32, u32) {
    if edid.len() < 128 || edid[0..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return (0, 0);
    }
    (edid[21] as u32 * 10, edid[22] as u32 * 10)
}

pub fn edid_mode(edid: &[u8]) -> Option<((u32, u32), (u32, u32))> {
    if edid.len() < 128 || edid[0..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return None;
    }
    let cm = (edid[21] as u32 * 10, edid[22] as u32 * 10);
    for off in [54, 72, 90, 108] {
        let d = &edid[off..off + 18];
        let clock = u16::from_le_bytes([d[0], d[1]]);
        if clock == 0 {
            continue;
        }
        let w = d[2] as u32 | ((d[4] as u32 & 0xF0) << 4);
        let h = d[5] as u32 | ((d[7] as u32 & 0xF0) << 4);
        if w == 0 || h == 0 {
            continue;
        }
        let mut mm = (d[12] as u32 | ((d[14] as u32 & 0xF0) << 4), d[13] as u32 | ((d[14] as u32 & 0x0F) << 8));
        if mm.0 == 0 || mm.1 == 0 {
            mm = cm;
        }
        return Some(((w, h), mm));
    }
    None
}

pub fn quarter_round(x: f64) -> f64 {
    (x * 4.0).round() / 4.0
}

pub fn quarter_floor(x: f64) -> f64 {
    (x * 4.0 + 1e-9).floor() / 4.0
}

pub fn recommend(px: (u32, u32), mm: (u32, u32), internal: bool) -> (f64, f64) {
    let (pw, ph) = (px.0 as f64, px.1 as f64);
    let (mw, mh) = (mm.0 as f64, mm.1 as f64);
    if pw < 1.0 || ph < 1.0 || mw < 40.0 || mh < 25.0 {
        return (1.0, 0.0);
    }
    let diag_in = (mw * mw + mh * mh).sqrt() / 25.4;
    let dpi = (pw * pw + ph * ph).sqrt() / diag_in;
    let px_ratio = pw.max(ph) / pw.min(ph);
    let mm_ratio = mw.max(mh) / mw.min(mh);
    if (px_ratio - mm_ratio).abs() / px_ratio > 0.2 || diag_in > 100.0 || (!internal && diag_in < 10.0) {
        return (1.0, dpi);
    }
    let target = if internal && diag_in < 9.0 {
        155.0
    } else if internal {
        125.0
    } else {
        96.0
    };
    let want = quarter_round(dpi / target).clamp(1.0, 3.0);
    let long = pw.max(ph);
    let short = pw.min(ph);
    let fit = quarter_floor((long / 960.0).min(short / 576.0)).max(1.0);
    (want.min(fit), dpi)
}

pub fn fmt(s: f64) -> String {
    let t = format!("{:.2}", s);
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn first_mode(dir: &Path) -> Option<(u32, u32)> {
    let m = fs::read_to_string(dir.join("modes")).ok()?;
    let line = m.lines().next()?;
    let (w, h) = line.split_once('x')?;
    let h: String = h.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((w.parse().ok()?, h.parse().ok()?))
}

pub fn outputs(root: &Path) -> Vec<Output> {
    let mut out = Vec::new();
    let Ok(dir) = fs::read_dir(root.join("sys/class/drm")) else { return out };
    let mut entries: Vec<_> = dir.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let full = e.file_name().to_string_lossy().to_string();
        let Some((card, conn)) = full.split_once('-') else { continue };
        if !card.starts_with("card") {
            continue;
        }
        let p = e.path();
        if fs::read_to_string(p.join("status")).map(|s| s.trim() != "connected").unwrap_or(true) {
            continue;
        }
        let edid = fs::read(p.join("edid")).unwrap_or_default();
        let from_edid = edid_mode(&edid);
        let from_modes = first_mode(&p);
        let (px, mm) = match (from_modes, from_edid) {
            (Some(px), Some((_, mm))) => (px, mm),
            (Some(px), None) => (px, edid_cm(&edid)),
            (None, Some(v)) => v,
            (None, None) => continue,
        };
        let internal = ["eDP", "LVDS", "DSI"].iter().any(|k| conn.starts_with(k));
        let (scale, dpi) = recommend(px, mm, internal);
        out.push(Output { name: conn.to_string(), px, mm, dpi, internal, scale });
    }
    out
}
