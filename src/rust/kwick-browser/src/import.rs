use rusqlite::Connection;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub url: String,
    pub title: String,
    pub folder: String,
    pub added: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Family {
    Firefox,
    Chromium,
}

#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    pub family: Family,
    pub browser: String,
    pub name: String,
    pub path: PathBuf,
}

impl Profile {
    pub fn label(&self) -> String {
        if self.name.is_empty() {
            self.browser.clone()
        } else {
            format!("{} \u{2014} {}", self.browser, self.name)
        }
    }
}

const FIREFOX_ROOTS: &[(&str, &str)] = &[
    ("Firefox", ".mozilla/firefox"),
    ("Firefox", ".config/mozilla/firefox"),
    ("Firefox", ".var/app/org.mozilla.firefox/.mozilla/firefox"),
    ("Firefox", ".var/app/org.mozilla.firefox/config/mozilla/firefox"),
    ("Firefox", "snap/firefox/common/.mozilla/firefox"),
    ("LibreWolf", ".librewolf"),
    ("LibreWolf", ".var/app/io.gitlab.librewolf-community/.librewolf"),
];

const CHROMIUM_ROOTS: &[(&str, &str)] = &[
    ("Chromium", ".config/chromium"),
    ("Chromium", ".var/app/org.chromium.Chromium/config/chromium"),
    ("Chromium", "snap/chromium/common/chromium"),
    ("Chrome", ".config/google-chrome"),
    ("Chrome", ".var/app/com.google.Chrome/config/google-chrome"),
    ("Brave", ".config/BraveSoftware/Brave-Browser"),
    ("Brave", ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"),
    ("Vivaldi", ".config/vivaldi"),
    ("Edge", ".config/microsoft-edge"),
];

fn ini_sections(text: &str) -> Vec<HashMap<String, String>> {
    let mut out: Vec<HashMap<String, String>> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') && l.ends_with(']') {
            let mut m = HashMap::new();
            m.insert("[section]".to_string(), l[1..l.len() - 1].to_string());
            out.push(m);
        } else if let Some((k, v)) = l.split_once('=') {
            if let Some(m) = out.last_mut() {
                m.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    out
}

pub fn firefox_profiles(root: &Path, browser: &str) -> Vec<Profile> {
    let mut out = Vec::new();
    let text = match fs::read_to_string(root.join("profiles.ini")) {
        Ok(t) => t,
        Err(_) => return out,
    };
    for s in ini_sections(&text) {
        if !s.get("[section]").map(|n| n.starts_with("Profile")).unwrap_or(false) {
            continue;
        }
        let Some(p) = s.get("Path") else { continue };
        let rel = s.get("IsRelative").map(|v| v == "1").unwrap_or(true);
        let path = if rel { root.join(p) } else { PathBuf::from(p) };
        if path.join("places.sqlite").is_file() {
            out.push(Profile { family: Family::Firefox, browser: browser.to_string(), name: s.get("Name").cloned().unwrap_or_default(), path });
        }
    }
    out
}

pub fn chromium_profiles(root: &Path, browser: &str) -> Vec<Profile> {
    let mut out = Vec::new();
    let names: HashMap<String, String> = fs::read_to_string(root.join("Local State"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.pointer("/profile/info_cache").and_then(|c| c.as_object()).cloned())
        .map(|m| m.into_iter().filter_map(|(k, v)| v.get("name").and_then(|n| n.as_str()).map(|n| (k, n.to_string()))).collect())
        .unwrap_or_default();
    let mut dirs: Vec<PathBuf> = match fs::read_dir(root) {
        Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| p.join("Bookmarks").is_file()).collect(),
        Err(_) => return out,
    };
    dirs.sort();
    for d in dirs {
        let dn = d.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let name = names.get(&dn).cloned().unwrap_or(dn);
        out.push(Profile { family: Family::Chromium, browser: browser.to_string(), name, path: d });
    }
    out
}

pub fn discover(home: &Path) -> Vec<Profile> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (b, r) in FIREFOX_ROOTS {
        for p in firefox_profiles(&home.join(r), b) {
            if seen.insert(p.path.clone()) {
                out.push(p);
            }
        }
    }
    for (b, r) in CHROMIUM_ROOTS {
        for p in chromium_profiles(&home.join(r), b) {
            if seen.insert(p.path.clone()) {
                out.push(p);
            }
        }
    }
    out
}

fn copy_places(profile: &Path) -> std::io::Result<PathBuf> {
    let tmp = std::env::temp_dir().join(format!("kwick-browser-import-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    fs::create_dir_all(&tmp)?;
    fs::copy(profile.join("places.sqlite"), tmp.join("places.sqlite"))?;
    let wal = profile.join("places.sqlite-wal");
    if wal.is_file() {
        fs::copy(wal, tmp.join("places.sqlite-wal"))?;
    }
    Ok(tmp)
}

pub fn read_firefox(profile: &Path, prefix: &str) -> Result<Vec<Imported>, String> {
    let tmp = copy_places(profile).map_err(|e| format!("cannot copy places.sqlite: {e}"))?;
    let res = read_firefox_db(&tmp.join("places.sqlite"), prefix);
    let _ = fs::remove_dir_all(&tmp);
    res
}

fn read_firefox_db(db: &Path, prefix: &str) -> Result<Vec<Imported>, String> {
    let c = Connection::open(db).map_err(|e| e.to_string())?;
    struct Row {
        id: i64,
        kind: i64,
        parent: i64,
        title: String,
        added: i64,
        guid: String,
        url: Option<String>,
    }
    let mut st = c
        .prepare("SELECT b.id, b.type, b.parent, COALESCE(b.title, ''), COALESCE(b.dateAdded, 0), COALESCE(b.guid, ''), p.url FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id = b.fk ORDER BY b.parent, b.position, b.id")
        .map_err(|e| format!("not a Firefox bookmarks database: {e}"))?;
    let rows: Vec<Row> = st
        .query_map([], |r| Ok(Row { id: r.get(0)?, kind: r.get(1)?, parent: r.get(2)?, title: r.get(3)?, added: r.get(4)?, guid: r.get(5)?, url: r.get(6)? }))
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();
    let mut folders: HashMap<i64, (i64, String, String)> = HashMap::new();
    for r in &rows {
        if r.kind == 2 {
            folders.insert(r.id, (r.parent, r.title.clone(), r.guid.clone()));
        }
    }
    let root_name = |guid: &str| -> Option<Option<&'static str>> {
        match guid {
            "root________" => Some(None),
            "menu________" => Some(Some("Menu")),
            "toolbar_____" => Some(Some("Toolbar")),
            "unfiled_____" => Some(Some("Other")),
            "mobile______" => Some(Some("Mobile")),
            "tags________" => Some(Some("\0tags")),
            _ => None,
        }
    };
    let path_of = |mut id: i64| -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        for _ in 0..64 {
            let Some((parent, title, guid)) = folders.get(&id) else { break };
            match root_name(guid) {
                Some(Some("\0tags")) => return None,
                Some(Some(n)) => {
                    parts.push(n.to_string());
                    break;
                }
                Some(None) => break,
                None => parts.push(title.clone()),
            }
            id = *parent;
        }
        parts.push(prefix.to_string());
        parts.reverse();
        Some(parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/"))
    };
    let mut out = Vec::new();
    for r in rows {
        if r.kind != 1 {
            continue;
        }
        let Some(url) = r.url else { continue };
        if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://") || url.starts_with("ftp://")) {
            continue;
        }
        let Some(folder) = path_of(r.parent) else { continue };
        out.push(Imported { url, title: r.title, folder, added: r.added / 1_000_000 });
    }
    Ok(out)
}

fn walk_chromium(node: &serde_json::Value, path: &str, out: &mut Vec<Imported>) {
    match node.get("type").and_then(|t| t.as_str()) {
        Some("url") => {
            let url = node.get("url").and_then(|u| u.as_str()).unwrap_or_default();
            if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://")) {
                return;
            }
            let added = node.get("date_added").and_then(|d| d.as_str()).and_then(|d| d.parse::<i64>().ok()).map(|us| us / 1_000_000 - 11_644_473_600).filter(|t| *t > 0).unwrap_or(0);
            out.push(Imported { url: url.to_string(), title: node.get("name").and_then(|n| n.as_str()).unwrap_or_default().to_string(), folder: path.to_string(), added });
        }
        Some("folder") => {
            let name = node.get("name").and_then(|n| n.as_str()).unwrap_or_default();
            let sub = if name.is_empty() { path.to_string() } else { format!("{path}/{name}") };
            for c in node.get("children").and_then(|c| c.as_array()).into_iter().flatten() {
                walk_chromium(c, &sub, out);
            }
        }
        _ => {}
    }
}

pub fn read_chromium_json(text: &str, prefix: &str) -> Result<Vec<Imported>, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not a Chromium Bookmarks file: {e}"))?;
    let roots = v.get("roots").and_then(|r| r.as_object()).ok_or("not a Chromium Bookmarks file: no roots")?;
    let mut out = Vec::new();
    for (key, label) in [("bookmark_bar", "Bookmarks Bar"), ("other", "Other"), ("synced", "Mobile")] {
        if let Some(node) = roots.get(key) {
            for c in node.get("children").and_then(|c| c.as_array()).into_iter().flatten() {
                walk_chromium(c, &format!("{prefix}/{label}"), &mut out);
            }
        }
    }
    Ok(out)
}

pub fn read_profile(p: &Profile) -> Result<Vec<Imported>, String> {
    let prefix = format!("Imported from {}", p.browser);
    match p.family {
        Family::Firefox => read_firefox(&p.path, &prefix),
        Family::Chromium => {
            let t = fs::read_to_string(p.path.join("Bookmarks")).map_err(|e| e.to_string())?;
            read_chromium_json(&t, &prefix)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kb-import-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_places(dir: &Path) {
        let c = Connection::open(dir.join("places.sqlite")).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT);
             CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, position INTEGER, title TEXT, dateAdded INTEGER, guid TEXT);
             INSERT INTO moz_places VALUES(1,'https://kde.org/','KDE'),(2,'https://rust-lang.org/','Rust'),(3,'place:sort=8','smart'),(4,'https://tagged.example/','t'),(5,'javascript:void(0)','js');
             INSERT INTO moz_bookmarks VALUES(1,2,NULL,0,0,'','0','root________');
             INSERT INTO moz_bookmarks VALUES(2,2,NULL,1,0,'menu','0','menu________');
             INSERT INTO moz_bookmarks VALUES(3,2,NULL,1,1,'toolbar','0','toolbar_____');
             INSERT INTO moz_bookmarks VALUES(4,2,NULL,1,2,'tags','0','tags________');
             INSERT INTO moz_bookmarks VALUES(5,2,NULL,3,0,'Dev','0','devfolder001');
             INSERT INTO moz_bookmarks VALUES(6,1,1,3,1,'KDE Community',1700000000000000,'bm0000000001');
             INSERT INTO moz_bookmarks VALUES(7,1,2,5,0,'Rust',1700000000000000,'bm0000000002');
             INSERT INTO moz_bookmarks VALUES(8,1,3,2,0,'Smart',0,'bm0000000003');
             INSERT INTO moz_bookmarks VALUES(9,2,NULL,4,0,'mytag','0','tag000000001');
             INSERT INTO moz_bookmarks VALUES(10,1,4,9,0,'',0,'bm0000000004');
             INSERT INTO moz_bookmarks VALUES(11,1,5,2,1,'JS',0,'bm0000000005');",
        )
        .unwrap();
    }

    #[test]
    fn finds_and_reads_firefox_profiles() {
        let home = tmpdir("ff");
        let root = home.join(".mozilla/firefox");
        let prof = root.join("abcd.default-esr");
        fs::create_dir_all(&prof).unwrap();
        fs::create_dir_all(root.join("empty.profile")).unwrap();
        fs::write(root.join("profiles.ini"), "[General]\nStartWithLastProfile=1\n\n[Profile0]\nName=default-esr\nIsRelative=1\nPath=abcd.default-esr\nDefault=1\n\n[Profile1]\nName=empty\nIsRelative=1\nPath=empty.profile\n\n[Install4F96D1932A9F858E]\nDefault=abcd.default-esr\n").unwrap();
        make_places(&prof);
        let found = discover(&home);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].family, Family::Firefox);
        assert_eq!(found[0].label(), "Firefox \u{2014} default-esr");
        let items = read_profile(&found[0]).unwrap();
        assert_eq!(
            items,
            vec![
                Imported { url: "https://kde.org/".into(), title: "KDE Community".into(), folder: "Imported from Firefox/Toolbar".into(), added: 1_700_000_000 },
                Imported { url: "https://rust-lang.org/".into(), title: "Rust".into(), folder: "Imported from Firefox/Toolbar/Dev".into(), added: 1_700_000_000 },
            ]
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn reads_chromium_bookmarks() {
        let home = tmpdir("cr");
        let root = home.join(".config/chromium");
        fs::create_dir_all(root.join("Default")).unwrap();
        fs::create_dir_all(root.join("Profile 1")).unwrap();
        fs::create_dir_all(root.join("System Profile")).unwrap();
        fs::write(root.join("Local State"), r#"{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}"#).unwrap();
        let bm = r#"{"checksum":"x","roots":{
            "bookmark_bar":{"type":"folder","name":"Bookmarks bar","children":[
                {"type":"url","name":"Debian","url":"https://www.debian.org/","date_added":"13345000000000000"},
                {"type":"folder","name":"Docs","children":[{"type":"url","name":"MDN","url":"https://developer.mozilla.org/"}]},
                {"type":"url","name":"bad","url":"chrome://settings"}]},
            "other":{"type":"folder","name":"Other bookmarks","children":[{"type":"url","name":"KDE","url":"https://kde.org/"}]},
            "synced":{"type":"folder","name":"Mobile bookmarks","children":[]}},"version":1}"#;
        fs::write(root.join("Default/Bookmarks"), bm).unwrap();
        fs::write(root.join("Profile 1/Bookmarks"), r#"{"roots":{}}"#).unwrap();
        let found = discover(&home);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].label(), "Chromium \u{2014} Personal");
        assert_eq!(found[1].label(), "Chromium \u{2014} Work");
        let items = read_profile(&found[0]).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].folder, "Imported from Chromium/Bookmarks Bar");
        assert_eq!(items[0].added, 13345000000000000 / 1_000_000 - 11_644_473_600);
        assert_eq!(items[1].folder, "Imported from Chromium/Bookmarks Bar/Docs");
        assert_eq!(items[2].folder, "Imported from Chromium/Other");
        assert!(read_profile(&found[1]).unwrap().is_empty());
        assert!(read_chromium_json("nope", "x").is_err());
        let _ = fs::remove_dir_all(&home);
    }
}
