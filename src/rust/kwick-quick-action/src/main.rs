mod pdf;
mod tables;
mod text;
#[cfg(test)]
mod tests;

use crate::pdf::{PdfError, PdfWriter, icc_matches, jpeg_embeddable, jpeg_info};
use crate::text::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::{CString, OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

const PROG: &str = "kwick-quick-action";
const APP_NAME: &str = "Files";
const MAX_COPIES: u32 = 10000;
const LIST_LIMIT: usize = 3;

pub const IMAGE_FORMATS: [(&str, &str, &str, &str); 4] =
    [("jpeg", "JPEG", "JPEG", ".jpg"), ("png", "PNG", "PNG", ".png"), ("heic", "HEIC", "HEIF", ".heic"), ("webp", "WEBP", "WebP", ".webp")];
const SIZES: [(&str, u32, &str); 4] = [("small", 640, "Small (640 px)"), ("medium", 1280, "Medium (1280 px)"), ("large", 2560, "Large (2560 px)"), ("actual", 0, "Actual Size")];
const NOT_RASTER: [&str; 21] = ["SVG", "SVGZ", "MSVG", "RSVG", "MVG", "EPS", "EPI", "EPSF", "EPSI", "EPT", "PS", "PS2", "PS3", "PDF", "PDFA", "AI", "WMF", "EMF", "XPS", "TXT", "TEXT"];
const STRIP_ARGS: [&str; 6] = ["+profile", "!icc,*", "+set", "comment", "-define", "png:exclude-chunk=date,tIME,tEXt,zTXt,iTXt,eXIf"];

#[derive(Debug)]
pub struct Spec {
    pub name: &'static str,
    pub kind: &'static str,
    pub icon: &'static str,
    pub verb: &'static str,
    pub done: &'static str,
    pub quiet: bool,
    pub options: &'static [&'static str],
    pub busy: Option<&'static str>,
}

pub const ACTIONS: [Spec; 8] = [
    Spec { name: "rotate-left", kind: "image", icon: "object-rotate-left", verb: "rotate", done: "Rotated", quiet: true, options: &[], busy: None },
    Spec { name: "rotate-right", kind: "image", icon: "object-rotate-right", verb: "rotate", done: "Rotated", quiet: true, options: &[], busy: None },
    Spec { name: "convert", kind: "image", icon: "image-x-generic", verb: "convert", done: "Converted", quiet: false, options: &["format", "size", "metadata"], busy: None },
    Spec { name: "remove-metadata", kind: "image", icon: "edit-clear-history", verb: "remove metadata from", done: "Removed metadata from", quiet: false, options: &[], busy: None },
    Spec { name: "create-pdf", kind: "document", icon: "application-pdf", verb: "create a PDF from", done: "Created PDF", quiet: false, options: &[], busy: None },
    Spec { name: "encode", kind: "video", icon: "video-x-generic", verb: "encode", done: "Encoded", quiet: false, options: &["quality"], busy: Some("Encoding") },
    Spec { name: "make-gif", kind: "video", icon: "image-gif", verb: "make a GIF from", done: "Made GIF from", quiet: false, options: &[], busy: Some("Making GIF from") },
    Spec { name: "convert-audio", kind: "audio", icon: "audio-x-generic", verb: "convert", done: "Converted", quiet: false, options: &["audio"], busy: Some("Converting") },
];

fn spec(name: &str) -> Option<&'static Spec> {
    ACTIONS.iter().find(|s| s.name == name)
}

fn nouns(kind: &str) -> &'static str {
    match kind {
        "image" => "images",
        "video" => "videos",
        "audio" => "audio files",
        _ => "files",
    }
}

fn kind_types(kind: &str) -> &'static [&'static str] {
    match kind {
        "image" => &["image/"],
        "video" => &["video/"],
        "audio" => &["audio/", "video/"],
        _ => &["image/", "application/pdf"],
    }
}

fn kind_refusal(kind: &str) -> &'static str {
    match kind {
        "image" => "Not an image",
        "video" => "Not a video",
        "audio" => "Not an audio file",
        _ => "Not an image or PDF",
    }
}

#[derive(Debug)]
pub enum Err {
    Usage(String),
    Failed(String),
    Os(String),
    Value(String),
    Cancelled,
    Interrupted(i32),
}

impl Err {
    fn message(&self) -> String {
        match self {
            Err::Usage(m) | Err::Failed(m) | Err::Os(m) | Err::Value(m) => m.clone(),
            Err::Cancelled => "cancelled".to_string(),
            Err::Interrupted(_) => "interrupted".to_string(),
        }
    }
}

fn strerror(n: i32) -> String {
    unsafe { std::ffi::CStr::from_ptr(libc::strerror(n)) }.to_string_lossy().into_owned()
}

impl From<io::Error> for Err {
    fn from(e: io::Error) -> Self {
        match e.raw_os_error() {
            Some(n) => Err::Os(strerror(n)),
            None => Err::Os(e.to_string()),
        }
    }
}

impl From<PdfError> for Err {
    fn from(e: PdfError) -> Self {
        match e {
            PdfError::Io(e) => e.into(),
            PdfError::Value(m) => Err::Value(m),
        }
    }
}

type R<T> = Result<T, Err>;

static SIGNAL: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_signal(sig: libc::c_int) {
    SIGNAL.store(sig, Ordering::SeqCst);
}

fn install_signals() {
    unsafe {
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = on_signal as *const () as usize;
            libc::sigemptyset(&mut sa.sa_mask);
            sa.sa_flags = 0;
            libc::sigaction(s, &sa, std::ptr::null_mut());
        }
    }
}

fn check_signal() -> R<()> {
    match SIGNAL.load(Ordering::SeqCst) {
        0 => Ok(()),
        s => Err(Err::Interrupted(s)),
    }
}

struct State {
    temps: HashSet<OsString>,
    work: Option<OsString>,
    counter: u32,
    formats: Option<HashSet<String>>,
    progress: Option<i64>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State { temps: HashSet::new(), work: None, counter: 0, formats: None, progress: None });
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    ST.with(|s| f(&mut s.borrow_mut()))
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()).filter(|v| !v.is_empty())
}

fn access(p: &OsStr, mode: i32) -> bool {
    let Ok(c) = CString::new(p.as_bytes()) else { return false };
    unsafe { libc::access(c.as_ptr(), mode) == 0 }
}

pub fn which(cmd: &str) -> Option<OsString> {
    let check = |p: &OsStr| access(p, libc::X_OK) && Path::new(p).exists() && !Path::new(p).is_dir();
    if cmd.contains('/') {
        return if check(OsStr::new(cmd)) { Some(OsString::from(cmd)) } else { None };
    }
    let path = std::env::var_os("PATH").unwrap_or_else(|| OsString::from("/bin:/usr/bin"));
    for d in path.as_bytes().split(|c| *c == b':') {
        let p = join(OsStr::from_bytes(d), OsStr::new(cmd));
        if check(&p) {
            return Some(p);
        }
    }
    None
}

fn need(cmd: &str, what: Option<&str>) -> R<OsString> {
    which(cmd).ok_or_else(|| Err::Failed(format!("{} isn't installed", what.unwrap_or(cmd))))
}

fn strip_prefix_tool(line: &str) -> &str {
    for cand in ["magick", "convert", "identify", "convert-im6.q16hdri", "convert-im6.q16", "pdfunite", "ffmpeg", "ffprobe"] {
        if let Some(rest) = line.strip_prefix(cand).and_then(|r| r.strip_prefix(':')) {
            return rest.trim_start_matches(is_space);
        }
    }
    line
}

fn strip_at_suffix(line: &str) -> String {
    let Some(sp) = line.rfind(is_space) else { return line.to_string() };
    let last = &line[sp + line[sp..].chars().next().map(|c| c.len_utf8()).unwrap_or(1)..];
    let ok = ["error/", "warning/", "fatal/"].iter().any(|p| last.starts_with(p) && last.len() > p.len());
    if !ok {
        return line.to_string();
    }
    let before = &line[..line.len() - last.len()];
    let t = before.trim_end_matches(is_space);
    if t.len() == before.len() {
        return line.to_string();
    }
    let Some(t2) = t.strip_suffix('@') else { return line.to_string() };
    let t3 = t2.trim_end_matches(is_space);
    if t3.len() == t2.len() {
        return line.to_string();
    }
    t3.to_string()
}

fn temp_ref_match(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    while j < chars.len() && is_space(chars[j]) {
        j += 1;
    }
    if j < chars.len() && matches!(chars[j], '`' | '\'' | '"') && chars.get(j + 1) == Some(&'/') {
        j += 1;
    }
    if chars.get(j) != Some(&'/') {
        return None;
    }
    j += 1;
    let mut end = j;
    while end < chars.len() && !is_space(chars[end]) {
        end += 1;
    }
    let pat: Vec<char> = "kwick-qa-".chars().collect();
    let mut k = None;
    let mut s = end;
    while s >= j + pat.len() {
        if chars[s - pat.len()..s] == pat[..] {
            k = Some(s);
            break;
        }
        s -= 1;
    }
    let mut e = k?;
    while e < chars.len() && !is_space(chars[e]) && chars[e] != '\'' && chars[e] != '"' {
        e += 1;
    }
    if e < chars.len() && (chars[e] == '\'' || chars[e] == '"') {
        e += 1;
    }
    Some(e)
}

fn strip_temp_refs(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(e) = temp_ref_match(&chars, i) {
            i = e;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn first_line(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    for line in splitlines(&text) {
        let line = strip(line);
        if line.is_empty() {
            continue;
        }
        let line = strip_prefix_tool(line);
        let line = strip_at_suffix(line);
        let line = strip_temp_refs(&line);
        return plain(&line).chars().take(240).collect();
    }
    String::new()
}

fn tool_name(cmd: &OsStr) -> String {
    lossy(basename(cmd))
}

fn wait_child(child: &mut Child, timeout: Option<f64>) -> R<Option<std::process::ExitStatus>> {
    let deadline = timeout.map(|t| Instant::now() + Duration::from_secs_f64(t));
    let mut pause = Duration::from_micros(200);
    loop {
        if let Some(s) = child.try_wait()? {
            return Ok(Some(s));
        }
        if let Err(e) = check_signal() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(20));
    }
}

fn reader<T: Read + Send + 'static>(src: Option<T>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = src {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    })
}

fn code_of(s: &std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    s.code().unwrap_or_else(|| -s.signal().unwrap_or(1))
}

pub fn run(cmd: &[OsString], stdout: Option<&File>, timeout: Option<f64>) -> R<Vec<u8>> {
    check_signal()?;
    let name = tool_name(&cmd[0]);
    let mut c = Command::new(&cmd[0]);
    c.args(&cmd[1..]).stdin(Stdio::null()).stderr(Stdio::piped());
    match stdout {
        Some(f) => c.stdout(Stdio::from(f.try_clone()?)),
        None => c.stdout(Stdio::piped()),
    };
    let mut child = c.spawn().map_err(|e| Err::Failed(format!("{}: {}", name, e.raw_os_error().map(strerror).unwrap_or_else(|| e.to_string()))))?;
    let out = reader(child.stdout.take());
    let err = reader(child.stderr.take());
    let status = wait_child(&mut child, timeout);
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    let Some(status) = status? else { return Err(Err::Failed(format!("{name} took too long"))) };
    if !status.success() {
        let fl = first_line(&err);
        return Err(Err::Failed(if fl.is_empty() { format!("{} failed (exit {})", name, code_of(&status)) } else { fl }));
    }
    Ok(out)
}

pub fn quiet(cmd: &[OsString], timeout: Option<f64>) -> R<(i32, String)> {
    check_signal()?;
    let mut c = Command::new(&cmd[0]);
    c.args(&cmd[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let Ok(mut child) = c.spawn() else { return Ok((127, String::new())) };
    let out = reader(child.stdout.take());
    let err = reader(child.stderr.take());
    let status = wait_child(&mut child, timeout);
    let out = out.join().unwrap_or_default();
    let _ = err.join();
    match status? {
        Some(s) => Ok((code_of(&s), String::from_utf8_lossy(&out).into_owned())),
        None => Ok((127, String::new())),
    }
}

fn os(s: &str) -> OsString {
    OsString::from(s)
}

fn random_suffix() -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let mut buf = [0u8; 8];
    let got = unsafe { libc::getrandom(buf.as_mut_ptr() as *mut libc::c_void, 8, 0) };
    if got != 8 {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) as u64;
        let mut x = t ^ ((std::process::id() as u64) << 32);
        for b in buf.iter_mut() {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *b = (x >> 56) as u8;
        }
    }
    buf.iter().map(|b| CHARS[(*b as usize) % CHARS.len()] as char).collect()
}

fn gettempdir() -> OsString {
    for name in ["TMPDIR", "TEMP", "TMP"] {
        if let Some(v) = env_nonempty(name) {
            if Path::new(&v).is_dir() && access(OsStr::new(&v), libc::W_OK | libc::X_OK) {
                return abspath(OsStr::new(&v));
            }
        }
    }
    for d in ["/tmp", "/var/tmp", "/usr/tmp"] {
        if Path::new(d).is_dir() && access(OsStr::new(d), libc::W_OK | libc::X_OK) {
            return os(d);
        }
    }
    std::env::current_dir().map(|d| d.into_os_string()).unwrap_or_else(|_| os("."))
}

fn runtime_dir() -> OsString {
    env_nonempty("XDG_RUNTIME_DIR").map(OsString::from).unwrap_or_else(gettempdir)
}

fn work_dir() -> R<OsString> {
    if let Some(w) = with(|s| s.work.clone()) {
        return Ok(w);
    }
    let rt = runtime_dir();
    let base = if Path::new(&rt).is_dir() && access(&rt, libc::W_OK) { rt } else { gettempdir() };
    let mut tries = 0;
    loop {
        let p = join(&base, OsStr::new(&format!("kwick-qa-{}", random_suffix())));
        match fs::DirBuilder::new().mode(0o700).create(&p) {
            Ok(()) => {
                with(|s| s.work = Some(p.clone()));
                return Ok(p);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

fn staged(path: &OsStr) -> R<OsString> {
    let (_, ext) = splitext(path.as_bytes());
    let ok = ext.len() >= 2 && ext.len() <= 11 && ext[0] == b'.' && ext[1..].iter().all(|c| c.is_ascii_alphanumeric());
    let ext = if ok { String::from_utf8_lossy(ext).to_ascii_lowercase() } else { String::new() };
    let n = with(|s| {
        let n = s.counter;
        s.counter += 1;
        n
    });
    let link = join(&work_dir()?, OsStr::new(&format!("in{n}{ext}")));
    std::os::unix::fs::symlink(abspath(path), &link)?;
    Ok(link)
}

fn new_temp(directory: &OsStr) -> R<(File, OsString)> {
    let mut tries = 0;
    loop {
        let p = join(directory, OsStr::new(&format!(".kwick-qa-{}.tmp", random_suffix())));
        match fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&p) {
            Ok(f) => {
                with(|s| s.temps.insert(p.clone()));
                return Ok((f, p));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

fn drop_temp(tmp: &OsStr) {
    with(|s| s.temps.remove(tmp));
    let _ = fs::remove_file(tmp);
}

fn cleanup() {
    let temps: Vec<OsString> = with(|s| s.temps.iter().cloned().collect());
    for t in temps {
        drop_temp(&t);
    }
    if let Some(w) = with(|s| s.work.take()) {
        let _ = fs::remove_dir_all(&w);
    }
}

fn default_mode() -> u32 {
    unsafe {
        let mask = libc::umask(0);
        libc::umask(mask);
        0o666 & !(mask as u32)
    }
}

pub fn copy_names(stem: &str, ext: &str) -> impl Iterator<Item = String> {
    let stem = stem.to_string();
    let ext = ext.to_string();
    std::iter::once(format!("{stem}{ext}")).chain(std::iter::once(format!("{stem} copy{ext}"))).chain((2..MAX_COPIES).map(move |n| format!("{stem} copy {n}{ext}")))
}

fn place(tmp: &OsStr, directory: &OsStr, stem: &OsStr, ext: &OsStr) -> R<OsString> {
    fs::set_permissions(tmp, fs::Permissions::from_mode(default_mode()))?;
    let stem_s = stem.as_bytes();
    let ext_s = ext.as_bytes();
    let mut names: Vec<Vec<u8>> = Vec::new();
    let mk = |mid: &[u8]| {
        let mut v = stem_s.to_vec();
        v.extend_from_slice(mid);
        v.extend_from_slice(ext_s);
        v
    };
    names.push(mk(b""));
    names.push(mk(b" copy"));
    for n in 2..MAX_COPIES {
        names.push(mk(format!(" copy {n}").as_bytes()));
    }
    for name in names {
        let target = join(directory, OsStr::from_bytes(&name));
        match fs::hard_link(tmp, &target) {
            Ok(()) => {
                drop_temp(tmp);
                return Ok(target);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => {
                if fs::symlink_metadata(&target).is_ok() {
                    continue;
                }
                fs::rename(tmp, &target)?;
                with(|s| s.temps.remove(tmp));
                return Ok(target);
            }
        }
    }
    Err(Err::Failed(format!("Too many copies of {}{}", lossy(stem), lossy(ext))))
}

fn produce(directory: &OsStr, stem: &OsStr, ext: &OsStr, writer: impl FnOnce(&mut File, &OsStr) -> R<()>) -> R<OsString> {
    let (mut fh, tmp) = new_temp(directory)?;
    let res = (|| {
        writer(&mut fh, &tmp)?;
        fh.flush()?;
        fh.sync_all()?;
        drop(fh);
        if fs::metadata(&tmp)?.len() == 0 {
            return Err(Err::Failed("The result was empty".to_string()));
        }
        place(&tmp, directory, stem, ext)
    })();
    if res.is_err() {
        drop_temp(&tmp);
    }
    res
}

fn magick() -> R<Vec<OsString>> {
    for name in ["magick", "convert"] {
        if let Some(p) = which(name) {
            return Ok(vec![p]);
        }
    }
    Err(Err::Failed("ImageMagick isn't installed".to_string()))
}

fn with_args(base: Vec<OsString>, args: &[OsString]) -> Vec<OsString> {
    let mut v = base;
    v.extend(args.iter().cloned());
    v
}

pub fn parse_format_line(line: &str) -> Option<String> {
    let s = line.trim_start_matches(is_space);
    let name_len = s.bytes().take_while(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-').count();
    if name_len == 0 {
        return None;
    }
    let name = &s[..name_len];
    let mut rest = &s[name_len..];
    rest = rest.strip_prefix('*').unwrap_or(rest);
    let after = rest.trim_start_matches(is_space);
    if after.len() == rest.len() {
        return None;
    }
    let mode_at = |t: &str| -> Option<bool> {
        let c: Vec<char> = t.chars().take(4).collect();
        if c.len() < 4 || !matches!(c[0], 'r' | '-') || !matches!(c[1], 'w' | '-') || !matches!(c[2], '+' | '-') || !is_space(c[3]) {
            return None;
        }
        Some(c[1] == 'w')
    };
    let tok_end = after.find(is_space);
    if let Some(e) = tok_end {
        if e > 0 {
            let next = after[e..].trim_start_matches(is_space);
            if let Some(w) = mode_at(next) {
                return if w { Some(name.to_uppercase()) } else { None };
            }
        }
    }
    match mode_at(after) {
        Some(true) => Some(name.to_uppercase()),
        _ => None,
    }
}

fn writable_formats() -> R<HashSet<String>> {
    if let Some(f) = with(|s| s.formats.clone()) {
        return Ok(f);
    }
    let mut found = HashSet::new();
    let out = match magick() {
        Ok(m) => quiet(&with_args(m, &[os("-list"), os("format")]), Some(30.0))?.1,
        Err(_) => String::new(),
    };
    for line in splitlines(&out) {
        if let Some(n) = parse_format_line(line) {
            found.insert(n);
        }
    }
    with(|s| s.formats = Some(found.clone()));
    Ok(found)
}

pub fn available_from(w: &HashSet<String>) -> Vec<&'static str> {
    IMAGE_FORMATS.iter().filter(|(k, im, _, _)| w.contains(*im) || ((*k == "jpeg" || *k == "png") && w.is_empty())).map(|f| f.0).collect()
}

fn available_formats() -> R<Vec<&'static str>> {
    Ok(available_from(&writable_formats()?))
}

fn py_float(t: &str) -> Option<f64> {
    let s = strip(t);
    let s = if s.contains('_') {
        let b = s.as_bytes();
        for (i, c) in b.iter().enumerate() {
            if *c == b'_' && !(i > 0 && b[i - 1].is_ascii_digit() && i + 1 < b.len() && b[i + 1].is_ascii_digit()) {
                return None;
            }
        }
        s.replace('_', "")
    } else {
        s.to_string()
    };
    let l = s.to_ascii_lowercase();
    let body = l.trim_start_matches(['+', '-']);
    if body.len() + 1 < l.len() {
        return None;
    }
    if ["inf", "infinity", "nan"].contains(&body) {
        return s.parse::<f64>().ok().or(Some(if l.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY }));
    }
    if body.is_empty() || !body.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | '+' | '-')) {
        return None;
    }
    s.parse::<f64>().ok()
}

pub fn parse_resolution(tokens: &[&str]) -> f64 {
    let mut nums = Vec::new();
    let mut unit = String::new();
    for t in tokens {
        match py_float(t) {
            Some(n) => nums.push(n),
            None => unit.push_str(&t.to_lowercase()),
        }
    }
    let Some(mut dpi) = nums.first().copied() else { return 72.0 };
    if unit.contains("centimeter") {
        dpi *= 2.54;
    } else if !unit.contains("inch") {
        return 72.0;
    }
    if (72.0..=2400.0).contains(&dpi) { dpi } else { 72.0 }
}

fn py_int(t: &str) -> Option<i64> {
    let s = strip(t);
    let s2 = s.strip_prefix('+').unwrap_or(s);
    let (neg, d) = match s2.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s2),
    };
    if d.is_empty() || d.starts_with('_') || d.ends_with('_') || d.contains("__") || !d.chars().all(|c| c.is_ascii_digit() || c == '_') {
        return None;
    }
    let n: i64 = d.replace('_', "").parse().ok()?;
    Some(if neg { -n } else { n })
}

fn bracket0(link: &OsStr) -> OsString {
    let mut v = link.as_bytes().to_vec();
    v.extend_from_slice(b"[0]");
    OsString::from_vec(v)
}

fn identify(link: &OsStr) -> R<(String, i64, i64, f64)> {
    let out = run(&with_args(magick()?, &[bracket0(link), os("-auto-orient"), os("-format"), os("%m %w %h %x %y %U"), os("info:")]), None, Some(300.0))?;
    let text = String::from_utf8_lossy(&out);
    let parts = split_ws(&text);
    if parts.len() < 3 {
        return Err(Err::Failed("Couldn't read the image".to_string()));
    }
    let (Some(w), Some(h)) = (py_int(parts[1]), py_int(parts[2])) else { return Err(Err::Failed("Couldn't read the image".to_string())) };
    Ok((parts[0].to_uppercase(), w, h, parse_resolution(&parts[3..])))
}

fn is_pdf(path: &OsStr) -> bool {
    let Ok(mut f) = File::open(path) else { return false };
    let mut buf = Vec::with_capacity(1024);
    if Read::by_ref(&mut f).take(1024).read_to_end(&mut buf).is_err() {
        return false;
    }
    buf.windows(5).any(|w| w == b"%PDF-")
}

fn image_icc(link: &OsStr) -> R<Option<Vec<u8>>> {
    match run(&with_args(magick()?, &[bracket0(link), os("icc:-")]), None, Some(120.0)) {
        Ok(d) => Ok(if icc_matches(Some(&d), 3) { Some(d) } else { None }),
        Err(Err::Failed(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn add_image_page(writer: &mut PdfWriter, path: &OsStr) -> R<()> {
    let mut f = File::open(path)?;
    let mut head = Vec::new();
    Read::by_ref(&mut f).take(2).read_to_end(&mut head)?;
    let data = if head == b"\xff\xd8" {
        let mut d = head.clone();
        f.read_to_end(&mut d)?;
        Some(d)
    } else {
        None
    };
    drop(f);
    let info = data.as_deref().and_then(jpeg_info);
    if jpeg_embeddable(info.as_ref()) {
        if let (Some(d), Some(i)) = (data.as_deref(), info.as_ref()) {
            writer.add_jpeg(d, i)?;
            return Ok(());
        }
    }
    let link = staged(path)?;
    let (_, w, h, dpi) = identify(&link)?;
    let raw = run(
        &with_args(
            magick()?,
            &[bracket0(&link), os("-auto-orient"), os("-background"), os("white"), os("-alpha"), os("remove"), os("-alpha"), os("off"), os("-colorspace"), os("sRGB"), os("-depth"), os("8"), os("rgb:-")],
        ),
        None,
        Some(600.0),
    )?;
    if (raw.len() as i128) != (w as i128) * (h as i128) * 3 {
        return Err(Err::Failed("Couldn't read the image pixels".to_string()));
    }
    let icc = image_icc(&link)?;
    let (w, h) = (u32::try_from(w.max(0)).unwrap_or(0), u32::try_from(h.max(0)).unwrap_or(0));
    writer.add_rgb(w, h, &raw, icc.as_deref(), dpi)?;
    Ok(())
}

fn write_images_pdf(fh: &mut dyn Write, paths: &[OsString], title: Option<&str>) -> R<()> {
    let mut buf = io::BufWriter::with_capacity(1 << 16, fh);
    {
        let mut writer = PdfWriter::new(&mut buf)?;
        for p in paths {
            match add_image_page(&mut writer, p) {
                Ok(()) => {}
                Err(Err::Failed(m)) => return Err(Err::Failed(format!("{}: {}", lossy(basename(p)), m))),
                Err(e) => return Err(e),
            }
        }
        writer.close(title)?;
    }
    buf.flush()?;
    Ok(())
}

fn realpath(p: &OsStr) -> R<OsString> {
    Ok(fs::canonicalize(p)?.into_os_string())
}

fn rotate(path: &OsStr, degrees: i32) -> R<OsString> {
    let real = realpath(path)?;
    let st = fs::metadata(&real)?;
    let link = staged(&real)?;
    let fmt = identify(&link)?.0;
    if NOT_RASTER.contains(&fmt.as_str()) || !writable_formats()?.contains(&fmt) {
        return Err(Err::Failed(format!("{fmt} images can't be rotated")));
    }
    let (fh, tmp) = new_temp(&dirname(&real))?;
    let res = (|| {
        run(&with_args(magick()?, &[link.clone(), os("-auto-orient"), os("-rotate"), os(&degrees.to_string()), os("+repage"), os(&format!("{fmt}:-"))]), Some(&fh), Some(600.0))?;
        fh.sync_all()?;
        if fs::metadata(&tmp)?.len() == 0 {
            return Err(Err::Failed("The result was empty".to_string()));
        }
        fs::set_permissions(&tmp, fs::Permissions::from_mode(st.permissions().mode() & 0o7777))?;
        fs::rename(&tmp, &real)?;
        with(|s| s.temps.remove(&tmp));
        Ok(())
    })();
    drop(fh);
    if let Err(e) = res {
        drop_temp(&tmp);
        return Err(e);
    }
    Ok(real)
}

fn split_name(path: &OsStr) -> (OsString, OsString, OsString) {
    let (stem, ext) = splitext(basename(path).as_bytes());
    (dirname(&abspath(path)), OsString::from_vec(stem.to_vec()), OsString::from_vec(ext.to_vec()))
}

fn opt<'a>(opts: &'a [(String, String)], key: &str) -> &'a str {
    opts.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).unwrap_or("")
}

fn convert_image(path: &OsStr, opts: &[(String, String)]) -> R<OsString> {
    let key = opt(opts, "format");
    let Some(&(_, im_fmt, label, ext)) = IMAGE_FORMATS.iter().find(|f| f.0 == key) else { return Err(Err::Value(format!("unknown format {key}"))) };
    if !writable_formats()?.contains(im_fmt) {
        return Err(Err::Failed(format!("This system can't write {label} images")));
    }
    let (directory, stem, src_ext) = split_name(path);
    let low = lossy(&src_ext).to_lowercase();
    let ext = if key == "jpeg" && (low == ".jpg" || low == ".jpeg") { src_ext.clone() } else { os(ext) };
    let link = staged(path)?;
    let mut args = vec![bracket0(&link), os("-auto-orient")];
    let edge = SIZES.iter().find(|s| s.0 == opt(opts, "size")).map(|s| s.1).unwrap_or(0);
    if edge != 0 {
        args.push(os("-resize"));
        args.push(os(&format!("{edge}x{edge}>")));
    }
    if key == "jpeg" {
        args.extend(["-background", "white", "-alpha", "remove", "-alpha", "off"].iter().map(|s| os(s)));
    }
    if opt(opts, "metadata") == "strip" {
        args.extend(STRIP_ARGS.iter().map(|s| os(s)));
    }
    match key {
        "heic" => args.extend([os("-quality"), os("80")]),
        "webp" => args.extend([os("-quality"), os("85")]),
        _ => {}
    }
    args.push(os(&format!("{im_fmt}:-")));
    let cmd = with_args(magick()?, &args);
    produce(&directory, &stem, &ext, |fh, _| run(&cmd, Some(fh), Some(600.0)).map(|_| ()))
}

fn remove_metadata(path: &OsStr) -> R<OsString> {
    let (directory, stem, ext) = split_name(path);
    let link = staged(path)?;
    let fmt = identify(&link)?.0;
    if NOT_RASTER.contains(&fmt.as_str()) || !writable_formats()?.contains(&fmt) {
        return Err(Err::Failed(format!("{fmt} images aren't supported")));
    }
    let mut args = vec![link.clone(), os("-auto-orient")];
    args.extend(STRIP_ARGS.iter().map(|s| os(s)));
    args.push(os(&format!("{fmt}:-")));
    let cmd = with_args(magick()?, &args);
    produce(&directory, &stem, &ext, |fh, _| run(&cmd, Some(fh), Some(600.0)).map(|_| ()))
}

enum Group {
    Pdf(OsString),
    Images(Vec<OsString>),
}

fn create_pdf(paths: &[OsString]) -> R<OsString> {
    let order = natural_sorted(paths);
    let (directory, stem, _) = split_name(&order[0]);
    let title = lossy(&stem);
    let mut groups: Vec<Group> = Vec::new();
    for p in &order {
        if is_pdf(p) {
            groups.push(Group::Pdf(p.clone()));
        } else if let Some(Group::Images(v)) = groups.last_mut() {
            v.push(p.clone());
        } else {
            groups.push(Group::Images(vec![p.clone()]));
        }
    }
    if groups.len() == 1 {
        if let Group::Images(imgs) = &groups[0] {
            let imgs = imgs.clone();
            return produce(&directory, &stem, OsStr::new(".pdf"), |fh, _| write_images_pdf(fh, &imgs, Some(&title)));
        }
    }
    let unite = need("pdfunite", Some("pdfunite (poppler-utils)"))?;
    let mut parts: Vec<OsString> = Vec::new();
    let res = (|| {
        for g in &groups {
            match g {
                Group::Pdf(p) => parts.push(abspath(p)),
                Group::Images(imgs) => {
                    let (mut fh, part) = new_temp(&directory)?;
                    parts.push(part);
                    write_images_pdf(&mut fh, imgs, Some(&title))?;
                }
            }
        }
        let parts2 = parts.clone();
        produce(&directory, &stem, OsStr::new(".pdf"), |fh, tmp| {
            if parts2.len() == 1 {
                let mut src = File::open(&parts2[0])?;
                io::copy(&mut src, fh)?;
            } else {
                let mut cmd = vec![unite.clone()];
                cmd.extend(parts2.iter().cloned());
                cmd.push(tmp.to_os_string());
                run(&cmd, None, Some(600.0))?;
                use std::io::Seek;
                fh.seek(io::SeekFrom::End(0))?;
            }
            Ok(())
        })
    })();
    for p in &parts {
        if with(|s| s.temps.contains(p)) {
            drop_temp(p);
        }
    }
    res
}

fn ffmpeg() -> R<Vec<OsString>> {
    Ok(vec![need("ffmpeg", None)?, os("-nostdin"), os("-hide_banner"), os("-loglevel"), os("error"), os("-y")])
}

fn prefixed(prefix: &str, p: &OsStr) -> OsString {
    let mut v = prefix.as_bytes().to_vec();
    v.extend_from_slice(p.as_bytes());
    OsString::from_vec(v)
}

fn ffmpeg_input(path: &OsStr) -> OsString {
    prefixed("file:", &abspath(path))
}

fn encode_video(path: &OsStr, opts: &[(String, String)]) -> R<OsString> {
    let (w, h) = if opt(opts, "quality") == "720p" { (1280, 720) } else { (1920, 1080) };
    let (directory, stem, _) = split_name(path);
    let vf = format!("scale=w='if(gte(iw,ih),min(iw,{w}),min(iw,{h}))':h='if(gte(iw,ih),min(ih,{h}),min(ih,{w}))':force_original_aspect_ratio=decrease:force_divisible_by=2");
    produce(&directory, &stem, OsStr::new(".mp4"), |fh, tmp| {
        let mut cmd = ffmpeg()?;
        cmd.extend([os("-i"), ffmpeg_input(path)]);
        for a in ["-map", "0:v:0", "-map", "0:a:0?", "-vf"] {
            cmd.push(os(a));
        }
        cmd.push(os(&vf));
        for a in ["-c:v", "libx264", "-preset", "medium", "-crf", "20", "-profile:v", "high", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", "-ac", "2", "-sn", "-dn", "-map_metadata", "0", "-movflags", "+faststart", "-f", "mp4"] {
            cmd.push(os(a));
        }
        cmd.push(prefixed("file:", tmp));
        run(&cmd, None, None)?;
        use std::io::Seek;
        fh.seek(io::SeekFrom::End(0))?;
        Ok(())
    })
}

fn make_gif(path: &OsStr) -> R<OsString> {
    let (directory, stem, _) = split_name(path);
    let vf = "fps=15,scale=w='min(iw,480)':h=-2:flags=lanczos,split[a][b];[a]palettegen=max_colors=256:stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle";
    produce(&directory, &stem, OsStr::new(".gif"), |fh, tmp| {
        let mut cmd = ffmpeg()?;
        cmd.extend([os("-i"), ffmpeg_input(path)]);
        for a in ["-map", "0:v:0", "-vf", vf, "-an", "-loop", "0", "-f", "gif"] {
            cmd.push(os(a));
        }
        cmd.push(prefixed("file:", tmp));
        run(&cmd, None, None)?;
        use std::io::Seek;
        fh.seek(io::SeekFrom::End(0))?;
        Ok(())
    })
}

fn cover_streams(path: &OsStr) -> R<Vec<i64>> {
    let Some(probe) = which("ffprobe") else { return Ok(Vec::new()) };
    let cmd = vec![probe, os("-v"), os("error"), os("-select_streams"), os("v"), os("-show_entries"), os("stream=index:stream_disposition=attached_pic"), os("-of"), os("csv=p=0"), ffmpeg_input(path)];
    let (_, out) = quiet(&cmd, Some(60.0))?;
    let mut found = Vec::new();
    for line in splitlines(&out) {
        let parts: Vec<&str> = strip(line).split(',').collect();
        if parts.len() >= 2 && !parts[0].is_empty() && parts[0].chars().all(|c| c.is_ascii_digit()) && parts[1] == "1" {
            if let Ok(n) = parts[0].parse() {
                found.push(n);
            }
        }
    }
    found.truncate(1);
    Ok(found)
}

fn convert_audio(path: &OsStr, opts: &[(String, String)]) -> R<OsString> {
    let key = opt(opts, "audio");
    let (directory, stem, _) = split_name(path);
    let out_ext = if key == "mp3" { ".mp3" } else { ".m4a" };
    let codec: Vec<&str> = if key == "m4a" {
        vec!["-c:a", "aac", "-b:a", "256k", "-f", "ipod", "-movflags", "+faststart"]
    } else {
        vec!["-c:a", "libmp3lame", "-q:a", "2", "-id3v2_version", "3", "-f", "mp3"]
    };
    let covers = cover_streams(path)?;
    produce(&directory, &stem, OsStr::new(out_ext), |fh, tmp| {
        let mut base = ffmpeg()?;
        base.extend([os("-i"), ffmpeg_input(path), os("-map"), os("0:a:0"), os("-map_metadata"), os("0")]);
        use std::io::Seek;
        if let Some(c) = covers.first() {
            let mut cmd = base.clone();
            cmd.extend([os("-map"), os(&format!("0:{c}")), os("-c:v"), os("copy"), os("-disposition:v:0"), os("attached_pic")]);
            cmd.extend(codec.iter().map(|s| os(s)));
            cmd.push(prefixed("file:", tmp));
            match run(&cmd, None, None) {
                Ok(_) => {
                    fh.seek(io::SeekFrom::End(0))?;
                    return Ok(());
                }
                Err(Err::Failed(_)) => {}
                Err(e) => return Err(e),
            }
        }
        let mut cmd = base;
        cmd.push(os("-vn"));
        cmd.extend(codec.iter().map(|s| os(s)));
        cmd.push(prefixed("file:", tmp));
        run(&cmd, None, None)?;
        fh.seek(io::SeekFrom::End(0))?;
        Ok(())
    })
}

fn norm_value(value: &str, choices: &[&str], aliases: &[(&str, &str)]) -> Option<String> {
    let v = strip(value).to_lowercase();
    let v = aliases.iter().find(|(a, _)| *a == v).map(|(_, t)| t.to_string()).unwrap_or(v);
    if choices.contains(&v.as_str()) { Some(v) } else { None }
}

fn table(target: &str) -> (&'static [&'static str], &'static [(&'static str, &'static str)]) {
    match target {
        "format" => (&["jpeg", "png", "heic", "webp"], &[("jpg", "jpeg"), ("jpe", "jpeg"), ("heif", "heic"), ("hif", "heic")]),
        "size" => (
            &["small", "medium", "large", "actual"],
            &[("640", "small"), ("1280", "medium"), ("2560", "large"), ("actual-size", "actual"), ("actualsize", "actual"), ("original", "actual"), ("full", "actual"), ("s", "small"), ("m", "medium"), ("l", "large")],
        ),
        "metadata" => (&["keep", "strip"], &[("yes", "keep"), ("on", "keep"), ("preserve", "keep"), ("no", "strip"), ("off", "strip"), ("remove", "strip"), ("none", "strip")]),
        "quality" => (&["720p", "1080p"], &[("720", "720p"), ("hd", "720p"), ("1080", "1080p"), ("fullhd", "1080p"), ("full-hd", "1080p"), ("fhd", "1080p")]),
        _ => (&["m4a", "mp3"], &[("aac", "m4a"), ("mp4", "m4a")]),
    }
}

fn action_names() -> String {
    ACTIONS.iter().map(|a| a.name).collect::<Vec<_>>().join(", ")
}

fn set_opt(opts: &mut Vec<(String, String)>, k: &str, v: String) {
    match opts.iter_mut().find(|(x, _)| x == k) {
        Some(e) => e.1 = v,
        None => opts.push((k.to_string(), v)),
    }
}

pub fn parse_args(argv: &[OsString]) -> R<(&'static Spec, Vec<(String, String)>, Vec<OsString>)> {
    let first = argv.first().map(|a| lossy(a));
    if first.as_deref().is_none_or(|a| ["-h", "--help", "help"].contains(&a)) {
        return Err(Err::Usage(format!(
            "usage: {PROG} ACTION [--format F] [--size S] [--metadata keep|strip] [--quality 720p|1080p] [--] FILE...\nactions: {}",
            action_names()
        )));
    }
    let name = first.unwrap_or_default();
    let Some(sp) = spec(&name) else { return Err(Err::Usage(format!("unknown action {} (actions: {})", plain(&name), action_names()))) };
    let mut opts: Vec<(String, String)> = Vec::new();
    let mut files: Vec<OsString> = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        let a = &argv[i];
        let ab = a.as_bytes();
        if ab == b"--" {
            files.extend(argv[i + 1..].iter().cloned());
            break;
        }
        if ab.starts_with(b"-") && ab != b"-" {
            let s = lossy(a);
            let (fname, eq, value) = match s.find('=') {
                Some(p) => (s[..p].to_string(), true, s[p + 1..].to_string()),
                None => (s.clone(), false, String::new()),
            };
            if fname == "--preserve-metadata" && !eq {
                set_opt(&mut opts, "metadata", "keep".to_string());
            } else if (fname == "--strip-metadata" || fname == "--no-metadata") && !eq {
                set_opt(&mut opts, "metadata", "strip".to_string());
            } else if let Some(key) = ["--format", "--size", "--metadata", "--quality"].iter().find(|f| **f == fname).map(|f| &f[2..]) {
                let value = if eq {
                    value
                } else {
                    i += 1;
                    if i >= argv.len() {
                        return Err(Err::Usage(format!("{fname} needs a value")));
                    }
                    lossy(&argv[i])
                };
                set_opt(&mut opts, key, value);
            } else {
                return Err(Err::Usage(format!("unknown option {} (use -- before file names that start with -)", plain(&fname))));
            }
        } else {
            files.push(a.clone());
        }
        i += 1;
    }
    if files.is_empty() {
        return Err(Err::Usage(format!("{} needs at least one file", sp.name)));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, value) in &opts {
        let target = if sp.name == "convert-audio" && key == "format" { "audio" } else { key.as_str() };
        if !sp.options.contains(&target) {
            return Err(Err::Usage(format!("{} doesn't take --{}", sp.name, key)));
        }
        let (choices, aliases) = table(target);
        let Some(v) = norm_value(value, choices, aliases) else {
            return Err(Err::Usage(format!("bad value for --{}: {} (choose {})", key, plain(value), choices.join(", "))));
        };
        set_opt(&mut out, target, v);
    }
    Ok((sp, out, files))
}

pub fn check_files(files: &[OsString], kind: &str) -> (Vec<OsString>, Vec<(String, String)>) {
    let mut good = Vec::new();
    let mut bad = Vec::new();
    for f in files {
        let b = basename(f);
        let name = if b.is_empty() { lossy(f) } else { lossy(b) };
        let st = match fs::metadata(f) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                bad.push((name, "No such file".to_string()));
                continue;
            }
            Err(e) => {
                bad.push((name, e.raw_os_error().map(strerror).filter(|s| !s.is_empty()).unwrap_or_else(|| "Can't open".to_string())));
                continue;
            }
        };
        if !st.file_type().is_file() {
            bad.push((name, "Not a regular file".to_string()));
            continue;
        }
        if let Some(t) = guess_type(&lossy(f)) {
            if !kind_types(kind).iter().any(|p| t.starts_with(p)) {
                bad.push((name, kind_refusal(kind).to_string()));
                continue;
            }
        }
        good.push(f.clone());
    }
    (good, bad)
}

fn graphical() -> bool {
    env_nonempty("DISPLAY").is_some() || env_nonempty("WAYLAND_DISPLAY").is_some()
}

fn dialog_tool() -> Option<(&'static str, OsString)> {
    if !graphical() {
        return None;
    }
    let de = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    let kde = de.split(':').any(|p| p == "KDE");
    let order = if kde { ["kdialog", "zenity"] } else { ["zenity", "kdialog"] };
    for t in order {
        if let Some(p) = which(t) {
            return Some((t, p));
        }
    }
    None
}

struct Field {
    key: &'static str,
    label: &'static str,
    prompt: String,
    kde: bool,
    options: Vec<(String, String)>,
    default: String,
}

fn ask(title: &str, heading: &str, ok: &str, fields: &[Field]) -> R<Vec<(String, String)>> {
    let Some((kind, path)) = dialog_tool() else { return Ok(fields.iter().map(|f| (f.key.to_string(), f.default.clone())).collect()) };
    let mut answers = Vec::new();
    if kind == "kdialog" {
        for f in fields {
            if !f.kde {
                answers.push((f.key.to_string(), f.default.clone()));
                continue;
            }
            let mut cmd = vec![path.clone(), os("--title"), os(title), os("--ok-label"), os(ok), os("--radiolist"), os(&f.prompt)];
            for (value, label) in &f.options {
                cmd.extend([os(value), os(label), os(if *value == f.default { "on" } else { "off" })]);
            }
            let (code, out) = quiet(&cmd, None)?;
            if code != 0 {
                return Err(Err::Cancelled);
            }
            let v = strip(&out).to_string();
            let v = if f.options.iter().any(|(k, _)| *k == v) { v } else { f.default.clone() };
            answers.push((f.key.to_string(), v));
        }
        return Ok(answers);
    }
    let mut cmd = vec![path, os("--forms"), os("--title"), os(title), os("--text"), os(heading), os("--ok-label"), os(ok), os("--separator"), os("|")];
    for f in fields {
        let mut labels: Vec<&str> = f.options.iter().filter(|(v, _)| *v == f.default).map(|(_, l)| l.as_str()).collect();
        labels.extend(f.options.iter().filter(|(v, _)| *v != f.default).map(|(_, l)| l.as_str()));
        cmd.extend([os("--add-combo"), os(f.label), os("--combo-values"), os(&labels.join("|"))]);
    }
    let (code, out) = quiet(&cmd, None)?;
    if code != 0 {
        return Err(Err::Cancelled);
    }
    let trimmed = out.trim_end_matches('\n');
    let values: Vec<&str> = trimmed.split('|').collect();
    for (idx, f) in fields.iter().enumerate() {
        let got = values.get(idx).map(|v| strip(v)).unwrap_or("");
        let v = f.options.iter().rev().find(|(_, l)| l == got).map(|(v, _)| v.clone()).unwrap_or_else(|| f.default.clone());
        answers.push((f.key.to_string(), v));
    }
    Ok(answers)
}

fn subject(files: &[OsString], kind: &str) -> String {
    if files.len() == 1 {
        return format!("“{}”", plain(&lossy(basename(&files[0]))));
    }
    format!("{} {}", files.len(), nouns(kind))
}

fn choose_options(sp: &Spec, opts: Vec<(String, String)>, files: &[OsString]) -> R<Vec<(String, String)>> {
    let what = subject(files, sp.kind);
    let mut fields = Vec::new();
    let (title, ok) = match sp.name {
        "convert" => {
            let formats = available_formats()?;
            let has = |k: &str| opts.iter().any(|(x, _)| x == k);
            if has("format") && !formats.contains(&opt(&opts, "format")) {
                let label = IMAGE_FORMATS.iter().find(|f| f.0 == opt(&opts, "format")).map(|f| f.2).unwrap_or("");
                return Err(Err::Failed(format!("This system can't write {label} images")));
            }
            if !has("format") {
                fields.push(Field {
                    key: "format",
                    label: "Format",
                    prompt: format!("Convert {what} to:"),
                    kde: true,
                    options: formats.iter().map(|k| (k.to_string(), IMAGE_FORMATS.iter().find(|f| f.0 == *k).map(|f| f.2).unwrap_or("").to_string())).collect(),
                    default: formats.first().copied().unwrap_or("jpeg").to_string(),
                });
            }
            if !has("size") {
                fields.push(Field {
                    key: "size",
                    label: "Image Size",
                    prompt: "Image size:".to_string(),
                    kde: true,
                    options: SIZES.iter().map(|s| (s.0.to_string(), s.2.to_string())).collect(),
                    default: "actual".to_string(),
                });
            }
            if !has("metadata") {
                fields.push(Field {
                    key: "metadata",
                    label: "Metadata",
                    prompt: "Metadata:".to_string(),
                    kde: false,
                    options: vec![("keep".to_string(), "Preserve Metadata".to_string()), ("strip".to_string(), "Remove Metadata".to_string())],
                    default: "keep".to_string(),
                });
            }
            ("Convert Image", "Convert")
        }
        "encode" => {
            if !opts.iter().any(|(x, _)| x == "quality") {
                fields.push(Field {
                    key: "quality",
                    label: "Setting",
                    prompt: format!("Encode {what} for sharing as:"),
                    kde: true,
                    options: vec![("720p".to_string(), "720p (HD)".to_string()), ("1080p".to_string(), "1080p (Full HD)".to_string())],
                    default: "1080p".to_string(),
                });
            }
            ("Encode Media", "Encode")
        }
        "convert-audio" => {
            if !opts.iter().any(|(x, _)| x == "audio") {
                fields.push(Field {
                    key: "audio",
                    label: "Format",
                    prompt: format!("Convert {what} to:"),
                    kde: true,
                    options: vec![("m4a".to_string(), "M4A (AAC)".to_string()), ("mp3".to_string(), "MP3".to_string())],
                    default: "m4a".to_string(),
                });
            }
            ("Convert Audio", "Convert")
        }
        _ => return Ok(opts),
    };
    let mut opts = opts;
    if !fields.is_empty() {
        for (k, v) in ask(title, &format!("{ok} {what}"), ok, &fields)? {
            set_opt(&mut opts, &k, v);
        }
    }
    Ok(opts)
}

struct Notifier {
    icon: &'static str,
    bin: Option<OsString>,
    replace: bool,
}

impl Notifier {
    fn new(icon: &'static str) -> R<Notifier> {
        let bin = which("notify-send");
        let mut replace = false;
        if let Some(b) = &bin {
            let (_, out) = quiet(&[b.clone(), os("--help")], Some(5.0))?;
            replace = out.contains("--print-id") && out.contains("--replace-id");
        }
        Ok(Notifier { icon, bin, replace })
    }

    fn send(&self, summary: &str, body: &str, replace_id: Option<i64>, error: bool) -> R<Option<i64>> {
        if error || self.bin.is_none() {
            let tail = if body.is_empty() { String::new() } else { format!(" - {}", plain(body)) };
            errln(&format!("{PROG}: {}{}", plain(summary), tail));
        }
        let Some(b) = &self.bin else { return Ok(None) };
        let mut cmd = vec![b.clone(), os("-a"), os(APP_NAME), os("-i"), os(self.icon)];
        if self.replace {
            cmd.push(os("--print-id"));
            if let Some(id) = replace_id.filter(|i| *i != 0) {
                cmd.extend([os("--replace-id"), os(&id.to_string())]);
            }
        }
        cmd.extend([os("--"), os(&plain(summary)), os(&plain(body))]);
        let (code, out) = quiet(&cmd, Some(10.0))?;
        let t = out.trim_start_matches(is_space);
        let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
        Ok(if code == 0 && self.replace && !digits.is_empty() { digits.parse().ok() } else { None })
    }
}

fn name_list(paths: &[OsString]) -> String {
    let mut names: Vec<String> = paths.iter().take(LIST_LIMIT).map(|p| format!("“{}”", plain(&lossy(basename(p))))).collect();
    if paths.len() > LIST_LIMIT {
        names.push(format!("and {} more", paths.len() - LIST_LIMIT));
    }
    names.join(", ")
}

fn failure_body(failures: &[(String, String)]) -> String {
    let (name, msg) = &failures[0];
    let mut body = format!("{}: {}", plain(name), plain(msg));
    if failures.len() > 1 {
        body.push_str(&format!(" (and {} more)", failures.len() - 1));
    }
    body
}

fn err_text(e: &Err) -> String {
    e.message()
}

fn process(sp: &Spec, opts: &[(String, String)], files: &[OsString], notifier: &Notifier) -> R<(Vec<OsString>, Vec<(String, String)>)> {
    if sp.name == "create-pdf" {
        return Ok((vec![create_pdf(files)?], Vec::new()));
    }
    let mut outputs = Vec::new();
    let mut failures = Vec::new();
    let mut progress: Option<i64> = None;
    for (idx, p) in files.iter().enumerate() {
        if let Some(busy) = sp.busy {
            let what = if files.len() == 1 { subject(std::slice::from_ref(p), sp.kind) } else { format!("{} of {}", idx + 1, files.len()) };
            progress = notifier.send(&format!("{busy} {what}…"), "This may take a while.", progress, false)?.or(progress);
        }
        let r = match sp.name {
            "rotate-left" => rotate(p, -90),
            "rotate-right" => rotate(p, 90),
            "convert" => convert_image(p, opts),
            "remove-metadata" => remove_metadata(p),
            "encode" => encode_video(p, opts),
            "make-gif" => make_gif(p),
            _ => convert_audio(p, opts),
        };
        match r {
            Ok(o) => outputs.push(o),
            Err(e @ (Err::Failed(_) | Err::Os(_))) => failures.push((lossy(basename(p)), err_text(&e))),
            Err(e) => return Err(e),
        }
    }
    with(|s| s.progress = progress);
    Ok((outputs, failures))
}

fn report(sp: &Spec, files: &[OsString], total: usize, outputs: &[OsString], failures: &[(String, String)], notifier: &Notifier) -> R<()> {
    let progress = with(|s| s.progress);
    if !failures.is_empty() {
        let summary = if total == 1 {
            format!("Couldn't {} “{}”", sp.verb, plain(&failures[0].0))
        } else if sp.name == "create-pdf" {
            format!("Couldn't {} these {}", sp.verb, nouns(sp.kind))
        } else {
            format!("Couldn't {} {} of {} {}", sp.verb, failures.len(), total, nouns(sp.kind))
        };
        notifier.send(&summary, &failure_body(failures), progress, true)?;
        return Ok(());
    }
    if sp.quiet {
        return Ok(());
    }
    if sp.name == "create-pdf" {
        notifier.send(sp.done, &name_list(outputs), progress, false)?;
        return Ok(());
    }
    notifier.send(&format!("{} {}", sp.done, subject(files, sp.kind)), &name_list(outputs), progress, false)?;
    Ok(())
}

fn body(sp: &'static Spec, opts: Vec<(String, String)>, files: Vec<OsString>) -> R<i32> {
    let notifier = Notifier::new(sp.icon)?;
    let (good, bad) = check_files(&files, sp.kind);
    if !bad.is_empty() && (sp.name == "create-pdf" || good.is_empty()) {
        report(sp, &[], files.len(), &[], &bad, &notifier)?;
        return Ok(1);
    }
    let mut opts = match choose_options(sp, opts, &good) {
        Ok(o) => o,
        Err(Err::Cancelled) => {
            errln(&format!("{PROG}: cancelled"));
            return Ok(1);
        }
        Err(e) => return Err(e),
    };
    let first = available_formats()?.first().copied().unwrap_or("jpeg");
    for (key, default) in [("format", first), ("size", "actual"), ("metadata", "keep"), ("quality", "1080p"), ("audio", "m4a")] {
        if sp.options.contains(&key) && !opts.iter().any(|(k, _)| k == key) {
            opts.push((key.to_string(), default.to_string()));
        }
    }
    let (outputs, failures) = match process(sp, &opts, &good, &notifier) {
        Ok(r) => r,
        Err(e @ (Err::Failed(_) | Err::Os(_) | Err::Value(_))) => {
            let first = natural_sorted(&good).first().map(|g| lossy(basename(g))).unwrap_or_default();
            (Vec::new(), vec![(first, err_text(&e))])
        }
        Err(e) => return Err(e),
    };
    check_signal()?;
    let mut all = bad;
    all.extend(failures);
    {
        let mut o = io::stdout().lock();
        for p in &outputs {
            let _ = o.write_all(p.as_bytes());
            let _ = o.write_all(b"\n");
        }
        let _ = o.flush();
    }
    report(sp, &good, files.len(), &outputs, &all, &notifier)?;
    Ok(if all.is_empty() { 0 } else { 1 })
}

fn real_main() -> i32 {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (sp, opts, files) = match parse_args(&argv) {
        Ok(r) => r,
        Err(e) => {
            errln(&format!("{PROG}: {}", e.message()));
            return 2;
        }
    };
    install_signals();
    let res = body(sp, opts, files);
    cleanup();
    match res {
        Ok(code) => code,
        Err(Err::Interrupted(sig)) => {
            errln(&format!("{PROG}: interrupted"));
            128 + sig
        }
        Err(e) => {
            errln(&format!("{PROG}: {}", plain(&e.message())));
            1
        }
    }
}

fn main() {
    let code = real_main();
    let _ = io::stdout().flush();
    std::process::exit(code);
}

fn errln(s: &str) {
    let mut e = io::stderr().lock();
    let _ = e.write_all(s.as_bytes());
    let _ = e.write_all(b"\n");
}
