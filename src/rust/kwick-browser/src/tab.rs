use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use webkit::prelude::*;

use crate::app::{now, shared};
use crate::window::Win;

pub const READER_JS: &str = include_str!("../data/reader.js");

pub struct Tab {
    pub id: u64,
    pub private: bool,
    pub container: gtk::Box,
    pub page: RefCell<Option<adw::TabPage>>,
    pub view: RefCell<Option<webkit::WebView>>,
    pub win: RefCell<Weak<Win>>,
    pub url: RefCell<String>,
    pub title: RefCell<String>,
    pub saved: RefCell<Option<webkit::WebViewSessionState>>,
    pub last_active: Cell<Instant>,
    pub waiters: RefCell<Vec<async_channel::Sender<Result<(), String>>>>,
    pub agent: RefCell<Option<String>>,
    pub reader_ok: Cell<bool>,
    pub reader_on: Cell<bool>,
    pub insecure: RefCell<Option<(gio::TlsCertificate, String)>>,
    pub load_error: Cell<bool>,
    pub find_count: Cell<u32>,
    pub logins: RefCell<Vec<crate::passwords::Login>>,
    pub pending: Cell<bool>,
    pub nav_seq: Cell<u64>,
    pub group: Cell<u64>,
    pub mobile_ua: Cell<bool>,
    pub bookmarked: Cell<Option<(u64, bool)>>,
}

fn is_internal(u: &str) -> bool {
    u.starts_with("kwick:")
}

impl Tab {
    pub fn new(win: &Rc<Win>, url: Option<&str>, related: Option<(&webkit::WebView, u64)>, lazy: bool) -> Rc<Tab> {
        let sh = shared();
        let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
        container.set_hexpand(true);
        container.set_vexpand(true);
        let t = Rc::new(Tab {
            id: sh.alloc_id(),
            private: win.private,
            container,
            page: RefCell::new(None),
            view: RefCell::new(None),
            win: RefCell::new(Rc::downgrade(win)),
            url: RefCell::new(url.unwrap_or("kwick:newtab").to_string()),
            title: RefCell::new(String::new()),
            saved: RefCell::new(None),
            last_active: Cell::new(Instant::now()),
            waiters: RefCell::new(Vec::new()),
            agent: RefCell::new(None),
            reader_ok: Cell::new(false),
            reader_on: Cell::new(false),
            insecure: RefCell::new(None),
            load_error: Cell::new(false),
            find_count: Cell::new(0),
            logins: RefCell::new(Vec::new()),
            pending: Cell::new(false),
            nav_seq: Cell::new(0),
            group: Cell::new(0),
            mobile_ua: Cell::new(sh.tablet_mode.get() && win.narrow.get()),
            bookmarked: Cell::new(None),
        });
        sh.tabs.borrow_mut().insert(t.id, Rc::downgrade(&t));
        if let Some(r) = related {
            t.create_view(Some(r));
        } else if !lazy {
            t.ensure_view();
        }
        t
    }

    pub fn win(&self) -> Option<Rc<Win>> {
        self.win.borrow().upgrade()
    }

    pub fn is_selected(&self) -> bool {
        self.page.borrow().as_ref().map(|p| p.is_selected()).unwrap_or(false)
    }

    pub fn display_title(&self) -> String {
        let t = self.title.borrow().clone();
        if !t.trim().is_empty() {
            return t;
        }
        let u = self.url.borrow().clone();
        if u == "kwick:newtab" || u.is_empty() {
            return "New Tab".into();
        }
        let h = crate::urlx::display_host(&u);
        if h.is_empty() {
            u
        } else {
            h
        }
    }

    pub fn ensure_view(self: &Rc<Self>) -> webkit::WebView {
        if let Some(v) = self.view.borrow().as_ref() {
            return v.clone();
        }
        let v = self.create_view(None);
        let state = self.saved.borrow_mut().take();
        let mut restored = false;
        if let Some(s) = state {
            v.restore_session_state(&s);
            if let Some(item) = v.back_forward_list().and_then(|l| l.current_item()) {
                v.go_to_back_forward_list_item(&item);
                restored = true;
            }
        }
        if !restored {
            let u = self.url.borrow().clone();
            v.load_uri(if u.is_empty() { "kwick:newtab" } else { &u });
        }
        v
    }

    pub fn release_process(&self, v: &webkit::WebView) {
        let g = self.group.get();
        let shared_with_others = shared().tabs.borrow().values().filter_map(|w| w.upgrade()).any(|t| t.id != self.id && t.group.get() == g && t.view.borrow().is_some());
        if !shared_with_others {
            v.terminate_web_process();
        }
    }

    fn create_view(self: &Rc<Self>, related: Option<(&webkit::WebView, u64)>) -> webkit::WebView {
        let (v, group) = crate::app::new_view(self.private, related, self.id, self.mobile_ua.get());
        self.group.set(group);
        v.set_hexpand(true);
        v.set_vexpand(true);
        while let Some(c) = self.container.first_child() {
            self.container.remove(&c);
        }
        self.container.append(&v);
        v.set_background_color(&shared().window_rgba.get());
        self.view.replace(Some(v.clone()));
        self.connect(&v);
        v
    }

    pub fn suspend(self: &Rc<Self>) {
        let Some(v) = self.view.borrow_mut().take() else { return };
        if let Some(u) = v.uri() {
            self.url.replace(u.to_string());
        }
        self.saved.replace(v.session_state());
        v.stop_loading();
        self.container.remove(&v);
        self.release_process(&v);
        for w in self.waiters.borrow_mut().drain(..) {
            let _ = w.try_send(Err("the tab was suspended".into()));
        }
        if let Some(p) = self.page.borrow().as_ref() {
            p.set_loading(false);
        }
    }

    pub fn wake(self: &Rc<Self>) {
        self.last_active.set(Instant::now());
        if self.view.borrow().is_none() {
            self.ensure_view();
        }
    }

    pub fn set_mobile_ua(self: &Rc<Self>, on: bool) {
        if self.mobile_ua.replace(on) == on {
            return;
        }
        if let Some(v) = self.view.borrow().clone() {
            let prof = shared().profile(self.private);
            v.set_settings(if on { &prof.mobile_settings } else { &prof.settings });
            v.reload();
        }
        if let Some(w) = self.win() {
            w.tab_changed(self);
        }
    }

    pub fn load(self: &Rc<Self>, url: &str) {
        self.url.replace(url.to_string());
        self.bookmarked.set(None);
        self.reader_on.set(false);
        self.pending.set(true);
        let v = self.ensure_view();
        v.load_uri(url);
    }

    pub fn busy(&self) -> bool {
        self.pending.get() || self.view.borrow().as_ref().map(|v| v.is_loading()).unwrap_or(false)
    }

    pub fn wait_load(self: &Rc<Self>) -> async_channel::Receiver<Result<(), String>> {
        let (tx, rx) = async_channel::bounded(1);
        if self.busy() {
            self.waiters.borrow_mut().push(tx);
        } else {
            let _ = tx.try_send(Ok(()));
        }
        rx
    }

    pub fn proceed_insecure(self: &Rc<Self>) {
        let Some((cert, uri)) = self.insecure.borrow_mut().take() else { return };
        let host = crate::urlx::host(&uri);
        if let Some(v) = self.view.borrow().as_ref() {
            if let Some(s) = v.network_session() {
                s.allow_tls_certificate_for_host(&cert, &host);
            }
            v.load_uri(&uri);
        }
    }

    fn notify_waiters(&self, r: Result<(), String>) {
        self.pending.set(false);
        for w in self.waiters.borrow_mut().drain(..) {
            let _ = w.try_send(r.clone());
        }
    }

    pub fn update_indicator(&self) {
        let Some(p) = self.page.borrow().clone() else { return };
        if let Some(a) = self.agent.borrow().as_ref() {
            p.set_indicator_icon(Some(&gio::ThemedIcon::new("kb-agent-symbolic")));
            p.set_indicator_tooltip(&format!("{a} is controlling this tab"));
            p.set_indicator_activatable(false);
            return;
        }
        let v = self.view.borrow().clone();
        match v {
            Some(v) if v.is_playing_audio() || v.is_muted() => {
                let icon = if v.is_muted() { "kb-muted-symbolic" } else { "kb-audio-symbolic" };
                p.set_indicator_icon(Some(&gio::ThemedIcon::new(icon)));
                p.set_indicator_tooltip(if v.is_muted() { "Unmute tab" } else { "Mute tab" });
                p.set_indicator_activatable(true);
            }
            _ => {
                p.set_indicator_icon(None::<&gio::Icon>);
                p.set_indicator_activatable(false);
            }
        }
    }

    pub fn toggle_reader(self: &Rc<Self>) {
        let Some(v) = self.view.borrow().clone() else { return };
        if self.reader_on.get() {
            self.reader_on.set(false);
            if let Some(w) = self.win() {
                w.tab_changed(self);
            }
            v.reload();
            return;
        }
        let dark = shared().palette.borrow().dark;
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let script = format!("globalThis.__kbReaderProbe = false;\nglobalThis.__kbReaderDark = {dark};\n{READER_JS}");
            let r = v.evaluate_javascript_future(&script, Some("kwick-reader"), None).await;
            if let (Ok(val), Some(t)) = (r, me.upgrade()) {
                if val.to_boolean() {
                    t.reader_on.set(true);
                    if let Some(w) = t.win() {
                        w.tab_changed(&t);
                    }
                }
            }
        });
    }

    fn probe_reader(self: &Rc<Self>, v: &webkit::WebView) {
        let me = Rc::downgrade(self);
        let v = v.clone();
        glib::spawn_future_local(async move {
            let script = format!("globalThis.__kbReaderProbe = true;\n{READER_JS}");
            let ok = matches!(v.evaluate_javascript_future(&script, Some("kwick-reader"), None).await, Ok(val) if val.to_boolean());
            if let Some(t) = me.upgrade() {
                t.reader_ok.set(ok);
                if let Some(w) = t.win() {
                    w.tab_changed(&t);
                }
            }
        });
    }

    fn connect(self: &Rc<Self>, v: &webkit::WebView) {
        let me = Rc::downgrade(self);
        v.connect_load_changed(move |v, ev| {
            let Some(t) = me.upgrade() else { return };
            match ev {
                webkit::LoadEvent::Started => {
                    t.nav_seq.set(t.nav_seq.get() + 1);
                    t.load_error.set(false);
                    t.logins.borrow_mut().clear();
                    t.reader_ok.set(false);
                    t.reader_on.set(false);
                }
                webkit::LoadEvent::Committed => {
                    let u = v.uri().map(|u| u.to_string()).unwrap_or_default();
                    if *t.url.borrow() != u {
                        t.url.replace(u.clone());
                        t.bookmarked.set(None);
                    }
                    let sh = shared();
                    let host = crate::urlx::host(&u);
                    let z = if t.private { None } else { sh.store.borrow().zoom(&host) };
                    let want = z.unwrap_or(sh.prefs.borrow().default_zoom);
                    if (v.zoom_level() - want).abs() > 0.001 {
                        v.set_zoom_level(want);
                    }
                    sh.mark_session_dirty();
                }
                webkit::LoadEvent::Finished => {
                    let u = v.uri().map(|u| u.to_string()).unwrap_or_default();
                    if !t.private && !t.load_error.get() && !is_internal(&u) {
                        shared().store.borrow().record_visit(&u, &v.title().map(|s| s.to_string()).unwrap_or_default(), now());
                    }
                    t.notify_waiters(Ok(()));
                    if !is_internal(&u) && !t.load_error.get() {
                        t.probe_reader(v);
                    }
                }
                _ => {}
            }
            if let Some(w) = t.win() {
                w.tab_changed(&t);
            }
        });
        let me = Rc::downgrade(self);
        v.connect_load_failed(move |v, _ev, uri, err| {
            let Some(t) = me.upgrade() else { return false };
            if err.matches(webkit::NetworkError::Cancelled) || err.matches(webkit::PolicyError::FrameLoadInterruptedByPolicyChange) {
                t.notify_waiters(Ok(()));
                return false;
            }
            t.load_error.set(true);
            t.notify_waiters(Err(format!("could not load {uri}: {}", err.message())));
            let html = crate::pages::error(&shared().palette(), uri, err.message());
            v.load_alternate_html(&html, uri, None);
            true
        });
        let me = Rc::downgrade(self);
        v.connect_load_failed_with_tls_errors(move |v, uri, cert, _flags| {
            let Some(t) = me.upgrade() else { return false };
            t.load_error.set(true);
            t.insecure.replace(Some((cert.clone(), uri.to_string())));
            t.notify_waiters(Err(format!("{uri} has an invalid TLS certificate")));
            let host = crate::urlx::display_host(uri);
            let pal = shared().palette();
            let mut html = crate::pages::error(&pal, uri, &format!("The certificate of {host} is not valid, so someone could be impersonating the site or reading what you send. Only continue if you trust this network and device."));
            html = html.replace(
                "<p style=\"margin-top:24px\">",
                &format!("<p style=\"margin-top:24px\"><a href=\"kwick:proceed?tab={}\"><button>Continue Anyway</button></a> ", t.id),
            );
            v.load_alternate_html(&html, uri, None);
            true
        });
        let me = Rc::downgrade(self);
        v.connect_title_notify(move |v| {
            let Some(t) = me.upgrade() else { return };
            let title = v.title().map(|s| s.to_string()).unwrap_or_default();
            t.title.replace(title.clone());
            if !t.private {
                if let Some(u) = v.uri() {
                    shared().store.borrow().set_title(&u, &title);
                }
            }
            if let Some(w) = t.win() {
                w.tab_changed(&t);
            }
        });
        let me = Rc::downgrade(self);
        v.connect_uri_notify(move |v| {
            let Some(t) = me.upgrade() else { return };
            if let Some(u) = v.uri() {
                if *t.url.borrow() != u.as_str() {
                    t.url.replace(u.to_string());
                    t.bookmarked.set(None);
                }
                if let Some(p) = t.page.borrow().as_ref() {
                    p.set_keyword(&u);
                }
            }
            if let Some(w) = t.win() {
                w.tab_changed(&t);
            }
        });
        let me = Rc::downgrade(self);
        v.connect_favicon_notify(move |v| {
            let Some(t) = me.upgrade() else { return };
            if let Some(p) = t.page.borrow().as_ref() {
                match v.favicon() {
                    Some(tex) => p.set_icon(Some(&tex)),
                    None => p.set_icon(None::<&gio::Icon>),
                }
            };
        });
        let me = Rc::downgrade(self);
        v.connect_estimated_load_progress_notify(move |_| {
            if let Some(t) = me.upgrade() {
                if let Some(w) = t.win() {
                    w.progress_changed(&t);
                }
            }
        });
        let me = Rc::downgrade(self);
        v.connect_is_loading_notify(move |v| {
            if let Some(t) = me.upgrade() {
                if let Some(p) = t.page.borrow().as_ref() {
                    p.set_loading(v.is_loading());
                }
                if let Some(w) = t.win() {
                    w.progress_changed(&t);
                    w.tab_changed(&t);
                }
            }
        });
        let me = Rc::downgrade(self);
        v.connect_is_playing_audio_notify(move |_| {
            if let Some(t) = me.upgrade() {
                t.update_indicator();
            }
        });
        let me = Rc::downgrade(self);
        v.connect_is_muted_notify(move |_| {
            if let Some(t) = me.upgrade() {
                t.update_indicator();
            }
        });
        let me = Rc::downgrade(self);
        v.connect_create(move |_v, action| {
            let t = me.upgrade()?;
            let w = t.win()?;
            let uri = action.request().and_then(|r| r.uri()).map(|u| u.to_string());
            let nt = w.add_tab_related(&t, uri.as_deref());
            let view = nt.view.borrow().clone()?;
            Some(view.upcast())
        });
        let me = Rc::downgrade(self);
        v.connect_decide_policy(move |_v, decision, kind| {
            let Some(t) = me.upgrade() else { return false };
            if kind != webkit::PolicyDecisionType::NavigationAction {
                return false;
            }
            let Some(nd) = decision.downcast_ref::<webkit::NavigationPolicyDecision>() else { return false };
            let Some(action) = nd.navigation_action() else { return false };
            let uri = action.request().and_then(|r| r.uri()).map(|u| u.to_string()).unwrap_or_default();
            let mods = gtk::gdk::ModifierType::from_bits_truncate(action.modifiers());
            let middle = action.mouse_button() == 2;
            let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            if action.navigation_type() == webkit::NavigationType::LinkClicked && (middle || ctrl) && !uri.is_empty() {
                if let Some(w) = t.win() {
                    w.add_tab_after(&t, Some(&uri), mods.contains(gtk::gdk::ModifierType::SHIFT_MASK));
                }
                decision.ignore();
                return true;
            }
            false
        });
        let me = Rc::downgrade(self);
        v.connect_permission_request(move |v, req| {
            let Some(t) = me.upgrade() else { return false };
            crate::window::permission_request(&t, v, req)
        });
        let me = Rc::downgrade(self);
        v.connect_mouse_target_changed(move |_, hit, _| {
            let Some(t) = me.upgrade() else { return };
            let link = if hit.context_is_link() { hit.link_uri().map(|u| u.to_string()) } else { None };
            if let Some(u) = link.as_deref() {
                shared().prefetch_dns_url(u, t.private);
            }
            if let Some(w) = t.win() {
                w.show_status(link);
            }
        });
        let me = Rc::downgrade(self);
        v.connect_enter_fullscreen(move |_| {
            if let Some(w) = me.upgrade().and_then(|t| t.win()) {
                w.set_fullscreen(true);
            }
            false
        });
        let me = Rc::downgrade(self);
        v.connect_leave_fullscreen(move |_| {
            if let Some(w) = me.upgrade().and_then(|t| t.win()) {
                w.set_fullscreen(false);
            }
            false
        });
        let me = Rc::downgrade(self);
        v.connect_web_process_terminated(move |v, reason| {
            let Some(t) = me.upgrade() else { return };
            if reason == webkit::WebProcessTerminationReason::TerminatedByApi {
                return;
            }
            let u = t.url.borrow().clone();
            let msg = if reason == webkit::WebProcessTerminationReason::ExceededMemoryLimit {
                "This page used too much memory and was stopped to keep your computer responsive."
            } else {
                "The page stopped working unexpectedly."
            };
            t.notify_waiters(Err("the page's web process ended".into()));
            let html = crate::pages::error(&shared().palette(), &u, msg);
            let v = v.clone();
            let u2 = u.clone();
            glib::timeout_add_local_once(Duration::from_millis(50), move || v.load_alternate_html(&html, &u2, None));
        });
        let me = Rc::downgrade(self);
        v.connect_close(move |_| {
            if let Some(t) = me.upgrade() {
                if let Some(w) = t.win() {
                    w.close_tab(&t);
                }
            }
        });
        let me = Rc::downgrade(self);
        v.connect_script_dialog(move |_, d| {
            let Some(t) = me.upgrade() else { return false };
            if t.agent.borrow().is_some() && d.dialog_type() == webkit::ScriptDialogType::BeforeUnloadConfirm {
                d.confirm_set_confirmed(true);
                return true;
            }
            false
        });
        if let Some(fc) = v.find_controller() {
            let me = Rc::downgrade(self);
            fc.connect_counted_matches(move |_, n| {
                if let Some(t) = me.upgrade() {
                    t.find_count.set(n);
                    if let Some(w) = t.win() {
                        w.find_result(&t, Some(n));
                    }
                }
            });
            let me = Rc::downgrade(self);
            fc.connect_failed_to_find_text(move |_| {
                if let Some(t) = me.upgrade() {
                    t.find_count.set(0);
                    if let Some(w) = t.win() {
                        w.find_result(&t, Some(0));
                    }
                }
            });
        }
    }
}

impl Drop for Tab {
    fn drop(&mut self) {
        if let Some(sh) = crate::app::try_shared() {
            if let Ok(mut t) = sh.tabs.try_borrow_mut() {
                t.remove(&self.id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::READER_JS;

    #[test]
    fn reader_script_includes_controls_themes_and_responsive_layout() {
        assert!(READER_JS.contains("max-width: 680px"));
        assert!(READER_JS.contains("padding: 20px 18px 72px"));
        assert!(READER_JS.contains("padding: 36px 28px 96px"));
        assert!(READER_JS.contains("line-height: 1.65"));
        assert!(READER_JS.contains("border-radius: 10px"));
        assert!(READER_JS.contains("kb-table-wrap"));
        assert!(READER_JS.contains("data-kb-act"));
        assert!(READER_JS.contains("data-kb-font"));
        assert!(READER_JS.contains("data-kb-theme"));
        assert!(READER_JS.contains("\"Light\""));
        assert!(READER_JS.contains("\"Sepia\""));
        assert!(READER_JS.contains("\"Dark\""));
        assert!(READER_JS.contains("localStorage"));
    }
}
