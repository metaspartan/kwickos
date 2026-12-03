use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::collections::HashMap;
use std::io::{self, Write};

pub const MAX_PAGE: f64 = 14400.0;
const SOF_MARKERS: [u8; 13] = [0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF];
const EMBEDDABLE_SOF: [u8; 3] = [0xC0, 0xC1, 0xC2];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct JpegInfo {
    pub orientation: u16,
    pub dpi: f64,
    pub adobe: Option<u8>,
    pub marker: Option<u8>,
    pub precision: u8,
    pub width: u32,
    pub height: u32,
    pub components: u8,
    pub icc: Option<Vec<u8>>,
}

fn u16_at(d: &[u8], i: usize, big: bool) -> u16 {
    if big { u16::from_be_bytes([d[i], d[i + 1]]) } else { u16::from_le_bytes([d[i], d[i + 1]]) }
}

fn u32_at(d: &[u8], i: usize, big: bool) -> u32 {
    let b = [d[i], d[i + 1], d[i + 2], d[i + 3]];
    if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }
}

pub fn exif_orientation(tiff: &[u8]) -> u16 {
    if tiff.len() < 8 {
        return 1;
    }
    let big = match &tiff[..4] {
        b"II*\x00" => false,
        b"MM\x00*" => true,
        _ => return 1,
    };
    let off = u32_at(tiff, 4, big) as usize;
    if off.saturating_add(2) > tiff.len() {
        return 1;
    }
    let count = u16_at(tiff, off, big) as usize;
    for i in 0..count {
        let p = off + 2 + i * 12;
        if p + 12 > tiff.len() {
            break;
        }
        let tag = u16_at(tiff, p, big);
        let typ = u16_at(tiff, p + 2, big);
        if tag == 0x0112 && typ == 3 {
            let v = u16_at(tiff, p + 8, big);
            return if (1..=8).contains(&v) { v } else { 1 };
        }
    }
    1
}

pub fn jpeg_info(data: &[u8]) -> Option<JpegInfo> {
    if data.len() < 4 || &data[..2] != b"\xff\xd8" {
        return None;
    }
    let mut info = JpegInfo { orientation: 1, dpi: 72.0, ..Default::default() };
    let mut icc: HashMap<u8, Vec<u8>> = HashMap::new();
    let n = data.len();
    let mut i = 2;
    while i + 4 <= n {
        if data[i] != 0xFF {
            return None;
        }
        let m = data[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0x01 || m == 0xD8 || (0xD0..=0xD7).contains(&m) {
            i += 2;
            continue;
        }
        if m == 0xD9 {
            break;
        }
        let length = u16_at(data, i + 2, true) as usize;
        if length < 2 || i + 2 + length > n {
            return None;
        }
        let seg = &data[i + 4..i + 2 + length];
        if SOF_MARKERS.contains(&m) {
            if seg.len() < 6 {
                return None;
            }
            info.marker = Some(m);
            info.precision = seg[0];
            info.height = u16_at(seg, 1, true) as u32;
            info.width = u16_at(seg, 3, true) as u32;
            info.components = seg[5];
        } else if m == 0xE0 && seg.starts_with(b"JFIF\x00") && seg.len() >= 12 {
            let units = seg[7];
            let xd = u16_at(seg, 8, true) as f64;
            if units == 1 && (72.0..=2400.0).contains(&xd) {
                info.dpi = xd;
            } else if units == 2 && (72.0..=2400.0).contains(&(xd * 2.54)) {
                info.dpi = xd * 2.54;
            }
        } else if m == 0xE1 && seg.starts_with(b"Exif\x00\x00") {
            info.orientation = exif_orientation(&seg[6..]);
        } else if m == 0xE2 && seg.starts_with(b"ICC_PROFILE\x00") && seg.len() >= 14 {
            icc.insert(seg[12], seg[14..].to_vec());
        } else if m == 0xEE && seg.starts_with(b"Adobe") && seg.len() >= 12 {
            info.adobe = Some(seg[11]);
        } else if m == 0xDA {
            break;
        }
        i += 2 + length;
    }
    info.marker?;
    let mut keys: Vec<&u8> = icc.keys().collect();
    keys.sort();
    let profile: Vec<u8> = keys.iter().flat_map(|k| icc[*k].iter().copied()).collect();
    info.icc = if profile.len() >= 128 { Some(profile) } else { None };
    Some(info)
}

pub fn icc_matches(profile: Option<&[u8]>, components: u8) -> bool {
    let Some(p) = profile else { return false };
    if p.len() < 128 {
        return false;
    }
    match components {
        1 => &p[16..20] == b"GRAY",
        3 => &p[16..20] == b"RGB ",
        _ => false,
    }
}

pub fn jpeg_embeddable(info: Option<&JpegInfo>) -> bool {
    let Some(i) = info else { return false };
    i.marker.is_some_and(|m| EMBEDDABLE_SOF.contains(&m)) && i.precision == 8 && (i.components == 1 || i.components == 3) && i.orientation == 1 && i.width > 0 && i.height > 0
}

pub fn pdf_num(x: f64) -> Vec<u8> {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    (if s.is_empty() { "0" } else { s }).as_bytes().to_vec()
}

pub fn page_size(width: f64, height: f64, dpi: f64) -> (f64, f64) {
    let dpi = if dpi != 0.0 && dpi > 0.0 { dpi } else { 72.0 };
    let pw = width * 72.0 / dpi;
    let ph = height * 72.0 / dpi;
    let scale = 1.0f64.min(MAX_PAGE / pw.max(ph).max(1.0));
    (pw * scale, ph * scale)
}

pub fn pdf_string(text: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in text.chars() {
        let b = if (c as u32) < 256 { c as u32 as u8 } else { b'?' };
        if b == b'\\' || b == b'(' || b == b')' {
            out.push(b'\\');
        }
        out.push(b);
    }
    out.push(b')');
    out
}

#[derive(Debug)]
pub enum PdfError {
    Io(io::Error),
    Value(String),
}

impl From<io::Error> for PdfError {
    fn from(e: io::Error) -> Self {
        PdfError::Io(e)
    }
}

pub struct PdfWriter<'a> {
    fh: &'a mut dyn Write,
    pos: u64,
    offsets: HashMap<u32, u64>,
    kids: Vec<u32>,
    next: u32,
    profiles: HashMap<Vec<u8>, u32>,
}

fn creation_date() -> String {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        let mut buf = [0u8; 32];
        let fmt = c"D:%Y%m%d%H%M%S";
        let n = libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), fmt.as_ptr(), &tm);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

impl<'a> PdfWriter<'a> {
    pub fn new(fh: &'a mut dyn Write) -> Result<PdfWriter<'a>, PdfError> {
        let mut w = PdfWriter { fh, pos: 0, offsets: HashMap::new(), kids: Vec::new(), next: 4, profiles: HashMap::new() };
        w.put(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")?;
        Ok(w)
    }

    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.fh.write_all(b)?;
        self.pos += b.len() as u64;
        Ok(())
    }

    fn alloc(&mut self) -> u32 {
        let n = self.next;
        self.next += 1;
        n
    }

    fn obj(&mut self, n: u32, body: &[u8], stream: Option<&[u8]>) -> io::Result<()> {
        self.offsets.insert(n, self.pos);
        self.put(format!("{n} 0 obj\n").as_bytes())?;
        self.put(body)?;
        if let Some(s) = stream {
            self.put(b"\nstream\n")?;
            self.put(s)?;
            self.put(b"\nendstream")?;
        }
        self.put(b"\nendobj\n")
    }

    fn colorspace(&mut self, components: u8, icc: Option<&[u8]>) -> io::Result<Vec<u8>> {
        let base: &[u8] = if components == 1 { b"/DeviceGray" } else { b"/DeviceRGB" };
        if !icc_matches(icc, components) {
            return Ok(base.to_vec());
        }
        let icc = icc.unwrap_or_default();
        let n = match self.profiles.get(icc) {
            Some(n) => *n,
            None => {
                let n = self.alloc();
                self.profiles.insert(icc.to_vec(), n);
                let mut body = format!("<< /N {components} /Alternate ").into_bytes();
                body.extend_from_slice(base);
                body.extend_from_slice(format!(" /Length {} >>", icc.len()).as_bytes());
                self.obj(n, &body, Some(icc))?;
                n
            }
        };
        Ok(format!("[/ICCBased {n} 0 R]").into_bytes())
    }

    pub fn add_image(&mut self, width: u32, height: u32, data: &[u8], filt: &str, components: u8, icc: Option<&[u8]>, dpi: f64) -> Result<(), PdfError> {
        if width == 0 || height == 0 {
            return Err(PdfError::Value("bad image size".to_string()));
        }
        let cs = self.colorspace(components, icc)?;
        let img = self.alloc();
        let mut body = format!("<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace ").into_bytes();
        body.extend_from_slice(&cs);
        body.extend_from_slice(format!(" /BitsPerComponent 8 /Filter /{} /Length {} >>", filt, data.len()).as_bytes());
        self.obj(img, &body, Some(data))?;
        let (pw, ph) = page_size(width as f64, height as f64, dpi);
        let mut content = b"q ".to_vec();
        content.extend(pdf_num(pw));
        content.extend_from_slice(b" 0 0 ");
        content.extend(pdf_num(ph));
        content.extend_from_slice(b" 0 0 cm /Im0 Do Q");
        let c = self.alloc();
        self.obj(c, format!("<< /Length {} >>", content.len()).as_bytes(), Some(&content))?;
        let p = self.alloc();
        let mut page = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ".to_vec();
        page.extend(pdf_num(pw));
        page.push(b' ');
        page.extend(pdf_num(ph));
        page.extend_from_slice(format!("] /Resources << /XObject << /Im0 {img} 0 R >> /ProcSet [/PDF /ImageB /ImageC] >> /Contents {c} 0 R >>").as_bytes());
        self.obj(p, &page, None)?;
        self.kids.push(p);
        Ok(())
    }

    pub fn add_jpeg(&mut self, data: &[u8], info: &JpegInfo) -> Result<(), PdfError> {
        self.add_image(info.width, info.height, data, "DCTDecode", info.components, info.icc.as_deref(), info.dpi)
    }

    pub fn add_rgb(&mut self, width: u32, height: u32, raw: &[u8], icc: Option<&[u8]>, dpi: f64) -> Result<(), PdfError> {
        let want = width as u64 * height as u64 * 3;
        if raw.len() as u64 != want {
            return Err(PdfError::Value(format!("raw image is {} bytes, expected {}", raw.len(), want)));
        }
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::new(6));
        enc.write_all(raw)?;
        let packed = enc.finish()?;
        self.add_image(width, height, &packed, "FlateDecode", 3, icc, dpi)
    }

    pub fn close(&mut self, title: Option<&str>) -> Result<(), PdfError> {
        if self.kids.is_empty() {
            return Err(PdfError::Value("no pages".to_string()));
        }
        self.obj(1, b"<< /Type /Catalog /Pages 2 0 R >>", None)?;
        let kids: Vec<String> = self.kids.iter().map(|k| format!("{k} 0 R")).collect();
        self.obj(2, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), self.kids.len()).as_bytes(), None)?;
        let mut info = b"<< /Producer (KwickOS Files) /CreationDate ".to_vec();
        info.extend(pdf_string(&creation_date()));
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            info.extend_from_slice(b" /Title ");
            info.extend(pdf_string(t));
        }
        info.extend_from_slice(b" >>");
        self.obj(3, &info, None)?;
        let xref = self.pos;
        self.put(format!("xref\n0 {}\n0000000000 65535 f \n", self.next).as_bytes())?;
        for n in 1..self.next {
            let off = self.offsets.get(&n).copied().unwrap_or(0);
            self.put(format!("{off:010} 00000 n \n").as_bytes())?;
        }
        self.put(format!("trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{}\n%%EOF\n", self.next, xref).as_bytes())?;
        Ok(())
    }
}
