use crate::appstream::dep11_sources;
use crate::state::{cfg, warm};
use crate::util::*;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::sync::Arc;

pub const REFRESH_AGE: f64 = 3.0 * 86400.0;

pub fn apt_sources() -> Vec<(String, String, String)> {
    let mut res = Vec::new();
    for p in sorted(glob_in("/etc/apt/sources.list.d", "", ".sources")) {
        let text = match read_text(&p) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let mut stanzas: Vec<Vec<&str>> = vec![Vec::new()];
        for l in text.split('\n') {
            if strip(l).is_empty() {
                if !stanzas.last().map(|s| s.is_empty()).unwrap_or(true) {
                    stanzas.push(Vec::new());
                }
            } else if let Some(s) = stanzas.last_mut() {
                s.push(l);
            }
        }
        for st in stanzas {
            let mut f: HashMap<String, String> = HashMap::new();
            for l in st.iter().flat_map(|x| splitlines(x)) {
                if l.starts_with('#') || !l.contains(':') {
                    continue;
                }
                let (k, v) = l.split_once(':').unwrap_or((l, ""));
                f.insert(strip(k).to_lowercase(), strip(v).to_string());
            }
            let types = f.get("types").cloned().unwrap_or_else(|| "deb".into());
            if !split_ws(&types).contains(&"deb") || f.get("enabled").map(|s| s.as_str()) == Some("no") {
                continue;
            }
            let uris = f.get("uris").cloned().unwrap_or_default();
            let suites = f.get("suites").cloned().unwrap_or_default();
            let comps = f.get("components").cloned().unwrap_or_default();
            for u in split_ws(&uris) {
                for s in split_ws(&suites) {
                    for c in split_ws(&comps) {
                        res.push((u.to_string(), s.to_string(), c.to_string()));
                    }
                }
            }
        }
    }
    let mut lists = vec!["/etc/apt/sources.list".to_string()];
    lists.extend(sorted(glob_in("/etc/apt/sources.list.d", "", ".list")));
    for p in lists {
        let text = match read_text(&p) {
            Ok(t) => t,
            Err(_) => continue,
        };
        for l in splitlines(&text) {
            let l = l.split('#').next().unwrap_or("");
            let mut cleaned = String::new();
            let mut rest = l;
            while let Some(i) = rest.find('[') {
                match rest[i + 1..].find(']') {
                    Some(j) => {
                        cleaned.push_str(&rest[..i]);
                        rest = &rest[i + 1 + j + 1..];
                    }
                    None => break,
                }
            }
            cleaned.push_str(rest);
            let w = split_ws(&cleaned);
            if w.len() >= 4 && w[0] == "deb" {
                for c in &w[3..] {
                    res.push((w[1].to_string(), w[2].to_string(), c.to_string()));
                }
            }
        }
    }
    res
}

pub fn fetch(url: &str, dest: &str, timeout: u64) -> bool {
    kwick_nix_index::fetch::download_as(url, dest, timeout, "kwick-store").is_ok()
}

fn strip_scheme(u: &str) -> &str {
    u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")).unwrap_or(u)
}

pub fn src_name(uri: &str, suite: &str, comp: &str, ext: &str) -> (String, String) {
    let host = strip_scheme(uri).split('/').next().unwrap_or("").to_string();
    let raw = format!("{}_{}_{}", strip_scheme(uri).trim_end_matches('/').replace('/', "_"), suite, comp);
    let name: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
    (format!("{}{}", name, ext), host)
}

fn simple_tok(s: &str) -> bool {
    let s = dollar(s);
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn refresh_dep11(force: bool) -> Result<Obj, String> {
    let (files, _, kind) = dep11_sources();
    let d = join(&cfg().cache, "dep11");
    let pd = join(&cfg().cache, "pkgs");
    makedirs(&d).map_err(|e| format!("OSError: {}", e))?;
    makedirs(&pd).map_err(|e| format!("OSError: {}", e))?;
    let st = join(&d, ".stamp-live");
    if !force && is_file(&st) && now() - mtime_py(&st).unwrap_or(0.0) < REFRESH_AGE && (!files.is_empty() || kind == "system") {
        build_pkgs(false);
        let mut o = Obj::new();
        o.insert("dep11".into(), json!(if kind != "system" { "cached" } else { "system" }));
        o.insert("files".into(), json!(files.len()));
        return Ok(o);
    }
    let arch = deb_arch();
    let mut got = 0;
    let mut seen = HashSet::new();
    let sys_lists = !glob_in("/var/lib/apt/lists", "", "_Packages").is_empty();
    for (uri, suite, comp) in apt_sources() {
        if !(uri.starts_with("http://") || uri.starts_with("https://")) {
            continue;
        }
        let (name, host) = src_name(&uri, &suite, &comp, "");
        if seen.contains(&name) {
            continue;
        }
        seen.insert(name.clone());
        if !sys_lists {
            fetch(&format!("{}/dists/{}/{}/binary-{}/Packages.xz", uri.trim_end_matches('/'), suite, comp, arch), &join(&pd, &format!("{}.xz", name)), 90);
        }
        if kind == "system" || uri.contains("security") || suite.contains("security") || (!uri.contains("debian") && !host.contains("debian")) {
            continue;
        }
        let dest = join(&d, &format!("{}.yml.gz", name));
        let live = format!("https://appstream.debian.org/data/{}/{}/Components-{}.yml.gz", suite, comp, arch);
        if (host == "deb.debian.org" || host.ends_with(".debian.org")) && simple_tok(&suite) && simple_tok(&comp) && fetch(&live, &dest, 90) {
            got += 1;
        } else if fetch(&format!("{}/dists/{}/{}/dep11/Components-{}.yml.gz", uri.trim_end_matches('/'), suite, comp, arch), &dest, 90) {
            got += 1;
        }
    }
    fs::File::create(&st).map_err(|e| format!("OSError: {}", e))?;
    build_pkgs(true);
    let mut o = Obj::new();
    o.insert("dep11".into(), json!(if kind != "system" { "store" } else { "system" }));
    o.insert("files".into(), json!(got));
    Ok(o)
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Debug, Clone)]
pub enum VItem {
    L(Vec<i64>),
    N(usize, String),
}

fn vorder(c: char) -> i64 {
    if c == '~' {
        -1
    } else if c.is_alphabetic() {
        c as i64
    } else {
        c as i64 + 256
    }
}

fn vpart(s: &str) -> Vec<VItem> {
    let mut res = Vec::new();
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let st = i;
        while i < b.len() && !b[i].is_ascii_digit() {
            i += 1;
        }
        let a: Vec<i64> = b[st..i].iter().map(|c| vorder(*c)).chain(std::iter::once(0)).collect();
        let ns = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let n: String = b[ns..i].iter().collect();
        let t = n.trim_start_matches('0').to_string();
        res.push(VItem::L(a));
        res.push(VItem::N(t.len(), t));
    }
    res.push(VItem::L(vec![0]));
    res
}

pub type VKey = (i64, Vec<VItem>, Vec<VItem>);

pub fn vkey(v: &str) -> VKey {
    let (epoch, rest) = match v.split_once(':') {
        Some((a, b)) => (a, b),
        None => ("0", v),
    };
    let (up, rev) = match rest.rfind('-') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, "0"),
    };
    let e = strip(epoch).parse::<i64>().unwrap_or(0);
    (e, vpart(up), vpart(rev))
}

pub fn pkg_inputs() -> Vec<String> {
    let sys = sorted(glob_in("/var/lib/apt/lists", "", "_Packages"));
    if !sys.is_empty() {
        return sys;
    }
    sorted(glob_in(&join(&cfg().cache, "pkgs"), "", ".xz"))
}

fn read_maybe_xz(p: &str) -> Option<String> {
    let raw = fs::read(p).ok()?;
    if p.ends_with(".xz") {
        let mut out = Vec::new();
        let mut rd = std::io::BufReader::new(&raw[..]);
        lzma_rs::xz_decompress(&mut rd, &mut out).ok()?;
        Some(String::from_utf8_lossy(&out).into_owned())
    } else {
        Some(String::from_utf8_lossy(&raw).into_owned())
    }
}

pub fn build_pkgs(force: bool) {
    let files = pkg_inputs();
    if files.is_empty() {
        return;
    }
    let newest = files.iter().filter_map(|p| mtime_py(p)).fold(f64::MIN, f64::max);
    let tsv = &cfg().pkg_tsv;
    if !force && is_file(tsv) && mtime_py(tsv).unwrap_or(0.0) >= newest {
        return;
    }
    let mut best: HashMap<String, ([String; 8], VKey)> = HashMap::new();
    for p in &files {
        let suite = basename(p).to_string();
        let sec = suite.contains("security");
        let text = match read_maybe_xz(p) {
            Some(t) => t,
            None => continue,
        };
        for st in text.split("\n\n") {
            let mut fld: HashMap<&str, String> = HashMap::new();
            for l in st.split('\n') {
                if l.starts_with(' ') || l.starts_with('\t') || !l.contains(':') {
                    continue;
                }
                let (k, v) = l.split_once(':').unwrap_or((l, ""));
                if ["Package", "Version", "Section", "Installed-Size", "Size", "Homepage", "Description"].contains(&k) {
                    fld.insert(k, strip(v).to_string());
                }
            }
            let n = match fld.get("Package") {
                Some(n) if !n.is_empty() => n.clone(),
                _ => continue,
            };
            let g = |k: &str, d: &str| fld.get(k).cloned().unwrap_or_else(|| d.to_string());
            let origin = if sec { "security" } else if suite.to_lowercase().contains("kwick") { "kwickos" } else { "debian" };
            let row = [n.clone(), g("Version", ""), g("Section", ""), g("Installed-Size", "0"), g("Size", "0"), g("Homepage", ""), origin.to_string(), g("Description", "").replace('\t', " ")];
            let k = vkey(&row[1]);
            let replace = match best.get(&n) {
                None => true,
                Some(old) => k > old.1,
            };
            if replace {
                best.insert(n, (row, k));
            }
        }
    }
    let mut names: Vec<&String> = best.keys().collect();
    names.sort();
    let mut buf = String::new();
    for n in names {
        buf.push_str(&best[n].0.join("\t"));
        buf.push('\n');
    }
    let _ = write_atomic(tsv, &format!("{}.new", tsv), buf.as_bytes());
}

pub struct RawFile {
    pub data: Vec<u8>,
    pub low: Vec<u8>,
}

pub fn read_raw(path: &str) -> RawFile {
    let mut data = vec![b'\n'];
    match fs::File::open(path) {
        Ok(mut f) => {
            if f.read_to_end(&mut data).is_err() {
                return RawFile { data: Vec::new(), low: Vec::new() };
            }
        }
        Err(_) => return RawFile { data: Vec::new(), low: Vec::new() },
    }
    let low = data.to_ascii_lowercase();
    RawFile { data, low }
}

pub fn pkg_data() -> Arc<RawFile> {
    let p = cfg().pkg_tsv.clone();
    warm("pkgs", || stamp_key(&stamp(&[Some(&p)])), None, || read_raw(&p))
}

pub fn pkg_info(name: &str) -> Obj {
    let r = pkg_data();
    let mut o = Obj::new();
    if name.is_empty() || r.data.is_empty() {
        return o;
    }
    let mut needle = vec![b'\n'];
    needle.extend_from_slice(name.as_bytes());
    needle.push(b'\t');
    let i = match memchr::memmem::find(&r.data, &needle) {
        Some(i) => i,
        None => return o,
    };
    let e = memchr::memchr(b'\n', &r.data[i + 1..]).map(|x| i + 1 + x).unwrap_or(r.data.len());
    let line = String::from_utf8_lossy(&r.data[i + 1..e]).into_owned();
    let p: Vec<&str> = line.split('\t').collect();
    if p.len() < 8 {
        return o;
    }
    for (k, v) in ["Package", "Version", "Section", "Installed-Size", "Size", "Homepage", "Origin", "Description"].iter().zip(p.iter()) {
        o.insert((*k).to_string(), json!(v));
    }
    o
}

pub fn apt_available(name: &str) -> bool {
    if is_file(&cfg().pkg_tsv) {
        return !pkg_info(name).is_empty();
    }
    let r = run(&["apt-cache", "policy", name], 30, None);
    for l in r.out.split('\n') {
        let t = l.trim_start_matches(is_space);
        if let Some(rest) = t.strip_prefix("Candidate:") {
            let c = split_ws(rest);
            if let Some(c) = c.first() {
                return r.rc == 0 && *c != "(none)";
            }
        }
    }
    false
}

pub fn is_noise(name: &str) -> bool {
    const PRE: [&str; 16] = ["lib", "python3-", "golang-", "librust-", "node-", "ruby-", "r-cran-", "texlive-", "fonts-", "firmware-", "haskell-", "php-", "perl-", "gir1.2-", "linux-image-", "linux-headers-"];
    const SUF: [&str; 6] = ["-dev", "-dbg", "-doc", "-data", "-common", "-dbgsym"];
    let n = dollar(name);
    if PRE.iter().any(|p| n.starts_with(p)) || SUF.iter().any(|s| n.ends_with(s)) {
        return true;
    }
    let first_line = name.split('\n').next().unwrap_or("");
    first_line.contains("-l10n-") || first_line.contains("-locale-")
}

pub fn tsv_ranges(r: &RawFile, words: &[String], cap: usize) -> Vec<(usize, usize)> {
    let mut res = Vec::new();
    if r.data.is_empty() || words.is_empty() {
        return res;
    }
    let keys: Vec<Vec<u8>> = words.iter().map(|w| w.as_bytes().to_vec()).collect();
    let key = first_longest(&keys).to_vec();
    let finder = memchr::memmem::Finder::new(&key);
    let others: Vec<memchr::memmem::Finder> = keys.iter().filter(|k| **k != key).map(|k| memchr::memmem::Finder::new(k)).collect();
    let low = &r.low;
    let mut pos = 0usize;
    while res.len() < cap {
        if pos > low.len() {
            break;
        }
        let i = match finder.find(&low[pos..]) {
            Some(i) => pos + i,
            None => break,
        };
        let s = memchr::memrchr(b'\n', &low[..i]).map(|x| x + 1).unwrap_or(0);
        let e = memchr::memchr(b'\n', &low[i..]).map(|x| i + x).unwrap_or(low.len());
        pos = e + 1;
        let line = &low[s..e];
        if others.iter().all(|f| f.find(line).is_some()) && memchr::memchr_iter(b'\t', line).count() >= 7 {
            res.push((s, e));
        }
    }
    res
}

pub fn token_split(s: &str) -> Vec<&str> {
    s.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '+')).collect()
}

fn tok_prefix(desc_low: &str, w: &str) -> bool {
    token_split(desc_low).iter().any(|t| t.starts_with(w))
}

pub fn apt_cache_search(q: &str, have: &HashSet<String>, status: &HashMap<String, crate::ctx::Dpkg>, limit: usize) -> Vec<Obj> {
    let ql = q.to_lowercase();
    let words: Vec<String> = split_ws(&ql).into_iter().map(|s| s.to_string()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let r = pkg_data();
    let mut res: Vec<(u8, usize, Obj)> = Vec::new();
    let rr = tsv_ranges(&r, &words, 4000);
    for (s, e) in rr {
        let line = String::from_utf8_lossy(&r.data[s..e]);
        let p: Vec<&str> = line.split('\t').collect();
        let name = p[0];
        if have.contains(name) || (is_noise(name) && !name.starts_with(q)) {
            continue;
        }
        let owned;
        let low: &str = if r.data[s..e].is_ascii() {
            let l = std::str::from_utf8(&r.low[s..e]).unwrap_or("");
            l.split('\t').nth(7).unwrap_or("")
        } else {
            owned = p[7].to_lowercase();
            &owned
        };
        if !words.iter().all(|w| name.contains(w.as_str()) || tok_prefix(low, w)) {
            continue;
        }
        let rank = if name == q {
            0
        } else if name.starts_with(q) {
            1
        } else if name.contains(q) {
            2
        } else {
            3
        };
        let mut o = Obj::new();
        o.insert("key".into(), json!(format!("apt:{}", name)));
        o.insert("src".into(), json!("apt"));
        o.insert("id".into(), json!(name));
        o.insert("pkg".into(), json!(name));
        o.insert("name".into(), json!(name));
        o.insert("summary".into(), json!(p[7]));
        o.insert("icon".into(), json!("theme:package-x-generic"));
        o.insert("ver".into(), json!(p[1]));
        o.insert("installed".into(), json!(status.contains_key(name)));
        o.insert("plain".into(), json!(true));
        o.insert("origin".into(), json!(p[6]));
        res.push((rank, name.chars().count(), o));
    }
    res.sort_by_key(|x| (x.0, x.1));
    res.into_iter().take(limit).map(|x| x.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tsv_match_raw(r: &RawFile, words: &[String], cap: usize) -> Vec<Vec<String>> {
        tsv_ranges(r, words, cap).into_iter().map(|(s, e)| String::from_utf8_lossy(&r.data[s..e]).split('\t').map(|x| x.to_string()).collect()).collect()
    }

    #[test]
    fn debian_versions() {
        assert!(vkey("1.0-2") > vkey("1.0-1"));
        assert!(vkey("1.0~rc1") < vkey("1.0"));
        assert!(vkey("1:0.9") > vkey("2.0"));
        assert!(vkey("2.10") > vkey("2.9"));
        assert!(vkey("1.0a") > vkey("1.0"));
        assert!(vkey("1.0+b1") > vkey("1.0"));
        assert!(vkey("3.4.1-5") == vkey("3.4.1-5"));
        assert!(vkey("10") > vkey("9"));
    }

    #[test]
    fn noise_and_tokens() {
        assert!(is_noise("libfoo"));
        assert!(is_noise("foo-dev"));
        assert!(is_noise("foo-l10n-de"));
        assert!(!is_noise("htop"));
        assert_eq!(token_split("vi improved, text-editor"), vec!["vi", "improved", "", "text", "editor"]);
    }

    #[test]
    fn tsv_match_finds_rows_with_every_word() {
        let mut data = b"\nripgrep\t14\tutils\t1\t1\th\tdebian\tRecursively searches directories\nvim\t9\teditors\t1\t1\th\tdebian\tVi IMproved\n".to_vec();
        data.truncate(data.len());
        let r = RawFile { low: data.to_ascii_lowercase(), data };
        let m = tsv_match_raw(&r, &["improved".to_string(), "vi".to_string()], 10);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0][0], "vim");
        assert!(tsv_match_raw(&r, &["nothing".to_string()], 10).is_empty());
    }

    #[test]
    fn source_names() {
        let (n, h) = src_name("https://deb.debian.org/debian/", "trixie", "main", ".yml.gz");
        assert_eq!(n, "deb.debian.org_debian_trixie_main.yml.gz");
        assert_eq!(h, "deb.debian.org");
    }
}
