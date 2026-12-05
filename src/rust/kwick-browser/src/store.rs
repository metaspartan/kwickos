use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::cell::Cell;
use std::path::Path;

use crate::urlx::Entry;

pub struct Store {
    db: Connection,
    bookmarks_rev: Cell<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bookmark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub folder: String,
    pub added: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: i64,
    pub last_visit: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SitePerm {
    pub origin: String,
    pub kind: String,
    pub decision: String,
}

const FILE_PRAGMAS: &str = "
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
PRAGMA temp_store=MEMORY;
PRAGMA cache_size=-8000;
PRAGMA mmap_size=33554432;
";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS history(id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT NOT NULL DEFAULT '', visits INTEGER NOT NULL DEFAULT 0, last_visit INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS history_last ON history(last_visit DESC);
CREATE INDEX IF NOT EXISTS history_visits ON history(visits DESC, last_visit DESC);
CREATE INDEX IF NOT EXISTS history_title ON history(title);
CREATE TABLE IF NOT EXISTS bookmarks(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL DEFAULT '', folder TEXT NOT NULL DEFAULT '', added INTEGER NOT NULL DEFAULT 0, UNIQUE(url, folder));
CREATE INDEX IF NOT EXISTS bookmarks_url ON bookmarks(url);
CREATE INDEX IF NOT EXISTS bookmarks_folder ON bookmarks(folder, added, id);
CREATE TABLE IF NOT EXISTS site_perms(origin TEXT NOT NULL, kind TEXT NOT NULL, decision TEXT NOT NULL, PRIMARY KEY(origin, kind));
CREATE TABLE IF NOT EXISTS site_zoom(host TEXT PRIMARY KEY, level REAL NOT NULL);
CREATE TABLE IF NOT EXISTS agents(agent TEXT PRIMARY KEY, decision TEXT NOT NULL, js INTEGER NOT NULL DEFAULT 0);
";

fn hidden(url: &str) -> bool {
    url.starts_with("kwick:") || url.starts_with("about:") || url.starts_with("data:") || url.starts_with("blob:") || url.starts_with("view-source:")
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Store> {
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        db.execute_batch(FILE_PRAGMAS)?;
        db.execute_batch(SCHEMA)?;
        Ok(Store { db, bookmarks_rev: Cell::new(0) })
    }

    pub fn memory() -> Store {
        let db = Connection::open_in_memory().expect("in-memory sqlite");
        db.execute_batch("PRAGMA temp_store=MEMORY;").expect("pragmas");
        db.execute_batch(SCHEMA).expect("schema");
        Store { db, bookmarks_rev: Cell::new(0) }
    }

    pub fn bookmarks_rev(&self) -> u64 {
        self.bookmarks_rev.get()
    }

    pub fn record_visit(&self, url: &str, title: &str, now: i64) {
        if hidden(url) || url.is_empty() {
            return;
        }
        let _ = self.db.execute(
            "INSERT INTO history(url, title, visits, last_visit) VALUES(?1, ?2, 1, ?3)
             ON CONFLICT(url) DO UPDATE SET visits = visits + 1, last_visit = ?3, title = CASE WHEN ?2 = '' THEN title ELSE ?2 END",
            params![url, title, now],
        );
    }

    pub fn set_title(&self, url: &str, title: &str) {
        if title.is_empty() || hidden(url) {
            return;
        }
        let _ = self.db.execute("UPDATE history SET title = ?2 WHERE url = ?1", params![url, title]);
        let _ = self.db.execute("UPDATE bookmarks SET title = ?2 WHERE url = ?1 AND title = ''", params![url, title]);
    }

    pub fn candidates(&self, query: &str, limit: usize) -> Vec<Entry> {
        let like = format!("%{}%", query.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut out = Vec::new();
        let sql = "SELECT h.url, h.title, h.visits, h.last_visit, EXISTS(SELECT 1 FROM bookmarks b WHERE b.url = h.url)
                   FROM history h WHERE h.url LIKE ?1 ESCAPE '\\' OR h.title LIKE ?1 ESCAPE '\\'
                   ORDER BY h.visits DESC, h.last_visit DESC LIMIT ?2";
        if let Ok(mut st) = self.db.prepare_cached(sql) {
            if let Ok(rows) = st.query_map(params![like, limit as i64], |r| {
                Ok(Entry { url: r.get(0)?, title: r.get(1)?, visits: r.get(2)?, last_visit: r.get(3)?, bookmarked: r.get::<_, i64>(4)? != 0 })
            }) {
                out.extend(rows.flatten());
            }
        }
        let sql = "SELECT url, title FROM bookmarks b WHERE (b.url LIKE ?1 ESCAPE '\\' OR b.title LIKE ?1 ESCAPE '\\') AND NOT EXISTS (SELECT 1 FROM history h WHERE h.url = b.url) LIMIT ?2";
        if let Ok(mut st) = self.db.prepare_cached(sql) {
            if let Ok(rows) = st.query_map(params![like, limit as i64], |r| {
                Ok(Entry { url: r.get(0)?, title: r.get(1)?, visits: 0, last_visit: 0, bookmarked: true })
            }) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn top_sites(&self, n: usize) -> Vec<Visit> {
        let mut out: Vec<Visit> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Ok(mut st) = self.db.prepare_cached("SELECT url, title, visits, last_visit FROM history ORDER BY visits * 1.0 / (1 + (strftime('%s','now') - last_visit) / 604800.0) DESC LIMIT 200") {
            if let Ok(rows) = st.query_map([], |r| Ok(Visit { url: r.get(0)?, title: r.get(1)?, visits: r.get(2)?, last_visit: r.get(3)? })) {
                for v in rows.flatten() {
                    let h = crate::urlx::display_host(&v.url);
                    if h.is_empty() || !seen.insert(h) {
                        continue;
                    }
                    out.push(v);
                    if out.len() >= n {
                        break;
                    }
                }
            }
        }
        out
    }

    pub fn history(&self, query: &str, offset: usize, limit: usize) -> Vec<Visit> {
        let like = format!("%{}%", query.trim().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare_cached("SELECT url, title, visits, last_visit FROM history WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\' ORDER BY last_visit DESC LIMIT ?2 OFFSET ?3") {
            if let Ok(rows) = st.query_map(params![like, limit as i64, offset as i64], |r| Ok(Visit { url: r.get(0)?, title: r.get(1)?, visits: r.get(2)?, last_visit: r.get(3)? })) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn delete_history(&self, url: &str) {
        let _ = self.db.execute("DELETE FROM history WHERE url = ?1", params![url]);
    }

    pub fn clear_history_since(&self, since: i64) {
        let _ = self.db.execute("DELETE FROM history WHERE last_visit >= ?1", params![since]);
    }

    pub fn add_bookmark(&self, url: &str, title: &str, folder: &str, now: i64) -> bool {
        let ok = self
            .db
            .execute("INSERT OR IGNORE INTO bookmarks(url, title, folder, added) VALUES(?1, ?2, ?3, ?4)", params![url, title, folder, now])
            .map(|n| n > 0)
            .unwrap_or(false);
        if ok {
            self.bookmarks_rev.set(self.bookmarks_rev.get() + 1);
        }
        ok
    }

    pub fn remove_bookmark_url(&self, url: &str) {
        if self.db.execute("DELETE FROM bookmarks WHERE url = ?1", params![url]).unwrap_or(0) > 0 {
            self.bookmarks_rev.set(self.bookmarks_rev.get() + 1);
        }
    }

    pub fn remove_bookmark(&self, id: i64) {
        if self.db.execute("DELETE FROM bookmarks WHERE id = ?1", params![id]).unwrap_or(0) > 0 {
            self.bookmarks_rev.set(self.bookmarks_rev.get() + 1);
        }
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.db
            .prepare_cached("SELECT 1 FROM bookmarks WHERE url = ?1 LIMIT 1")
            .ok()
            .and_then(|mut st| st.query_row(params![url], |_| Ok(())).optional().ok().flatten())
            .is_some()
    }

    pub fn bookmarks(&self) -> Vec<Bookmark> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare_cached("SELECT id, url, title, folder, added FROM bookmarks ORDER BY folder, added, id") {
            if let Ok(rows) = st.query_map([], |r| Ok(Bookmark { id: r.get(0)?, url: r.get(1)?, title: r.get(2)?, folder: r.get(3)?, added: r.get(4)? })) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn import_bookmarks(&mut self, items: &[crate::import::Imported], now: i64) -> usize {
        let tx = match self.db.transaction() {
            Ok(t) => t,
            Err(_) => return 0,
        };
        let mut n = 0;
        for b in items {
            if b.url.is_empty() || hidden(&b.url) || b.url.starts_with("javascript:") || b.url.starts_with("place:") {
                continue;
            }
            let added = if b.added > 0 { b.added } else { now };
            if tx.execute("INSERT OR IGNORE INTO bookmarks(url, title, folder, added) VALUES(?1, ?2, ?3, ?4)", params![b.url, b.title, b.folder, added]).unwrap_or(0) > 0 {
                n += 1;
            }
        }
        if tx.commit().is_err() {
            return 0;
        }
        if n > 0 {
            self.bookmarks_rev.set(self.bookmarks_rev.get() + 1);
        }
        n
    }

    pub fn perm(&self, origin: &str, kind: &str) -> Option<String> {
        self.db.query_row("SELECT decision FROM site_perms WHERE origin = ?1 AND kind = ?2", params![origin, kind], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_perm(&self, origin: &str, kind: &str, decision: Option<&str>) {
        let _ = match decision {
            Some(d) => self.db.execute("INSERT OR REPLACE INTO site_perms(origin, kind, decision) VALUES(?1, ?2, ?3)", params![origin, kind, d]),
            None => self.db.execute("DELETE FROM site_perms WHERE origin = ?1 AND kind = ?2", params![origin, kind]),
        };
    }

    pub fn perms(&self) -> Vec<SitePerm> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare_cached("SELECT origin, kind, decision FROM site_perms ORDER BY origin, kind") {
            if let Ok(rows) = st.query_map([], |r| Ok(SitePerm { origin: r.get(0)?, kind: r.get(1)?, decision: r.get(2)? })) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn zoom(&self, host: &str) -> Option<f64> {
        if host.is_empty() {
            return None;
        }
        self.db.prepare_cached("SELECT level FROM site_zoom WHERE host = ?1").ok()?.query_row(params![host], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_zoom(&self, host: &str, level: f64) {
        if host.is_empty() {
            return;
        }
        let _ = if (level - 1.0).abs() < 0.001 {
            self.db.execute("DELETE FROM site_zoom WHERE host = ?1", params![host])
        } else {
            self.db.execute("INSERT OR REPLACE INTO site_zoom(host, level) VALUES(?1, ?2)", params![host, level])
        };
    }

    pub fn agent(&self, agent: &str) -> Option<(String, bool)> {
        self.db.query_row("SELECT decision, js FROM agents WHERE agent = ?1", params![agent], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0))).optional().ok().flatten()
    }

    pub fn set_agent(&self, agent: &str, decision: Option<&str>, js: bool) {
        let _ = match decision {
            Some(d) => self.db.execute("INSERT OR REPLACE INTO agents(agent, decision, js) VALUES(?1, ?2, ?3)", params![agent, d, js as i64]),
            None => self.db.execute("DELETE FROM agents WHERE agent = ?1", params![agent]),
        };
    }

    pub fn agents(&self) -> Vec<(String, String, bool)> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare_cached("SELECT agent, decision, js FROM agents ORDER BY agent") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0))) {
                out.extend(rows.flatten());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_ranks_history() {
        let s = Store::memory();
        s.record_visit("https://www.debian.org/", "Debian", 100);
        s.record_visit("https://www.debian.org/", "", 200);
        s.record_visit("https://kde.org/", "KDE", 150);
        s.record_visit("kwick:newtab", "New Tab", 150);
        let c = s.candidates("deb", 10);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].visits, 2);
        assert_eq!(c[0].title, "Debian");
        assert_eq!(c[0].last_visit, 200);
        assert_eq!(s.history("", 0, 10).len(), 2);
        assert_eq!(s.top_sites(5)[0].url, "https://www.debian.org/");
        s.delete_history("https://kde.org/");
        assert_eq!(s.history("", 0, 10).len(), 1);
        s.clear_history_since(0);
        assert!(s.history("", 0, 10).is_empty());
    }

    #[test]
    fn like_wildcards_are_literal() {
        let s = Store::memory();
        s.record_visit("https://a.example/x", "plain", 1);
        assert!(s.candidates("%", 10).is_empty());
        assert!(s.candidates("_", 10).is_empty());
    }

    #[test]
    fn bookmarks_roundtrip() {
        let mut s = Store::memory();
        assert_eq!(s.bookmarks_rev(), 0);
        assert!(s.add_bookmark("https://kde.org/", "KDE", "", 1));
        assert_eq!(s.bookmarks_rev(), 1);
        assert!(!s.add_bookmark("https://kde.org/", "KDE", "", 2));
        assert_eq!(s.bookmarks_rev(), 1);
        assert!(s.is_bookmarked("https://kde.org/"));
        let imp = vec![
            crate::import::Imported { url: "https://kde.org/".into(), title: "KDE".into(), folder: "Imported".into(), added: 5 },
            crate::import::Imported { url: "javascript:alert(1)".into(), title: "bad".into(), folder: "Imported".into(), added: 5 },
            crate::import::Imported { url: "https://rust-lang.org/".into(), title: "Rust".into(), folder: "Imported/Dev".into(), added: 0 },
        ];
        assert_eq!(s.import_bookmarks(&imp, 9), 2);
        assert_eq!(s.bookmarks_rev(), 2);
        assert_eq!(s.import_bookmarks(&imp, 9), 0);
        assert_eq!(s.bookmarks_rev(), 2);
        let all = s.bookmarks();
        assert_eq!(all.len(), 3);
        assert_eq!(all.iter().find(|b| b.url.contains("rust")).unwrap().added, 9);
        let c = s.candidates("rust", 5);
        assert!(c[0].bookmarked);
        s.remove_bookmark_url("https://kde.org/");
        assert_eq!(s.bookmarks_rev(), 3);
        assert!(!s.is_bookmarked("https://kde.org/"));
    }

    #[test]
    fn permissions_zoom_agents() {
        let s = Store::memory();
        s.set_perm("https://meet.example", "camera", Some("allow"));
        assert_eq!(s.perm("https://meet.example", "camera").as_deref(), Some("allow"));
        assert_eq!(s.perms().len(), 1);
        s.set_perm("https://meet.example", "camera", None);
        assert!(s.perm("https://meet.example", "camera").is_none());
        s.set_zoom("kde.org", 1.25);
        assert_eq!(s.zoom("kde.org"), Some(1.25));
        s.set_zoom("kde.org", 1.0);
        assert_eq!(s.zoom("kde.org"), None);
        s.set_agent("claude", Some("allow"), true);
        assert_eq!(s.agent("claude"), Some(("allow".into(), true)));
        assert_eq!(s.agents().len(), 1);
    }

    #[test]
    fn file_store_uses_wal_and_fast_queries() {
        let p = std::env::temp_dir().join(format!("kb-store-test-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let s = Store::open(&p).unwrap();
        let mode: String = s.db.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");
        for i in 0..500 {
            s.record_visit(&format!("https://site{i}.example.org/page/{i}"), &format!("Page {i}"), 1_700_000_000 + i);
        }
        let start = std::time::Instant::now();
        let c = s.candidates("site42", 20);
        let elapsed = start.elapsed();
        assert!(!c.is_empty());
        assert!(elapsed.as_millis() < 200, "took {:?}", elapsed);
        drop(s);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_file(p.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(p.with_extension("sqlite-shm"));
    }
}
