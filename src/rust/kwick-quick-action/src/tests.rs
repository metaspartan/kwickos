use crate::pdf::*;
use crate::text::*;
use crate::*;
use std::ffi::OsString;
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};

fn o(v: &[&str]) -> Vec<OsString> {
    v.iter().map(OsString::from).collect()
}

fn s(v: &[OsString]) -> Vec<String> {
    v.iter().map(|x| x.to_string_lossy().into_owned()).collect()
}

fn tmp() -> std::path::PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("kwick-qa-unit-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = vec![0xFF, marker];
    v.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    v.extend_from_slice(payload);
    v
}

fn sof(marker: u8, width: u16, height: u16, components: u8, precision: u8) -> Vec<u8> {
    let mut p = vec![precision];
    p.extend_from_slice(&height.to_be_bytes());
    p.extend_from_slice(&width.to_be_bytes());
    p.push(components);
    for i in 0..components {
        p.extend_from_slice(&[i + 1, 0x11, 0]);
    }
    segment(marker, &p)
}

fn sof0() -> Vec<u8> {
    sof(0xC0, 4, 2, 3, 8)
}

fn exif(orientation: u16, big: bool) -> Vec<u8> {
    let w16 = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let w32 = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let mut t: Vec<u8> = if big { b"MM\x00*".to_vec() } else { b"II*\x00".to_vec() };
    t.extend_from_slice(&w32(8));
    t.extend_from_slice(&w16(2));
    t.extend_from_slice(&w16(0x010F));
    t.extend_from_slice(&w16(2));
    t.extend_from_slice(&w32(4));
    t.extend_from_slice(b"Cam\x00");
    t.extend_from_slice(&w16(0x0112));
    t.extend_from_slice(&w16(3));
    t.extend_from_slice(&w32(1));
    t.extend_from_slice(&w16(orientation));
    t.extend_from_slice(&w16(0));
    t.extend_from_slice(&w32(0));
    let mut p = b"Exif\x00\x00".to_vec();
    p.extend(t);
    segment(0xE1, &p)
}

fn icc_profile(space: &[u8; 4]) -> Vec<u8> {
    let mut b = vec![0u8; 132];
    b[0..4].copy_from_slice(&132u32.to_be_bytes());
    b[4..8].copy_from_slice(b"none");
    b[8..12].copy_from_slice(&0x02100000u32.to_be_bytes());
    b[12..16].copy_from_slice(b"mntr");
    b[16..20].copy_from_slice(space);
    b[20..24].copy_from_slice(b"XYZ ");
    b[36..40].copy_from_slice(b"acsp");
    b
}

fn icc_segments(profile: &[u8], parts: usize) -> Vec<u8> {
    let size = profile.len().div_ceil(parts);
    let chunks: Vec<&[u8]> = profile.chunks(size).collect();
    let mut out = Vec::new();
    for (i, c) in chunks.iter().enumerate() {
        let mut p = b"ICC_PROFILE\x00".to_vec();
        p.push((i + 1) as u8);
        p.push(chunks.len() as u8);
        p.extend_from_slice(c);
        out.extend(segment(0xE2, &p));
    }
    out
}

fn jfif(units: u8, density: u16) -> Vec<u8> {
    let mut p = b"JFIF\x00\x01\x02".to_vec();
    p.push(units);
    p.extend_from_slice(&density.to_be_bytes());
    p.extend_from_slice(&density.to_be_bytes());
    p.extend_from_slice(b"\x00\x00");
    segment(0xE0, &p)
}

fn jpeg(segs: &[Vec<u8>]) -> Vec<u8> {
    let mut v = b"\xff\xd8".to_vec();
    for s in segs {
        v.extend_from_slice(s);
    }
    v.extend(segment(0xDA, b"\x01\x01\x00\x00\x3f\x00"));
    v.extend_from_slice(b"\x00\x11\x22\xff\xd9");
    v
}

#[test]
fn natural_order_like_finder() {
    let names = o(&["page 10.png", "Page 2.png", "page 1.png", "page 1a.png", "b.pdf", "a10.jpg", "a9.jpg", "A1.jpg"]);
    assert_eq!(s(&natural_sorted(&names)), vec!["A1.jpg", "a9.jpg", "a10.jpg", "b.pdf", "page 1.png", "page 1a.png", "Page 2.png", "page 10.png"]);
    let paths = o(&["/x/z/scan 3.jpg", "/x/a/scan 12.jpg", "/x/scan 1.pdf"]);
    assert_eq!(s(&natural_sorted(&paths)), vec!["/x/scan 1.pdf", "/x/z/scan 3.jpg", "/x/a/scan 12.jpg"]);
    assert_eq!(s(&natural_sorted(&o(&["x٣.png", "x10.png", "x2.png", "Straße 2", "STRASSE 1"]))), vec!["STRASSE 1", "Straße 2", "x2.png", "x٣.png", "x10.png"]);
}

#[test]
fn copy_name_sequence() {
    assert_eq!(copy_names("Photo", ".jpg").take(4).collect::<Vec<_>>(), vec!["Photo.jpg", "Photo copy.jpg", "Photo copy 2.jpg", "Photo copy 3.jpg"]);
    assert_eq!(copy_names(".hidden", "").take(2).collect::<Vec<_>>(), vec![".hidden", ".hidden copy"]);
}

#[test]
fn splitting_names() {
    assert_eq!(splitext(b"a/b.tar.gz"), (&b"a/b.tar"[..], &b".gz"[..]));
    assert_eq!(splitext(b".hidden"), (&b".hidden"[..], &b""[..]));
    assert_eq!(splitext(b"..x"), (&b"..x"[..], &b""[..]));
    assert_eq!(splitext(b"a.b/c"), (&b"a.b/c"[..], &b""[..]));
    assert_eq!(normpath(b"/a/./b/../c//d/"), b"/a/c/d".to_vec());
    assert_eq!(normpath(b"/../x"), b"/x".to_vec());
    assert_eq!(guess_type("a.PNG").as_deref(), Some("image/png"));
    assert_eq!(guess_type("notes.txt").as_deref(), Some("text/plain"));
    assert_eq!(guess_type("noext"), None);
    assert_eq!(guess_type("x.pdf").as_deref(), Some("application/pdf"));
    assert_eq!(guess_type("logo.svgz").as_deref(), Some("image/svg+xml"));
    assert_eq!(guess_type("a.jpg.gz").as_deref(), Some("image/jpeg"));
    assert_eq!(guess_type("http://h/x.mp4?y=1.txt").as_deref(), Some("video/mp4"));
}

#[test]
fn usage_errors() {
    for argv in [
        vec![],
        vec!["explode", "a.png"],
        vec!["convert"],
        vec!["convert", "--"],
        vec!["convert", "--bogus", "a.png"],
        vec!["convert", "--format"],
        vec!["convert", "--format", "gif", "a.png"],
        vec!["convert", "--size", "huge", "a"],
        vec!["rotate-left", "--format", "png", "a.png"],
        vec!["encode", "--quality", "4k", "a.mp4"],
        vec!["convert-audio", "--format", "flac", "a.wav"],
        vec!["convert", "-x.png"],
    ] {
        assert!(matches!(parse_args(&o(&argv)), Err(Err::Usage(_))), "{argv:?}");
    }
}

#[test]
fn flags_and_files() {
    let (sp, opts, files) = parse_args(&o(&["convert", "--format=JPG", "--size", "1280", "--strip-metadata", "a b.png", "--", "-dash.png", "--format"])).unwrap();
    assert_eq!(sp.name, "convert");
    let kv = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(opts, kv(&[("format", "jpeg"), ("size", "medium"), ("metadata", "strip")]));
    assert_eq!(s(&files), vec!["a b.png", "-dash.png", "--format"]);
    assert_eq!(parse_args(&o(&["encode", "--quality", "720", "x.mov"])).unwrap().1, kv(&[("quality", "720p")]));
    assert_eq!(parse_args(&o(&["convert-audio", "--format", "MP3", "x.wav"])).unwrap().1, kv(&[("audio", "mp3")]));
    assert_eq!(parse_args(&o(&["convert", "--format", "heif", "--size", "Actual-Size", "x"])).unwrap().1, kv(&[("format", "heic"), ("size", "actual")]));
    assert_eq!(s(&parse_args(&o(&["rotate-left", "./-x.png", "été 写真.png"])).unwrap().2), vec!["./-x.png", "été 写真.png"]);
    match parse_args(&o(&["convert", "--size", "huge", "--format", "gif", "a"])) {
        Err(Err::Usage(m)) => assert_eq!(m, "bad value for --size: huge (choose small, medium, large, actual)"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn checking_files() {
    let d = tmp();
    let mut good = Vec::new();
    for name in ["a b.png", "-x.jpg", "été 写真.png", "noext"] {
        let p = d.join(name);
        std::fs::write(&p, "").unwrap();
        good.push(p.into_os_string());
    }
    std::fs::write(d.join("notes.txt"), "").unwrap();
    std::fs::create_dir(d.join("folder.png")).unwrap();
    let mut all = good.clone();
    all.extend([d.join("notes.txt").into_os_string(), d.join("folder.png").into_os_string(), d.join("gone.png").into_os_string()]);
    let (ok, bad) = check_files(&all, "image");
    assert_eq!(ok, good);
    let bad: std::collections::HashMap<String, String> = bad.into_iter().collect();
    assert_eq!(bad["notes.txt"], "Not an image");
    assert_eq!(bad["folder.png"], "Not a regular file");
    assert_eq!(bad["gone.png"], "No such file");
    let (_, bad) = check_files(&[d.join("a b.png").into_os_string(), d.join("x.pdf").into_os_string()], "document");
    assert_eq!(bad.len(), 1);
    let fifo = d.join("pipe.png");
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    unsafe {
        libc::mkfifo(c.as_ptr(), 0o600);
    }
    assert_eq!(check_files(&[fifo.into_os_string()], "image"), (vec![], vec![("pipe.png".to_string(), "Not a regular file".to_string())]));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn writable_formats_parsing() {
    let im7 = "   Format  Module    Mode  Description\n-----------------------------\n     HEIC  HEIC      r--   High Efficiency Image Format (1.17.6)\n     JPEG* JPEG      rw-   Joint Photographic Experts Group JFIF format\n      PNG* PNG       rw-   Portable Network Graphics\n     WEBP* WEBP      rw+   WebP Image Format\n";
    let im6 = "     HEIC* HEIC      rw+   Apple High efficiency Image Format\n      JPEG* JPEG      rw-   Joint\n";
    for (table, want, avail) in [(im7, vec!["JPEG", "PNG", "WEBP"], vec!["jpeg", "png", "webp"]), (im6, vec!["HEIC", "JPEG"], vec!["jpeg", "heic"])] {
        let found: std::collections::HashSet<String> = splitlines(table).iter().filter_map(|l| parse_format_line(l)).collect();
        assert_eq!(found, want.iter().map(|s| s.to_string()).collect());
        assert_eq!(available_from(&found), avail);
    }
    assert_eq!(parse_format_line("      PNG* rw-  desc").as_deref(), Some("PNG"));
    assert_eq!(available_from(&Default::default()), vec!["jpeg", "png"]);
}

#[test]
fn resolution() {
    assert_eq!(parse_resolution(&["300", "300", "PixelsPerInch"]), 300.0);
    assert!((parse_resolution(&["118.11", "118.11", "PixelsPerCentimeter"]) - 300.0).abs() < 0.05);
    assert_eq!(parse_resolution(&["0", "0", "Undefined"]), 72.0);
    assert_eq!(parse_resolution(&["1", "1", "PixelsPerInch"]), 72.0);
    assert_eq!(parse_resolution(&[]), 72.0);
}

#[test]
fn error_lines() {
    assert_eq!(first_line(b"magick: improper image header `/run/user/1000/kwick-qa-abc123/in0.png' @ error/png.c/ReadPNGImage/4092.\n"), "improper image header");
    assert_eq!(first_line(b"\n\n  ffmpeg: boom \x1b[31m\n"), "boom ?[31m");
    assert_eq!(first_line(b"convert-im6.q16: unable to open image '/tmp/kwick-qa-x/in3.jpg': No such file\n"), "unable to open image: No such file");
    assert_eq!(first_line(b""), "");
}

#[test]
fn baseline_and_progressive() {
    for marker in [0xC0, 0xC1, 0xC2] {
        let info = jpeg_info(&jpeg(&[jfif(1, 72), sof(marker, 640, 480, 3, 8)])).unwrap();
        assert_eq!((info.width, info.height, info.components), (640, 480, 3));
        assert!(jpeg_embeddable(Some(&info)));
    }
    let info = jpeg_info(&jpeg(&[sof(0xC0, 7, 9, 1, 8)])).unwrap();
    assert_eq!(info.components, 1);
    assert!(jpeg_embeddable(Some(&info)));
}

#[test]
fn not_embeddable() {
    for data in [
        jpeg(&[sof(0xC0, 8, 8, 4, 8)]),
        jpeg(&[sof(0xC3, 8, 8, 3, 8)]),
        jpeg(&[sof(0xC9, 8, 8, 3, 8)]),
        jpeg(&[sof(0xC0, 8, 8, 3, 12)]),
        jpeg(&[sof(0xC0, 8, 0, 3, 8)]),
        jpeg(&[exif(6, false), sof(0xC0, 8, 8, 3, 8)]),
        jpeg(&[exif(8, true), sof(0xC2, 8, 8, 3, 8)]),
    ] {
        assert!(!jpeg_embeddable(jpeg_info(&data).as_ref()));
    }
}

#[test]
fn exif_orientation_both_byte_orders() {
    assert_eq!(jpeg_info(&jpeg(&[exif(6, false), sof0()])).unwrap().orientation, 6);
    assert_eq!(jpeg_info(&jpeg(&[exif(3, true), sof0()])).unwrap().orientation, 3);
    assert_eq!(jpeg_info(&jpeg(&[exif(1, false), sof0()])).unwrap().orientation, 1);
    assert_eq!(exif_orientation(b"II*\x00\xff\xff\xff\xff"), 1);
    assert_eq!(exif_orientation(b"junk"), 1);
}

#[test]
fn icc_and_density() {
    let prof = icc_profile(b"RGB ");
    let info = jpeg_info(&jpeg(&[jfif(1, 300), icc_segments(&prof, 3), sof0()])).unwrap();
    assert_eq!(info.icc.as_deref(), Some(&prof[..]));
    assert_eq!(info.dpi, 300.0);
    assert!(icc_matches(info.icc.as_deref(), 3));
    assert!(!icc_matches(info.icc.as_deref(), 1));
    assert!(!icc_matches(Some(&icc_profile(b"CMYK")), 3));
    assert!(icc_matches(Some(&icc_profile(b"GRAY")), 1));
    assert_eq!(jpeg_info(&jpeg(&[jfif(2, 118), sof0()])).unwrap().dpi, 118.0 * 2.54);
}

#[test]
fn garbage() {
    let mut bad_app0 = b"\xff\xd8".to_vec();
    bad_app0.extend(segment(0xE0, b"x"));
    bad_app0.extend_from_slice(b"\xff\xd9");
    for data in [&b""[..], b"\xff\xd8", b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff\xc0\x00", b"\xff\xd8\x00\x00\x00\x00", &bad_app0, b"\xff\xd8\xff\xc0\xff\xff"] {
        assert!(jpeg_info(data).is_none(), "{data:?}");
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn count(hay: &[u8], needle: &[u8]) -> usize {
    hay.windows(needle.len()).filter(|w| *w == needle).count()
}

fn check_pdf(data: &[u8]) -> usize {
    assert!(data.starts_with(b"%PDF-1."));
    let text = String::from_utf8_lossy(data);
    let tail = &text[text.rfind("startxref\n").unwrap() + 10..];
    assert!(tail.ends_with("\n%%EOF\n"));
    let xref: usize = tail.trim_end_matches("\n%%EOF\n").parse().unwrap();
    assert_eq!(&data[xref..xref + 5], b"xref\n");
    let table = &data[xref..];
    let lines: Vec<&[u8]> = table.split(|c| *c == b'\n').collect();
    let hdr = String::from_utf8_lossy(lines[1]).to_string();
    let mut it = hdr.split(' ');
    assert_eq!(it.next(), Some("0"));
    let n: usize = it.next().unwrap().parse().unwrap();
    assert_eq!(lines[2], b"0000000000 65535 f ");
    for (i, e) in lines[3..2 + n].iter().enumerate() {
        assert_eq!(e.len(), 19);
        assert!(e.ends_with(b" n "));
        let off: usize = String::from_utf8_lossy(&e[..10]).parse().unwrap();
        assert!(data[off..].starts_with(format!("{} 0 obj\n", i + 1).as_bytes()));
    }
    assert!(find(&data[xref..], format!("/Size {n}").as_bytes()).is_some());
    let mut pos = 0;
    while let Some(p) = find(&data[pos..], b" >>\nstream\n") {
        let start = pos + p;
        let lstart = data[..start].iter().rposition(|c| *c == b'/').unwrap();
        let len: usize = String::from_utf8_lossy(&data[lstart + 8..start]).parse().unwrap();
        let body = start + 11;
        assert_eq!(&data[body + len..body + len + 10], b"\nendstream");
        pos = body + len;
    }
    let pages = count(data, b"/Type /Page /Parent");
    let k = find(data, b"/Type /Pages /Kids [").unwrap();
    let end = k + find(&data[k..], b"]").unwrap();
    let kids = String::from_utf8_lossy(&data[k + 20..end]).to_string();
    assert_eq!(kids.matches(" 0 R").count(), pages);
    assert!(find(data, format!("] /Count {pages} >>").as_bytes()).is_some());
    pages
}

#[test]
fn writer_structure() {
    let prof = icc_profile(b"RGB ");
    let jp = jpeg(&[jfif(1, 144), icc_segments(&prof, 2), sof(0xC0, 288, 144, 3, 8)]);
    let raw: Vec<u8> = (0..24u8).collect();
    let mut buf: Vec<u8> = Vec::new();
    {
        let mut w = PdfWriter::new(&mut buf).unwrap();
        w.add_jpeg(&jp, &jpeg_info(&jp).unwrap()).unwrap();
        w.add_rgb(4, 2, &raw, Some(&prof), 72.0).unwrap();
        w.add_rgb(4, 2, &raw, None, 72.0).unwrap();
        let g = jpeg(&[sof(0xC0, 5, 5, 1, 8)]);
        w.add_jpeg(&g, &jpeg_info(&g).unwrap()).unwrap();
        w.close(Some("Scan (1)")).unwrap();
    }
    assert_eq!(check_pdf(&buf), 4);
    assert!(find(&buf, &jp).is_some());
    assert_eq!(count(&buf, b"/N 3 /Alternate /DeviceRGB"), 1);
    assert_eq!(count(&buf, b"[/ICCBased "), 2);
    assert!(find(&buf, b"/MediaBox [0 0 144 72]").is_some());
    assert!(find(&buf, b"/MediaBox [0 0 4 2]").is_some());
    assert!(find(&buf, b"/ColorSpace /DeviceGray").is_some());
    assert!(find(&buf, b"/Title (Scan \\(1\\))").is_some());
    let f = find(&buf, b"/Filter /FlateDecode /Length ").unwrap() + 29;
    let e = f + find(&buf[f..], b" >>").unwrap();
    let len: usize = String::from_utf8_lossy(&buf[f..e]).parse().unwrap();
    let start = e + 11;
    let mut d = flate2::read::ZlibDecoder::new(&buf[start..start + len]);
    let mut out = Vec::new();
    d.read_to_end(&mut out).unwrap();
    assert_eq!(out, raw);
}

#[test]
fn writer_rejects_bad_input() {
    let mut buf: Vec<u8> = Vec::new();
    let mut w = PdfWriter::new(&mut buf).unwrap();
    assert!(matches!(w.add_rgb(4, 2, b"short", None, 72.0), Err(PdfError::Value(_))));
    assert!(matches!(w.close(None), Err(PdfError::Value(_))));
}

#[test]
fn page_sizes() {
    assert_eq!(page_size(640.0, 480.0, 72.0), (640.0, 480.0));
    assert_eq!(page_size(2550.0, 3300.0, 300.0), (612.0, 792.0));
    assert_eq!(page_size(40000.0, 20000.0, 72.0), (14400.0, 7200.0));
    assert_eq!(pdf_num(612.0), b"612".to_vec());
    assert_eq!(pdf_num(0.5), b"0.5".to_vec());
    assert_eq!(pdf_num(0.0004), b"0".to_vec());
}
