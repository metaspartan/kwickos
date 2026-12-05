use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use webkit::prelude::*;

use crate::look::{self, Layout, Look, Palette};
use crate::prefs::Prefs;
use crate::store::Store;
use crate::tab::Tab;
use crate::window::Win;

pub const APP_ID: &str = "org.kwickos.Browser";
pub const DESKTOP_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.4 Safari/605.1.15";
pub const MOBILE_UA: &str = "Mozilla/5.0 (Linux; Mobile) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.4 Mobile/15E148 Safari/604.1";

pub struct Dl {
    pub id: u64,
    pub download: webkit::Download,
    pub name: RefCell<String>,
    pub url: String,
    pub path: RefCell<String>,
    pub state: Cell<DlState>,
    pub progress: Cell<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DlState {
    Running,
    Done,
    Failed,
    Cancelled,
}

impl DlState {
    pub fn label(self) -> &'static str {
        match self {
            DlState::Running => "downloading",
            DlState::Done => "finished",
            DlState::Failed => "failed",
            DlState::Cancelled => "cancelled",
        }
    }
}

pub struct Profile {
    pub session: webkit::NetworkSession,
    pub ucm: webkit::UserContentManager,
    pub settings: webkit::Settings,
    pub mobile_settings: webkit::Settings,
}

pub struct Shared {
    pub app: adw::Application,
    pub prefs: RefCell<Prefs>,
    pub store: RefCell<Store>,
    pub look: RefCell<Look>,
    pub palette: RefCell<Palette>,
    pub window_rgba: Cell<gdk::RGBA>,
    pub css: gtk::CssProvider,
    pub css_loaded: Cell<bool>,
    pub context: webkit::WebContext,
    pub normal: Rc<Profile>,
    pub private: RefCell<Option<Rc<Profile>>>,
    pub filter: RefCell<Option<webkit::UserContentFilter>>,
    pub blocker_rules: Cell<usize>,
    pub windows: RefCell<Vec<Rc<Win>>>,
    pub last_window: RefCell<Weak<Win>>,
    pub tabs: RefCell<HashMap<u64, Weak<Tab>>>,
    pub next_id: Cell<u64>,
    pub downloads: RefCell<Vec<Rc<Dl>>>,
    pub http: webkit::soup::Session,
    pub leaders: RefCell<Vec<(u64, u32)>>,
    pub session_dirty: Cell<bool>,
    pub session_save_scheduled: Cell<bool>,
    pub tablet_mode: Cell<bool>,
    pub efficient_mode: Cell<bool>,
    pub config_monitor: RefCell<Option<gio::FileMonitor>>,
    pub config_reload_pending: Cell<bool>,
    pub config_sig: RefCell<String>,
    pub dns_cache: RefCell<Vec<(String, Instant)>>,
    pub agents: crate::agent::Agents,
}

thread_local! {
    static SHARED: OnceCell<Rc<Shared>> = const { OnceCell::new() };
}

pub fn shared() -> Rc<Shared> {
    SHARED.with(|s| s.get().cloned().expect("app not initialised"))
}

pub fn try_shared() -> Option<Rc<Shared>> {
    SHARED.try_with(|s| s.get().cloned()).ok().flatten()
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Shared {
    pub fn alloc_id(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }

    pub fn tab(&self, id: u64) -> Option<Rc<Tab>> {
        self.tabs.borrow().get(&id).and_then(|w| w.upgrade())
    }

    pub fn profile(&self, private: bool) -> Rc<Profile> {
        if !private {
            return self.normal.clone();
        }
        if let Some(p) = self.private.borrow().as_ref() {
            return p.clone();
        }
        let session = webkit::NetworkSession::new_ephemeral();
        if let Some(m) = session.website_data_manager() {
            m.set_favicons_enabled(true);
        }
        session.set_itp_enabled(true);
        connect_downloads(&session);
        let ucm = make_ucm(true);
        if let Some(f) = self.filter.borrow().as_ref() {
            if self.prefs.borrow().content_blocking {
                ucm.add_filter(f);
            }
        }
        let prefs = self.prefs.borrow();
        let eff = self.efficient_mode.get();
        let p = Rc::new(Profile {
            session,
            ucm,
            settings: make_settings(&prefs, eff, false),
            mobile_settings: make_settings(&prefs, eff, true),
        });
        self.private.replace(Some(p.clone()));
        p
    }

    pub fn normal_windows(&self) -> Vec<Rc<Win>> {
        self.windows.borrow().iter().filter(|w| !w.private).cloned().collect()
    }

    pub fn current_window(&self, private: bool) -> Option<Rc<Win>> {
        if let Some(w) = self.last_window.borrow().upgrade() {
            if w.private == private {
                return Some(w);
            }
        }
        self.windows.borrow().iter().rev().find(|w| w.private == private).cloned()
    }

    pub fn palette(&self) -> Palette {
        self.palette.borrow().clone()
    }

    pub fn mark_session_dirty(&self) {
        self.session_dirty.set(true);
        if !self.session_save_scheduled.replace(true) {
            glib::timeout_add_seconds_local_once(3, || {
                let sh = shared();
                sh.session_save_scheduled.set(false);
                if sh.session_dirty.replace(false) {
                    save_session();
                }
            });
        }
    }

    pub fn apply_engine_settings(&self) {
        let p = self.prefs.borrow().clone();
        let eff = self.efficient_mode.get();
        let mut list = vec![self.normal.settings.clone(), self.normal.mobile_settings.clone()];
        if let Some(pp) = self.private.borrow().as_ref() {
            list.push(pp.settings.clone());
            list.push(pp.mobile_settings.clone());
        }
        for s in list {
            s.set_enable_smooth_scrolling(p.smooth_scrolling && !eff);
            s.set_enable_javascript(p.javascript);
        }
    }

    pub fn prefetch_dns_url(&self, url: &str, private: bool) {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let host = crate::urlx::host(url);
        if host.is_empty() || host == "localhost" || host.ends_with(".localhost") || host.starts_with('[') || host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return;
        }
        let now = Instant::now();
        let ttl = Duration::from_secs(120);
        let mut cache = self.dns_cache.borrow_mut();
        cache.retain(|(_, t)| now.duration_since(*t) < ttl);
        if cache.iter().any(|(h, _)| h == &host) {
            return;
        }
        if cache.len() >= 64 {
            cache.remove(0);
        }
        cache.push((host.clone(), now));
        drop(cache);
        if private {
            if let Some(p) = self.private.borrow().as_ref() {
                p.session.prefetch_dns(&host);
            }
        } else {
            self.normal.session.prefetch_dns(&host);
        }
    }

    pub fn search_url(&self, q: &str) -> String {
        let e = crate::urlx::engine(&self.prefs.borrow().search_engine);
        crate::urlx::fill_template(e.search, q)
    }

    pub fn resolve_input(&self, input: &str) -> Option<String> {
        match crate::urlx::classify(input)? {
            crate::urlx::Target::Url(u) => Some(u),
            crate::urlx::Target::Search(q) => Some(self.search_url(&q)),
        }
    }

    pub fn save_prefs(&self) {
        self.prefs.borrow().save();
    }
}

pub fn is_tablet_mode() -> bool {
    if let Ok(v) = std::env::var("KWICK_BROWSER_TABLET") {
        return matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "yes" | "true");
    }
    std::fs::read_to_string(crate::paths::kwick_config("touch"))
        .map(|s| s.lines().any(|l| l.trim() == "tabletnow=yes"))
        .unwrap_or(false)
}

pub fn is_efficient_mode() -> bool {
    if let Ok(v) = std::env::var("KWICK_BROWSER_EFFICIENT") {
        return matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "yes" | "true");
    }
    std::fs::read_to_string(crate::paths::kwick_config("performance"))
        .map(|s| s.lines().any(|l| l.trim() == "efficient=true"))
        .unwrap_or(false)
}

fn has_gpu_device() -> bool {
    if std::path::Path::new("/dev/nvidia0").exists() {
        return true;
    }
    std::fs::read_dir("/dev/dri")
        .map(|rd| rd.flatten().any(|e| e.file_name().to_str().map(|n| n.starts_with("renderD")).unwrap_or(false)))
        .unwrap_or(false)
}

fn is_software_renderer() -> bool {
    static SW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SW.get_or_init(|| {
        if let Ok(v) = std::env::var("LIBGL_ALWAYS_SOFTWARE") {
            if matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes") {
                return true;
            }
        }
        if let Ok(v) = std::env::var("GALLIUM_DRIVER") {
            if matches!(v.trim().to_ascii_lowercase().as_str(), "llvmpipe" | "softpipe") {
                return true;
            }
        }
        !has_gpu_device()
    })
}

pub fn make_settings(p: &Prefs, efficient: bool, mobile: bool) -> webkit::Settings {
    let s = webkit::Settings::new();
    let sw = is_software_renderer();
    s.set_enable_smooth_scrolling(p.smooth_scrolling && !efficient);
    s.set_enable_back_forward_navigation_gestures(true);
    s.set_enable_developer_extras(true);
    s.set_enable_fullscreen(true);
    s.set_enable_media(true);
    s.set_enable_media_stream(true);
    s.set_enable_mediasource(true);
    s.set_enable_media_capabilities(true);
    s.set_enable_webaudio(true);
    s.set_enable_webgl(true);
    s.set_enable_2d_canvas_acceleration(!sw);
    s.set_enable_webrtc(true);
    s.set_enable_encrypted_media(true);
    s.set_enable_page_cache(true);
    s.set_enable_html5_local_storage(true);
    s.set_enable_html5_database(true);
    s.set_enable_site_specific_quirks(true);
    s.set_enable_resizable_text_areas(true);
    s.set_media_playback_allows_inline(true);
    s.set_enable_javascript(p.javascript);
    s.set_javascript_can_open_windows_automatically(false);
    s.set_media_playback_requires_user_gesture(false);
    s.set_hardware_acceleration_policy(if sw { webkit::HardwareAccelerationPolicy::Never } else { webkit::HardwareAccelerationPolicy::Always });
    s.set_user_agent(Some(if mobile { MOBILE_UA } else { DESKTOP_UA }));
    s
}

pub fn make_ucm(private: bool) -> webkit::UserContentManager {
    let ucm = webkit::UserContentManager::new();
    ucm.register_script_message_handler("kwickpw", Some(crate::passwords::WORLD));
    ucm.register_script_message_handler("kwickagent", Some(crate::agent::WORLD));
    let script = webkit::UserScript::for_world(
        crate::passwords::SCRIPT,
        webkit::UserContentInjectedFrames::TopFrame,
        webkit::UserScriptInjectionTime::End,
        crate::passwords::WORLD,
        &[],
        &[],
    );
    ucm.add_script(&script);
    ucm.connect_script_message_received(Some("kwickpw"), move |_, value| {
        let Some(json) = value.to_json(0) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&json) else { return };
        crate::window::password_message(v, private);
    });
    ucm
}

fn memory_settings() -> webkit::MemoryPressureSettings {
    let mut m = webkit::MemoryPressureSettings::new();
    let total_mb = total_mem_mb();
    let limit = (total_mb / 3).clamp(768, 3072) as u32;
    m.set_memory_limit(limit);
    if total_mb <= 4096 {
        m.set_conservative_threshold(0.30);
        m.set_strict_threshold(0.48);
        m.set_poll_interval(3.0);
    } else {
        m.set_conservative_threshold(0.35);
        m.set_strict_threshold(0.55);
        m.set_poll_interval(5.0);
    }
    m
}

fn total_mem_mb() -> u64 {
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()))
        .map(|kb| kb / 1024)
        .unwrap_or(8192)
}

fn connect_downloads(session: &webkit::NetworkSession) {
    session.connect_download_started(|_, d| {
        track_download(d);
    });
}

pub fn track_download(d: &webkit::Download) {
    let sh = shared();
    let url = d.request().and_then(|r| r.uri()).map(|u| u.to_string()).unwrap_or_default();
    let item = Rc::new(Dl {
        id: sh.alloc_id(),
        download: d.clone(),
        name: RefCell::new(crate::urlx::display_host(&url)),
        url,
        path: RefCell::new(String::new()),
        state: Cell::new(DlState::Running),
        progress: Cell::new(0.0),
    });
    sh.downloads.borrow_mut().push(item.clone());
    let it = Rc::downgrade(&item);
    let ask = sh.prefs.borrow().ask_download_location;
    d.connect_decide_destination(move |d, suggested| {
        let Some(item) = it.upgrade() else { return false };
        let name = sanitize_filename(suggested);
        item.name.replace(name.clone());
        if ask {
            let dl = d.clone();
            let item2 = item.clone();
            let dialog = gtk::FileDialog::builder().title("Save File").initial_name(&name).initial_folder(&gio::File::for_path(crate::paths::downloads_dir())).build();
            let parent = shared().current_window(false).map(|w| w.window.clone());
            dialog.save(parent.as_ref(), gio::Cancellable::NONE, move |res| match res {
                Ok(f) => {
                    if let Some(p) = f.path() {
                        item2.path.replace(p.to_string_lossy().to_string());
                        item2.name.replace(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                        dl.set_allow_overwrite(true);
                        dl.set_destination(&p.to_string_lossy());
                    }
                }
                Err(_) => {
                    item2.state.set(DlState::Cancelled);
                    dl.cancel();
                }
            });
            return true;
        }
        let path = unique_path(&crate::paths::downloads_dir(), &name);
        item.path.replace(path.to_string_lossy().to_string());
        d.set_destination(&path.to_string_lossy());
        downloads_changed();
        true
    });
    let it = Rc::downgrade(&item);
    d.connect_received_data(move |d, _| {
        if let Some(item) = it.upgrade() {
            let p = d.estimated_progress();
            if (p - item.progress.get()).abs() > 0.01 {
                item.progress.set(p);
                downloads_changed();
            }
        }
    });
    let it = Rc::downgrade(&item);
    d.connect_finished(move |_| {
        if let Some(item) = it.upgrade() {
            if item.state.get() == DlState::Running {
                item.state.set(DlState::Done);
                item.progress.set(1.0);
                let n = gio::Notification::new("Download finished");
                n.set_body(Some(&item.name.borrow()));
                n.set_icon(&gio::ThemedIcon::new("kb-download-symbolic"));
                shared().app.send_notification(Some(&format!("dl-{}", item.id)), &n);
            }
            downloads_changed();
        }
    });
    let it = Rc::downgrade(&item);
    d.connect_failed(move |_, e| {
        if let Some(item) = it.upgrade() {
            let cancelled = e.matches(webkit::DownloadError::CancelledByUser);
            item.state.set(if cancelled { DlState::Cancelled } else { DlState::Failed });
            downloads_changed();
        }
    });
    downloads_changed();
    if d.web_view().is_some() {
        if let Some(w) = shared().current_window(false).or_else(|| shared().current_window(true)) {
            w.flash_downloads();
        }
    }
}

pub fn downloads_changed() {
    for w in shared().windows.borrow().iter() {
        w.refresh_downloads();
    }
}

pub fn sanitize_filename(s: &str) -> String {
    let base = s.rsplit('/').next().unwrap_or(s);
    let mut n: String = base.chars().map(|c| if c == '\0' || c.is_control() { '_' } else { c }).collect();
    n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() {
        n = "download".into();
    }
    if n.len() > 200 {
        let ext = std::path::Path::new(&n).extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
        let mut cut: String = n.chars().take(180).collect();
        if !ext.is_empty() && ext.len() < 12 {
            cut.push('.');
            cut.push_str(&ext);
        }
        n = cut;
    }
    n
}

pub fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let path = std::path::Path::new(name);
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.to_string());
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for i in 1..10000 {
        let c = dir.join(format!("{stem} ({i}){ext}"));
        if !c.exists() {
            return c;
        }
    }
    p
}

fn scheme_reply(req: &webkit::URISchemeRequest, html: String) {
    let bytes = glib::Bytes::from_owned(html.into_bytes());
    let len = bytes.len() as i64;
    let stream = gio::MemoryInputStream::from_bytes(&bytes);
    req.finish(&stream, len, Some("text/html"));
}

fn handle_scheme(req: &webkit::URISchemeRequest) {
    let sh = shared();
    let uri = req.uri().map(|u| u.to_string()).unwrap_or_default();
    let rest = uri.strip_prefix("kwick:").unwrap_or("").trim_start_matches('/');
    let (page, query) = rest.split_once('?').unwrap_or((rest, ""));
    let private = req.web_view().and_then(|v| v.network_session()).map(|s| s.is_ephemeral()).unwrap_or(false);
    let pal = sh.palette();
    let html = match page {
        "newtab" | "" => {
            let top = if private { Vec::new() } else { sh.store.borrow().top_sites(8) };
            let (engine_id, blocking_on) = {
                let p = sh.prefs.borrow();
                (p.search_engine.clone(), p.content_blocking)
            };
            let e = crate::urlx::engine(&engine_id);
            crate::pages::newtab(&pal, &top, e.name, e.search, private, blocking_on, sh.blocker_rules.get())
        }
        "history" => {
            if let Some(del) = crate::pages::qparam(query, "del") {
                sh.store.borrow().delete_history(&del);
            }
            if let Some(c) = crate::pages::qparam(query, "clear") {
                let since = match c.as_str() {
                    "hour" => now() - 3600,
                    "day" => {
                        let d = glib::DateTime::now_local().ok();
                        d.map(|d| d.to_unix() - (d.hour() as i64 * 3600 + d.minute() as i64 * 60 + d.second() as i64)).unwrap_or(now() - 86400)
                    }
                    _ => 0,
                };
                sh.store.borrow().clear_history_since(since);
            }
            let q = crate::pages::qparam(query, "q").unwrap_or_default();
            let visits = sh.store.borrow().history(&q, 0, 500);
            crate::pages::history(&pal, &visits, &q, now())
        }
        "bookmarks" => {
            if let Some(id) = crate::pages::qparam(query, "del").and_then(|d| d.parse::<i64>().ok()) {
                sh.store.borrow().remove_bookmark(id);
                for w in sh.windows.borrow().iter() {
                    w.update_star();
                }
            }
            if crate::pages::qparam(query, "import").is_some() {
                let view = req.web_view();
                glib::idle_add_local_once(move || {
                    let win = view.and_then(|v| crate::window::win_for_view(&v)).or_else(|| shared().current_window(false));
                    if let Some(w) = win {
                        crate::prefs_ui::import_dialog(&w);
                    }
                });
            }
            let items = sh.store.borrow().bookmarks();
            crate::pages::bookmarks(&pal, &items)
        }
        "downloads" => {
            let rows: Vec<crate::pages::DownloadRow> = sh
                .downloads
                .borrow()
                .iter()
                .rev()
                .map(|d| crate::pages::DownloadRow { name: d.name.borrow().clone(), url: d.url.clone(), path: d.path.borrow().clone(), state: d.state.get().label().to_string() })
                .collect();
            crate::pages::downloads(&pal, &rows)
        }
        "proceed" => {
            if let Some(id) = crate::pages::qparam(query, "tab").and_then(|t| t.parse::<u64>().ok()) {
                if let Some(t) = sh.tab(id) {
                    glib::idle_add_local_once(move || t.proceed_insecure());
                }
            }
            crate::pages::error(&pal, "", "Loading\u{2026}")
        }
        _ => crate::pages::error(&pal, &uri, "K Browser has no page at this address."),
    };
    scheme_reply(req, html);
}

pub fn apply_look() {
    let sh = shared();
    let look = Look::read();
    let sm = adw::StyleManager::default();
    sm.set_color_scheme(match look.dark {
        Some(true) => adw::ColorScheme::ForceDark,
        Some(false) => adw::ColorScheme::ForceLight,
        None => adw::ColorScheme::Default,
    });
    let pal = look::palette(&look, sm.is_dark());
    if let Some(gs) = gtk::Settings::default() {
        if gs.is_gtk_application_prefer_dark_theme() != pal.dark {
            gs.set_gtk_application_prefer_dark_theme(pal.dark);
        }
    }
    if let Ok(rgba) = gdk::RGBA::parse(&pal.window) {
        sh.window_rgba.set(rgba);
    }
    let need_css = !sh.css_loaded.replace(true) || *sh.palette.borrow() != pal;
    if need_css {
        sh.css.load_from_string(&look::gtk_css(&pal));
        sh.palette.replace(pal);
    }
    sh.look.replace(look);
}

fn look_signature() -> String {
    let rd = |n: &str| std::fs::read_to_string(crate::paths::kwick_config(n)).unwrap_or_default();
    format!("{}|{}|{}|{}|{}|{}", rd("layout"), rd("appearance"), rd("colors.json"), rd("touch"), rd("performance"), adw::StyleManager::default().is_dark())
}

fn reload_system_config() {
    let sh = shared();
    let sig = look_signature();
    if *sh.config_sig.borrow() == sig {
        return;
    }
    sh.config_sig.replace(sig);
    let tablet = is_tablet_mode();
    let eff = is_efficient_mode();
    let eff_changed = sh.efficient_mode.replace(eff) != eff;
    sh.tablet_mode.set(tablet);
    apply_look();
    if eff_changed {
        sh.apply_engine_settings();
    }
    let wins = sh.windows.borrow().clone();
    for w in wins {
        w.look_changed();
        w.update_adaptive();
    }
}

fn schedule_config_reload() {
    let sh = shared();
    if !sh.config_reload_pending.replace(true) {
        glib::timeout_add_local_once(Duration::from_millis(80), || {
            shared().config_reload_pending.set(false);
            reload_system_config();
        });
    }
}

pub fn current_layout() -> Layout {
    shared().look.borrow().layout
}

fn process_limit_check(private: bool) -> Option<(webkit::WebView, u64)> {
    let sh = shared();
    let limit = sh.prefs.borrow().effective_process_limit() as usize;
    let mut leaders = sh.leaders.borrow_mut();
    leaders.retain(|(id, _)| sh.tab(*id).map(|t| t.view.borrow().is_some()).unwrap_or(false));
    let live: Vec<(u64, u32)> = leaders.iter().copied().filter(|(id, _)| sh.tab(*id).map(|t| t.private == private).unwrap_or(false)).collect();
    if live.len() < limit {
        return None;
    }
    let (lid, _) = *live.iter().min_by_key(|(_, n)| *n)?;
    for l in leaders.iter_mut() {
        if l.0 == lid {
            l.1 += 1;
        }
    }
    sh.tab(lid).and_then(|t| t.view.borrow().clone().map(|v| (v, t.group.get())))
}

pub fn new_view(private: bool, related: Option<(&webkit::WebView, u64)>, tab_id: u64, mobile: bool) -> (webkit::WebView, u64) {
    let sh = shared();
    let prof = sh.profile(private);
    let settings = if mobile { &prof.mobile_settings } else { &prof.settings };
    let share = match related {
        Some((r, g)) => Some((r.clone(), g)),
        None => process_limit_check(private),
    };
    match share {
        Some((r, g)) => {
            let v = webkit::WebView::builder().related_view(&r).build();
            v.set_settings(settings);
            (v, g)
        }
        None => {
            let v = webkit::WebView::builder().web_context(&sh.context).network_session(&prof.session).user_content_manager(&prof.ucm).settings(settings).build();
            sh.leaders.borrow_mut().push((tab_id, 0));
            (v, tab_id)
        }
    }
}

fn restore_session(sh: &Rc<Shared>) -> bool {
    let path = crate::paths::data_dir().join("session.json");
    let Ok(text) = std::fs::read_to_string(&path) else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
    let Some(wins) = v.get("windows").and_then(|w| w.as_array()) else { return false };
    let mut any = false;
    for w in wins {
        let tabs: Vec<String> = w.get("tabs").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        if tabs.is_empty() {
            continue;
        }
        let sel = w.get("selected").and_then(|s| s.as_u64()).unwrap_or(0) as usize;
        let win = Win::new(sh, false);
        let sel = sel.min(tabs.len() - 1);
        for (i, u) in tabs.iter().enumerate() {
            win.add_tab(Some(u), i == sel, i != sel);
        }
        win.window.present();
        any = true;
    }
    any
}

pub fn save_session() {
    let sh = shared();
    if !sh.prefs.borrow().restore_session {
        let _ = std::fs::remove_file(crate::paths::data_dir().join("session.json"));
        return;
    }
    let mut wins = Vec::new();
    for w in sh.normal_windows() {
        let tabs = w.ordered_tabs();
        let urls: Vec<String> = tabs.iter().map(|t| t.url.borrow().clone()).filter(|u| !u.is_empty()).collect();
        if urls.is_empty() {
            continue;
        }
        let sel = w.current_tab().and_then(|c| tabs.iter().position(|t| Rc::ptr_eq(t, &c))).unwrap_or(0);
        wins.push(serde_json::json!({"tabs": urls, "selected": sel}));
    }
    if wins.is_empty() && sh.windows.borrow().is_empty() {
        return;
    }
    let p = crate::paths::data_dir().join("session.json");
    let tmp = p.with_extension("json.tmp");
    if std::fs::write(&tmp, serde_json::json!({"windows": wins}).to_string()).is_ok() {
        let _ = std::fs::rename(tmp, p);
    }
}

pub fn open_urls(urls: Vec<String>, private: bool, new_window: bool) {
    let sh = shared();
    let win = if new_window { None } else { sh.current_window(private) };
    let win = match win {
        Some(w) => w,
        None => {
            let w = Win::new(&sh, private);
            if urls.is_empty() {
                w.add_tab(None, true, false);
            }
            w
        }
    };
    let n = urls.len();
    for (i, u) in urls.into_iter().enumerate() {
        let target = sh.resolve_input(&u).unwrap_or(u);
        win.add_tab(Some(&target), i + 1 == n, false);
    }
    win.window.present();
}

fn command_line(_: &adw::Application, cmd: &gio::ApplicationCommandLine) -> glib::ExitCode {
    let args: Vec<String> = cmd.arguments().iter().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
    let mut private = false;
    let mut new_window = false;
    let mut agent_start = false;
    let mut urls = Vec::new();
    for a in args {
        match a.as_str() {
            "--private" | "--private-window" | "-p" => private = true,
            "--new-window" | "-n" => new_window = true,
            "--agent-start" => agent_start = true,
            s if s.starts_with("--") => {}
            s => {
                if let Some(path) = s.strip_prefix("file://").or(Some(s)).filter(|p| p.starts_with('/') && std::path::Path::new(p).exists()) {
                    urls.push(format!("file://{path}"));
                } else {
                    urls.push(s.to_string());
                }
            }
        }
    }
    let sh = shared();
    if agent_start {
        if sh.normal_windows().is_empty() {
            open_urls(Vec::new(), false, true);
        }
        return glib::ExitCode::SUCCESS;
    }
    if urls.is_empty() && !private && !new_window && sh.windows.borrow().is_empty() && sh.prefs.borrow().restore_session && restore_session(&sh) {
        return glib::ExitCode::SUCCESS;
    }
    if urls.is_empty() && !new_window && !private {
        if let Some(w) = sh.current_window(false) {
            w.window.present();
            return glib::ExitCode::SUCCESS;
        }
    }
    open_urls(urls, private, new_window || private);
    glib::ExitCode::SUCCESS
}

fn startup(app: &adw::Application) {
    let prefs = Prefs::load();
    if prefs.hardware_video && std::env::var_os("GST_PLUGIN_FEATURE_RANK").is_none() {
        std::env::set_var("GST_PLUGIN_FEATURE_RANK", "vah264dec:MAX,vah265dec:MAX,vavp9dec:MAX,vaav1dec:MAX,vavp8dec:MAX,vampeg2dec:MAX");
    }
    webkit::NetworkSession::set_memory_pressure_settings(&mut memory_settings());
    let context = webkit::WebContext::builder().memory_pressure_settings(&memory_settings()).build();
    context.set_cache_model(webkit::CacheModel::WebBrowser);
    context.set_spell_checking_enabled(true);
    let langs: Vec<String> = glib::language_names().iter().map(|s| s.to_string()).filter(|l| !l.contains('.') && !l.contains('@') && l != "C").collect();
    let lrefs: Vec<&str> = langs.iter().map(|s| s.as_str()).take(3).collect();
    if !lrefs.is_empty() {
        context.set_spell_checking_languages(&lrefs);
    }
    if let Some(sm) = context.security_manager() {
        sm.register_uri_scheme_as_local("kwick");
        sm.register_uri_scheme_as_secure("kwick");
    }
    context.register_uri_scheme("kwick", handle_scheme);
    let data = crate::paths::data_dir();
    let cache = crate::paths::cache_dir();
    let session = webkit::NetworkSession::new(Some(&data.join("web").to_string_lossy()), Some(&cache.join("web").to_string_lossy()));
    if let Some(m) = session.website_data_manager() {
        m.set_favicons_enabled(true);
    }
    session.set_itp_enabled(true);
    if let Some(cm) = session.cookie_manager() {
        cm.set_persistent_storage(&data.join("cookies.sqlite").to_string_lossy(), webkit::CookiePersistentStorage::Sqlite);
        cm.set_accept_policy(webkit::CookieAcceptPolicy::NoThirdParty);
    }
    connect_downloads(&session);
    let store = match Store::open(&data.join("browser.sqlite")) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("kwick-browser: cannot open {}: {e}; using a temporary store", data.join("browser.sqlite").display());
            Store::memory()
        }
    };
    let css = gtk::CssProvider::new();
    if let Some(d) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        if let Some(dir) = crate::icons::install() {
            gtk::IconTheme::for_display(&d).add_search_path(dir);
        }
    }
    gtk::Window::set_default_icon_name("kwick-browser");
    let tablet_mode = is_tablet_mode();
    let efficient_mode = is_efficient_mode();
    let normal = Rc::new(Profile {
        session,
        ucm: make_ucm(false),
        settings: make_settings(&prefs, efficient_mode, false),
        mobile_settings: make_settings(&prefs, efficient_mode, true),
    });
    let look = Look::read();
    let pal = look::palette(&look, false);
    let window_rgba = gdk::RGBA::parse(&pal.window).unwrap_or(gdk::RGBA::WHITE);
    let http = webkit::soup::Session::new();
    http.set_timeout(20);
    http.set_user_agent(&format!("KBrowser/{}", env!("CARGO_PKG_VERSION")));
    let sh = Rc::new(Shared {
        app: app.clone(),
        prefs: RefCell::new(prefs),
        store: RefCell::new(store),
        look: RefCell::new(look),
        palette: RefCell::new(pal),
        window_rgba: Cell::new(window_rgba),
        css,
        css_loaded: Cell::new(false),
        context,
        normal,
        private: RefCell::new(None),
        filter: RefCell::new(None),
        blocker_rules: Cell::new(0),
        windows: RefCell::new(Vec::new()),
        last_window: RefCell::new(Weak::new()),
        tabs: RefCell::new(HashMap::new()),
        next_id: Cell::new(1),
        downloads: RefCell::new(Vec::new()),
        http,
        leaders: RefCell::new(Vec::new()),
        session_dirty: Cell::new(false),
        session_save_scheduled: Cell::new(false),
        tablet_mode: Cell::new(tablet_mode),
        efficient_mode: Cell::new(efficient_mode),
        config_monitor: RefCell::new(None),
        config_reload_pending: Cell::new(false),
        config_sig: RefCell::new(look_signature()),
        dns_cache: RefCell::new(Vec::new()),
        agents: crate::agent::Agents::default(),
    });
    SHARED.with(|s| {
        let _ = s.set(sh.clone());
    });
    apply_look();
    sh.config_sig.replace(look_signature());
    let sm = adw::StyleManager::default();
    sm.connect_dark_notify(|_| {
        apply_look();
        shared().config_sig.replace(look_signature());
        for w in shared().windows.borrow().iter() {
            w.look_changed();
        }
    });
    let cfg_dir = crate::paths::kwick_config_dir();
    let _ = std::fs::create_dir_all(&cfg_dir);
    if let Ok(mon) = gio::File::for_path(&cfg_dir).monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
        mon.connect_changed(|_, file, other, _| {
            let matches = |f: &gio::File| {
                f.basename()
                    .and_then(|b| b.to_str().map(|n| matches!(n, "layout" | "appearance" | "colors.json" | "touch" | "performance")))
                    .unwrap_or(false)
            };
            if matches(file) || other.map(matches).unwrap_or(false) {
                schedule_config_reload();
            }
        });
        sh.config_monitor.replace(Some(mon));
    }
    sh.context.connect_initialize_notification_permissions(|ctx| {
        let perms = shared().store.borrow().perms();
        let allowed: Vec<webkit::SecurityOrigin> = perms.iter().filter(|p| p.kind == "notifications" && p.decision == "allow").map(|p| webkit::SecurityOrigin::for_uri(&p.origin)).collect();
        let denied: Vec<webkit::SecurityOrigin> = perms.iter().filter(|p| p.kind == "notifications" && p.decision == "deny").map(|p| webkit::SecurityOrigin::for_uri(&p.origin)).collect();
        let a: Vec<&webkit::SecurityOrigin> = allowed.iter().collect();
        let d: Vec<&webkit::SecurityOrigin> = denied.iter().collect();
        ctx.initialize_notification_permissions(&a, &d);
    });
    crate::blocking::init();
    glib::idle_add_local_once(|| {
        let sh = shared();
        let top = sh.store.borrow().top_sites(8);
        for v in top {
            sh.prefetch_dns_url(&v.url, false);
        }
    });
    glib::timeout_add_seconds_local(60, || {
        suspend_idle_tabs();
        glib::ControlFlow::Continue
    });
    crate::agent::start_server();
    install_accels(app);
}

pub fn suspend_idle_tabs() {
    let sh = shared();
    let minutes = sh.prefs.borrow().suspend_after_minutes;
    if minutes == 0 {
        return;
    }
    let limit = Duration::from_secs(minutes as u64 * 60);
    let active_dl_views: Vec<webkit::WebView> = sh
        .downloads
        .borrow()
        .iter()
        .filter(|d| d.state.get() == DlState::Running)
        .filter_map(|d| d.download.web_view())
        .collect();
    let tabs: Vec<Rc<Tab>> = sh.tabs.borrow().values().filter_map(|w| w.upgrade()).collect();
    for t in tabs {
        if t.is_selected() || t.agent.borrow().is_some() {
            continue;
        }
        if t.page.borrow().as_ref().map(|p| p.is_pinned()).unwrap_or(false) {
            continue;
        }
        let view = t.view.borrow().clone();
        let Some(v) = view else { continue };
        if v.is_playing_audio() || active_dl_views.iter().any(|dv| dv == &v) {
            continue;
        }
        if t.last_active.get().elapsed() < limit {
            continue;
        }
        t.suspend();
    }
}

fn install_accels(app: &adw::Application) {
    let a: &[(&str, &[&str])] = &[
        ("win.new-tab", &["<Primary>t"]),
        ("win.close-tab", &["<Primary>w", "<Primary>F4"]),
        ("win.reopen-tab", &["<Primary><Shift>t"]),
        ("win.new-window", &["<Primary>n"]),
        ("win.new-private", &["<Primary><Shift>n", "<Primary><Shift>p"]),
        ("win.close-window", &["<Primary><Shift>w"]),
        ("win.reload", &["<Primary>r", "F5"]),
        ("win.reload-hard", &["<Primary><Shift>r", "<Primary>F5"]),
        ("win.stop", &["Escape"]),
        ("win.back", &["<Alt>Left", "Back"]),
        ("win.forward", &["<Alt>Right", "Forward"]),
        ("win.home", &["<Alt>Home"]),
        ("win.focus-url", &["<Primary>l", "<Alt>d", "F6"]),
        ("win.find", &["<Primary>f"]),
        ("win.find-next", &["<Primary>g", "F3"]),
        ("win.find-prev", &["<Primary><Shift>g", "<Shift>F3"]),
        ("win.zoom-in", &["<Primary>plus", "<Primary>equal", "<Primary>KP_Add"]),
        ("win.zoom-out", &["<Primary>minus", "<Primary>KP_Subtract"]),
        ("win.zoom-reset", &["<Primary>0", "<Primary>KP_0"]),
        ("win.print", &["<Primary>p"]),
        ("win.save-pdf", &["<Primary><Shift>s"]),
        ("win.reader", &["<Primary><Alt>r", "F9"]),
        ("win.bookmark", &["<Primary>d"]),
        ("win.history", &["<Primary>h"]),
        ("win.bookmarks", &["<Primary><Shift>o", "<Primary><Shift>b"]),
        ("win.downloads", &["<Primary><Shift>y", "<Primary>j"]),
        ("win.next-tab", &["<Primary>Tab", "<Primary>Page_Down"]),
        ("win.prev-tab", &["<Primary><Shift>Tab", "<Primary>Page_Up"]),
        ("win.tab-overview", &["<Primary><Shift>e"]),
        ("win.fullscreen", &["F11"]),
        ("win.settings", &["<Primary>comma"]),
        ("win.inspector", &["<Primary><Shift>i", "F12"]),
        ("win.view-source", &["<Primary>u"]),
        ("app.quit", &["<Primary>q"]),
    ];
    for (action, keys) in a {
        app.set_accels_for_action(action, keys);
    }
    for i in 1..=9 {
        app.set_accels_for_action(&format!("win.select-tab({i})"), &[&format!("<Alt>{i}"), &format!("<Primary>{i}")]);
    }
    let quit = gio::SimpleAction::new("quit", None);
    quit.connect_activate(|_, _| {
        save_session();
        let wins: Vec<Rc<Win>> = shared().windows.borrow().clone();
        for w in wins {
            w.window.close();
        }
    });
    app.add_action(&quit);
}

pub fn run() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    app.connect_startup(startup);
    app.connect_command_line(command_line);
    app.connect_shutdown(|_| {
        save_session();
        crate::agent::stop_server();
    });
    let args: Vec<String> = std::env::args().collect();
    app.run_with_args(&args)
}
