use gtk::glib;
use gtk::glib::translate::IntoGlib;
use std::cell::Cell;
use std::hash::{Hash, Hasher};
use webkit::prelude::*;

use crate::app::{now, shared};
use crate::blocker;

thread_local! {
    static GEN: Cell<u64> = const { Cell::new(0) };
}

fn list_path(id: &str) -> std::path::PathBuf {
    let d = crate::paths::data_dir().join("lists");
    let _ = std::fs::create_dir_all(&d);
    d.join(format!("{id}.txt"))
}

pub fn list_info(id: &str) -> Option<(u64, i64)> {
    let m = std::fs::metadata(list_path(id)).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    Some((m.len(), t))
}

fn sources() -> (Vec<String>, Vec<String>) {
    let sh = shared();
    let p = sh.prefs.borrow();
    let mut texts = vec![blocker::BUILTIN.to_string()];
    for id in &p.lists {
        if let Ok(t) = std::fs::read_to_string(list_path(id)) {
            texts.push(t);
        }
    }
    (texts, p.blocking_exceptions.clone())
}

fn store() -> webkit::UserContentFilterStore {
    let d = crate::paths::cache_dir().join("content-filters");
    let _ = std::fs::create_dir_all(&d);
    webkit::UserContentFilterStore::new(&d.to_string_lossy())
}

fn apply(filter: Option<webkit::UserContentFilter>) {
    let sh = shared();
    let on = sh.prefs.borrow().content_blocking;
    sh.normal.ucm.remove_all_filters();
    if let Some(p) = sh.private.borrow().as_ref() {
        p.ucm.remove_all_filters();
    }
    if on {
        if let Some(f) = &filter {
            sh.normal.ucm.add_filter(f);
            if let Some(p) = sh.private.borrow().as_ref() {
                p.ucm.add_filter(f);
            }
        }
    }
    sh.filter.replace(filter);
}

pub fn init() {
    rebuild();
    let sh = shared();
    let stale = {
        let p = sh.prefs.borrow();
        !p.lists.is_empty() && now() - p.lists_updated > 7 * 86400
    };
    if stale {
        glib::timeout_add_seconds_local_once(20, || update_lists(None));
    }
}

fn count_path(ident: &str) -> std::path::PathBuf {
    let d = crate::paths::cache_dir().join("content-filters");
    let _ = std::fs::create_dir_all(&d);
    d.join(format!("{ident}.count"))
}

fn read_rule_count(ident: &str) -> Option<usize> {
    std::fs::read_to_string(count_path(ident)).ok()?.trim().parse::<usize>().ok()
}

fn write_rule_count(ident: &str, rules: usize) {
    let _ = std::fs::write(count_path(ident), rules.to_string());
}

fn estimate_rules(texts: &[String]) -> usize {
    texts
        .iter()
        .flat_map(|t| t.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('['))
        .count()
}

pub fn rebuild() {
    let sh = shared();
    if !sh.prefs.borrow().content_blocking {
        sh.blocker_rules.set(0);
        apply(None);
        return;
    }
    let gen = GEN.with(|g| {
        g.set(g.get() + 1);
        g.get()
    });
    let (texts, exceptions) = sources();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    texts.hash(&mut h);
    exceptions.hash(&mut h);
    let ident = format!("kb-{:016x}", h.finish());
    let initial_rules = read_rule_count(&ident).unwrap_or_else(|| estimate_rules(&texts));
    sh.blocker_rules.set(initial_rules);
    glib::spawn_future_local(async move {
        let st = store();
        if let Ok(f) = st.load_future(&ident).await {
            if GEN.with(|g| g.get()) == gen {
                apply(Some(f));
            }
            return;
        }
        let compiled = gtk::gio::spawn_blocking(move || {
            let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
            let c = blocker::compile(&refs, blocker::MAX_RULES);
            let mut json = c.json;
            if !exceptions.is_empty() {
                let allow = blocker::allowlist_rules(&exceptions);
                if json.len() > 2 && allow.len() > 2 {
                    json.pop();
                    json.push(',');
                    json.push_str(&allow[1..]);
                }
            }
            (json, c.rules, c.skipped)
        })
        .await;
        let Ok((json, rules, skipped)) = compiled else { return };
        if GEN.with(|g| g.get()) != gen {
            return;
        }
        let bytes = glib::Bytes::from_owned(json.into_bytes());
        match st.save_future(&ident, &bytes).await {
            Ok(f) => {
                if GEN.with(|g| g.get()) == gen {
                    shared().blocker_rules.set(rules);
                    write_rule_count(&ident, rules);
                    apply(Some(f));
                }
                eprintln!("kwick-browser: content blocker ready: {rules} rules ({skipped} filters skipped)");
                cleanup(&st, &ident).await;
            }
            Err(e) => eprintln!("kwick-browser: content blocker rules were rejected: {e}"),
        }
    });
}

async fn cleanup(st: &webkit::UserContentFilterStore, keep: &str) {
    let d = crate::paths::cache_dir().join("content-filters");
    let Ok(rd) = std::fs::read_dir(&d) else { return };
    let keep_count = format!("{keep}.count");
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if let Some(id) = n.strip_prefix("ContentRuleList-") {
            if id != keep && id.starts_with("kb-") {
                let _ = st.remove_future(id).await;
            }
        } else if n.starts_with("kb-") && n.ends_with(".count") && n != keep_count {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub type Done = Box<dyn Fn(Result<usize, String>)>;

pub fn update_lists(done: Option<Done>) {
    let ids = shared().prefs.borrow().lists.clone();
    glib::spawn_future_local(async move {
        let http = shared().http.clone();
        let mut ok = 0;
        let mut err = None;
        for id in ids {
            let Some(src) = blocker::LISTS.iter().find(|l| l.id == id) else { continue };
            let Ok(msg) = webkit::soup::Message::new("GET", src.url) else { continue };
            match http.send_and_read_future(&msg, glib::Priority::LOW).await {
                Ok(b) if msg.status() == webkit::soup::Status::Ok && b.len() > 1000 => {
                    let text = String::from_utf8_lossy(&b).to_string();
                    if text.contains("[Adblock") || text.lines().take(50).any(|l| l.starts_with('!')) {
                        if std::fs::write(list_path(id.as_str()), text).is_ok() {
                            ok += 1;
                        }
                    } else {
                        err = Some(format!("{} did not return a filter list", src.name));
                    }
                }
                Ok(_) => err = Some(format!("{} could not be downloaded (HTTP {})", src.name, msg.status().into_glib())),
                Err(e) => err = Some(format!("{}: {}", src.name, e.message())),
            }
        }
        if ok > 0 {
            let sh = shared();
            sh.prefs.borrow_mut().lists_updated = now();
            sh.save_prefs();
        }
        rebuild();
        if let Some(cb) = done {
            cb(match err {
                Some(e) if ok == 0 => Err(e),
                _ => Ok(ok),
            });
        }
    });
}

