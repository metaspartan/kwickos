use crate::util::{env_nonempty_or, env_or, join};
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub struct Cfg {
    pub home: String,
    pub cache: String,
    pub data: String,
    pub state: String,
    pub update: String,
    pub dpkg: String,
    pub index: String,
    pub pkg_tsv: String,
    pub nix_index_bin: String,
    pub nix_bin: String,
    pub search_path: String,
    pub vendor_dir: String,
    pub vendor_sources: String,
    pub fp_summaries: String,
}

static CFG: OnceLock<Cfg> = OnceLock::new();

pub fn cfg() -> &'static Cfg {
    CFG.get_or_init(|| {
        let home = kwick_nix_index::py::home();
        let cache = join(&join(&env_nonempty_or("XDG_CACHE_HOME", &join(&home, ".cache")), "kwick"), "store");
        let index = join(&cache, "index-6.json");
        let pkg_tsv = join(&cache, "pkgs.tsv");
        Cfg {
            data: env_or("KWICK_STORE_DATA", "/usr/share/kwick/store"),
            state: env_or("KWICK_STORE_STATE", "/var/lib/kwick/store"),
            update: env_or("KWICK_UPDATE_DIR", "/var/lib/kwick/update"),
            dpkg: env_or("KWICK_DPKG_DIR", "/var/lib/dpkg"),
            nix_index_bin: env_or("KWICK_NIX_INDEX_BIN", "/usr/lib/kwick/nix/kwick-nix-index"),
            nix_bin: env_or("KWICK_NIX_BIN", "/nix/var/nix/profiles/default/bin/nix"),
            search_path: env_nonempty_or("KWICK_STORE_PATH", "/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin"),
            vendor_dir: env_or("KWICK_VENDOR_DIR", "/usr/lib/kwick/vendor"),
            vendor_sources: env_or("KWICK_VENDOR_SOURCES", "/etc/apt/sources.list.d"),
            fp_summaries: env_or("KWICK_FLATPAK_SUMMARIES", "/var/lib/flatpak/repo/tmp/cache/summaries"),
            home,
            cache,
            index,
            pkg_tsv,
        }
    })
}

static SERVE: AtomicBool = AtomicBool::new(false);

pub fn serving() -> bool {
    SERVE.load(Ordering::Relaxed)
}

pub fn set_serving(on: bool) {
    SERVE.store(on, Ordering::Relaxed)
}

type Entry = (String, Arc<dyn Any + Send + Sync>, Instant);

static MEMO: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);
static MEMO_KEYS: Mutex<Option<HashMap<String, Arc<Mutex<()>>>>> = Mutex::new(None);

pub fn warm<T, K, F>(name: &str, key: K, ttl: Option<f64>, f: F) -> Arc<T>
where
    T: Any + Send + Sync,
    K: FnOnce() -> String,
    F: FnOnce() -> T,
{
    if !serving() {
        return Arc::new(f());
    }
    let k = key();
    let lk = {
        let mut g = MEMO_KEYS.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(HashMap::new).entry(name.to_string()).or_insert_with(|| Arc::new(Mutex::new(()))).clone()
    };
    let _held = lk.lock().unwrap_or_else(|e| e.into_inner());
    {
        let g = MEMO.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = g.as_ref().and_then(|m| m.get(name)) {
            if e.0 == k && ttl.map(|t| e.2.elapsed().as_secs_f64() < t).unwrap_or(true) {
                if let Ok(v) = e.1.clone().downcast::<T>() {
                    return v;
                }
            }
        }
    }
    let v = Arc::new(f());
    let mut g = MEMO.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(HashMap::new).insert(name.to_string(), (k, v.clone() as Arc<dyn Any + Send + Sync>, Instant::now()));
    v
}

pub fn forget(names: &[String]) {
    let mut g = MEMO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(m) = g.as_mut() {
        if names.is_empty() {
            m.clear();
        } else {
            for n in names {
                m.remove(n);
            }
        }
    }
}

pub struct Cancelled;

thread_local! {
    static CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

pub fn set_cancel(c: Option<Arc<AtomicBool>>) {
    CANCEL.with(|x| *x.borrow_mut() = c);
}

pub fn check() -> Result<(), Cancelled> {
    let hit = CANCEL.with(|x| x.borrow().as_ref().map(|c| c.load(Ordering::Relaxed)).unwrap_or(false));
    if hit {
        Err(Cancelled)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn memo_follows_keys_ttl_and_forget() {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let read = |v: &str| {
            CALLS.fetch_add(1, Ordering::SeqCst);
            v.to_string()
        };
        set_serving(false);
        assert_eq!(*warm("t-memo", || "k1".into(), None, || read("1")), "1");
        assert_eq!(*warm("t-memo", || "k1".into(), None, || read("1")), "1");
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        set_serving(true);
        CALLS.store(0, Ordering::SeqCst);
        assert_eq!(*warm("t-memo", || "k1".into(), None, || read("1")), "1");
        assert_eq!(*warm("t-memo", || "k1".into(), None, || read("x")), "1");
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(*warm("t-memo", || "k2".into(), None, || read("22")), "22");
        assert_eq!(*warm("t-ttl", String::new, Some(0.0), || read("a")), "a");
        assert_eq!(*warm("t-ttl", String::new, Some(0.0), || read("b")), "b");
        assert_eq!(*warm("t-ttl2", String::new, Some(60.0), || read("c")), "c");
        assert_eq!(*warm("t-ttl2", String::new, Some(60.0), || read("d")), "c");
        assert_eq!(CALLS.load(Ordering::SeqCst), 5);
        forget(&["t-memo".to_string()]);
        assert_eq!(*warm("t-memo", || "k2".into(), None, || read("3")), "3");
        forget(&[]);
        assert_eq!(*warm("t-ttl2", String::new, Some(60.0), || read("e")), "e");
        assert_eq!(CALLS.load(Ordering::SeqCst), 7);
    }

    #[test]
    fn cancellation_is_per_thread() {
        assert!(check().is_ok());
        let flag = Arc::new(AtomicBool::new(false));
        set_cancel(Some(flag.clone()));
        assert!(check().is_ok());
        flag.store(true, Ordering::SeqCst);
        assert!(check().is_err());
        std::thread::spawn(|| assert!(check().is_ok())).join().unwrap();
        set_cancel(None);
        assert!(check().is_ok());
    }
}
