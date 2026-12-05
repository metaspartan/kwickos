use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;
use webkit::prelude::*;

use crate::app::{now, shared, Shared};
use crate::look::Layout;
use crate::tab::Tab;
use crate::urlx::{Kind, Suggestion};

pub type InfoButton<'a> = (&'a str, bool, Box<dyn Fn()>);

pub struct Win {
    pub window: gtk::ApplicationWindow,
    pub private: bool,
    pub layout: Layout,
    pub tab_overview: adw::TabOverview,
    pub tab_view: adw::TabView,
    pub tab_bar: adw::TabBar,
    pub new_tab_btn: Option<gtk::Button>,
    pub tabstrip: gtk::Box,
    pub vtabs: gtk::ListBox,
    pub vtabs_box: gtk::Box,
    pub chrome: gtk::Box,
    pub bottom_bar: gtk::Box,
    pub desktop_toolbar: Option<gtk::Box>,
    pub desktop_nav: Option<gtk::Box>,
    pub url_clamp: Option<adw::Clamp>,
    pub menu_end: gtk::Box,
    pub tab_btn: adw::TabButton,
    pub menu_btn: gtk::MenuButton,
    pub titlebar: Option<gtk::HeaderBar>,
    pub urlbox: gtk::Box,
    pub url: gtk::Entry,
    pub sec_icon: gtk::Image,
    pub back: gtk::Button,
    pub forward: gtk::Button,
    pub reload: gtk::Button,
    pub clear_url: gtk::Button,
    pub star: gtk::Button,
    pub reader: gtk::Button,
    pub zoom: gtk::Button,
    pub key: gtk::MenuButton,
    pub key_menu: gtk::Popover,
    pub downloads_btn: gtk::MenuButton,
    pub downloads_list: gtk::ListBox,
    pub progress: gtk::ProgressBar,
    pub status: gtk::Label,
    pub findbar: gtk::Revealer,
    pub find_entry: gtk::SearchEntry,
    pub find_label: gtk::Label,
    pub banner: gtk::Revealer,
    pub banner_label: gtk::Label,
    pub infobar: gtk::Revealer,
    pub info_label: gtk::Label,
    pub info_buttons: gtk::Box,
    pub suggest: gtk::Popover,
    pub suggest_list: gtk::ListBox,
    pub suggestions: RefCell<Vec<Suggestion>>,
    pub suggest_gen: Cell<u64>,
    pub editing: Cell<bool>,
    pub url_active: Cell<bool>,
    pub programmatic: Cell<bool>,
    pub tabs: RefCell<Vec<Rc<Tab>>>,
    pub closed: RefCell<Vec<String>>,
    pub logins: RefCell<Vec<crate::passwords::Login>>,
    pub fullscreen: Cell<bool>,
    pub compact: Cell<bool>,
    pub narrow: Cell<bool>,
    pub bar_at_bottom: Cell<bool>,
    pub me: RefCell<Weak<Win>>,
}

fn detach_widget(w: &impl IsA<gtk::Widget>) {
    if let Some(p) = w.parent() {
        if let Ok(b) = p.clone().downcast::<gtk::Box>() {
            b.remove(w);
        } else if let Ok(c) = p.clone().downcast::<adw::Clamp>() {
            c.set_child(gtk::Widget::NONE);
        } else if let Ok(hb) = p.downcast::<gtk::HeaderBar>() {
            hb.remove(w);
        }
    }
}

fn icon_button(icon: &str, tip: &str, action: Option<&str>) -> gtk::Button {
    let b = gtk::Button::from_icon_name(icon);
    b.add_css_class("flat");
    b.set_tooltip_text(Some(tip));
    b.set_valign(gtk::Align::Center);
    b.set_focus_on_click(false);
    if let Some(a) = action {
        b.set_action_name(Some(a));
    }
    b
}

fn main_menu(private: bool) -> gio::Menu {
    let m = gio::Menu::new();
    let s1 = gio::Menu::new();
    s1.append(Some("New Tab"), Some("win.new-tab"));
    s1.append(Some("Tab Overview"), Some("win.tab-overview"));
    s1.append(Some("New Window"), Some("win.new-window"));
    s1.append(Some("New Private Window"), Some("win.new-private"));
    s1.append(Some("Reopen Closed Tab"), Some("win.reopen-tab"));
    m.append_section(None, &s1);
    let zoom = gio::Menu::new();
    zoom.append(Some("Zoom Out"), Some("win.zoom-out"));
    zoom.append(Some("Actual Size"), Some("win.zoom-reset"));
    zoom.append(Some("Zoom In"), Some("win.zoom-in"));
    m.append_section(Some("Zoom"), &zoom);
    let s2 = gio::Menu::new();
    s2.append(Some("Find in Page\u{2026}"), Some("win.find"));
    s2.append(Some("Reader View"), Some("win.reader"));
    s2.append(Some("Request Mobile Site"), Some("win.mobile-site"));
    s2.append(Some("Print\u{2026}"), Some("win.print"));
    s2.append(Some("Save as PDF"), Some("win.save-pdf"));
    m.append_section(None, &s2);
    let s3 = gio::Menu::new();
    if !private {
        s3.append(Some("History"), Some("win.history"));
    }
    s3.append(Some("Bookmarks"), Some("win.bookmarks"));
    s3.append(Some("Downloads"), Some("win.downloads"));
    s3.append(Some("Import Bookmarks\u{2026}"), Some("win.import"));
    m.append_section(None, &s3);
    let s4 = gio::Menu::new();
    s4.append(Some("Vertical Tabs"), Some("win.vertical-tabs"));
    s4.append(Some("Settings"), Some("win.settings"));
    s4.append(Some("Web Inspector"), Some("win.inspector"));
    s4.append(Some("About K Browser"), Some("win.about"));
    m.append_section(None, &s4);
    m
}

pub fn win_for_view(v: &webkit::WebView) -> Option<Rc<Win>> {
    let sh = shared();
    let wins = sh.windows.borrow().clone();
    wins.into_iter().find(|w| w.tabs.borrow().iter().any(|t| t.view.borrow().as_ref() == Some(v)))
}

impl Win {
    pub fn new(sh: &Rc<Shared>, private: bool) -> Rc<Win> {
        let layout = crate::app::current_layout();
        let window = gtk::ApplicationWindow::new(&sh.app);
        let (init_w, init_h, start_narrow) = gdk::Display::default()
            .and_then(|d| d.monitors().item(0))
            .and_then(|m| m.downcast::<gdk::Monitor>().ok())
            .map(|m| {
                let g = m.geometry();
                let mw = g.width().max(320);
                let mh = g.height().max(320);
                let narrow = mw <= 680;
                let w = if narrow { mw } else { 1280.min(mw) };
                let h = if narrow { mh } else { 820.min(mh) };
                (w, h, narrow)
            })
            .unwrap_or((1280, 820, false));
        window.set_default_size(init_w, init_h);
        if start_narrow {
            window.maximize();
        }
        window.set_title(Some(if private { "Private Browsing \u{2014} K Browser" } else { "K Browser" }));
        window.add_css_class("kb-window");
        window.add_css_class(&format!("kb-{}", layout.id()));
        if private {
            window.add_css_class("kb-private");
        }
        let tab_view = adw::TabView::new();
        tab_view.set_hexpand(true);
        tab_view.set_vexpand(true);
        tab_view.set_shortcuts(adw::TabViewShortcuts::empty());
        let tab_overview = adw::TabOverview::new();
        tab_overview.set_view(Some(&tab_view));
        tab_overview.set_enable_new_tab(true);
        tab_overview.set_enable_search(true);
        tab_overview.set_show_start_title_buttons(false);
        tab_overview.set_show_end_title_buttons(false);
        let tab_btn = adw::TabButton::new();
        tab_btn.set_view(Some(&tab_view));
        tab_btn.add_css_class("kb-tab-btn");
        tab_btn.set_tooltip_text(Some("Tab Overview"));
        tab_btn.set_valign(gtk::Align::Center);
        tab_btn.set_action_name(Some("win.tab-overview"));
        let tab_bar = adw::TabBar::new();
        tab_bar.set_view(Some(&tab_view));
        tab_bar.set_autohide(layout != Layout::Redmond);
        tab_bar.set_expand_tabs(layout != Layout::Redmond);
        tab_bar.set_hexpand(true);
        if layout == Layout::Redmond {
            let new_tab_btn = icon_button("kb-new-tab-symbolic", "New Tab", Some("win.new-tab"));
            tab_bar.set_end_action_widget(Some(&new_tab_btn));
        }
        let tabstrip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabstrip.add_css_class("kb-tabstrip");
        let back = icon_button("kb-back-symbolic", "Back", Some("win.back"));
        let forward = icon_button("kb-forward-symbolic", "Forward", Some("win.forward"));
        let reload = icon_button("kb-reload-symbolic", "Reload", Some("win.reload"));
        let clear_url = icon_button("kb-close-symbolic", "Clear address", None);
        clear_url.add_css_class("kb-url-clear");
        clear_url.set_visible(false);
        let star = icon_button("kb-star-symbolic", "Bookmark this page", Some("win.bookmark"));
        let reader = icon_button("kb-reader-symbolic", "Reader View", Some("win.reader"));
        reader.set_visible(false);
        let zoom = gtk::Button::with_label("100%");
        zoom.add_css_class("flat");
        zoom.add_css_class("kb-zoom");
        zoom.set_action_name(Some("win.zoom-reset"));
        zoom.set_tooltip_text(Some("Reset zoom"));
        zoom.set_visible(false);
        zoom.set_valign(gtk::Align::Center);
        let key_menu = gtk::Popover::new();
        let key = gtk::MenuButton::new();
        key.set_icon_name("kb-key-symbolic");
        key.add_css_class("flat");
        key.set_tooltip_text(Some("Saved passwords for this site"));
        key.set_popover(Some(&key_menu));
        key.set_visible(false);
        key.set_valign(gtk::Align::Center);
        let sec_icon = gtk::Image::from_icon_name("kb-search-symbolic");
        sec_icon.add_css_class("kb-sec");
        let url = gtk::Entry::new();
        url.set_hexpand(true);
        url.set_width_chars(4);
        url.add_css_class("kb-url");
        url.set_placeholder_text(Some("Search or enter address"));
        url.set_input_purpose(gtk::InputPurpose::Url);
        url.set_input_hints(gtk::InputHints::NO_SPELLCHECK | gtk::InputHints::NO_EMOJI);
        let urlbox = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        urlbox.add_css_class("kb-urlbox");
        urlbox.set_hexpand(true);
        urlbox.append(&sec_icon);
        urlbox.append(&url);
        urlbox.append(&zoom);
        urlbox.append(&reader);
        urlbox.append(&key);
        urlbox.append(&star);
        urlbox.append(&clear_url);
        let downloads_list = gtk::ListBox::new();
        downloads_list.set_selection_mode(gtk::SelectionMode::None);
        downloads_list.add_css_class("kb-downloads");
        let dl_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).max_content_height(420).min_content_width(280).child(&downloads_list).build();
        let dl_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        dl_box.append(&dl_scroll);
        let dl_all = gtk::Button::with_label("Show All Downloads");
        dl_all.add_css_class("flat");
        dl_all.set_action_name(Some("win.downloads"));
        dl_box.append(&dl_all);
        let dl_pop = gtk::Popover::new();
        dl_pop.set_child(Some(&dl_box));
        let downloads_btn = gtk::MenuButton::new();
        downloads_btn.set_icon_name("kb-download-symbolic");
        downloads_btn.add_css_class("flat");
        downloads_btn.add_css_class("kb-nav-btn");
        downloads_btn.set_tooltip_text(Some("Downloads"));
        downloads_btn.set_popover(Some(&dl_pop));
        downloads_btn.set_visible(false);
        downloads_btn.set_valign(gtk::Align::Center);
        let menu_btn = gtk::MenuButton::new();
        menu_btn.set_icon_name("kb-menu-symbolic");
        menu_btn.add_css_class("flat");
        menu_btn.add_css_class("kb-menu-btn");
        menu_btn.set_tooltip_text(Some("Menu"));
        menu_btn.set_menu_model(Some(&main_menu(private)));
        menu_btn.set_valign(gtk::Align::Center);
        let progress = gtk::ProgressBar::new();
        progress.add_css_class("kb-progress");
        progress.set_valign(gtk::Align::Start);
        progress.set_visible(false);
        progress.set_can_target(false);
        let status = gtk::Label::new(None);
        status.add_css_class("kb-status");
        status.set_halign(gtk::Align::Start);
        status.set_valign(gtk::Align::End);
        status.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        status.set_max_width_chars(80);
        status.set_visible(false);
        status.set_can_target(false);
        let find_entry = gtk::SearchEntry::new();
        find_entry.set_placeholder_text(Some("Find in page"));
        find_entry.set_width_chars(6);
        find_entry.set_hexpand(true);
        let find_label = gtk::Label::new(None);
        find_label.add_css_class("kb-dim");
        find_label.add_css_class("kb-find-count");
        find_label.set_single_line_mode(true);
        find_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let find_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        find_box.add_css_class("kb-findbar");
        find_box.append(&find_entry);
        find_box.append(&icon_button("kb-up-symbolic", "Previous match", Some("win.find-prev")));
        find_box.append(&icon_button("kb-down-symbolic", "Next match", Some("win.find-next")));
        find_box.append(&find_label);
        find_box.append(&icon_button("kb-close-symbolic", "Close", Some("win.find-close")));
        let findbar = gtk::Revealer::new();
        findbar.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        findbar.set_child(Some(&find_box));
        let banner_label = gtk::Label::new(None);
        banner_label.set_xalign(0.0);
        banner_label.set_hexpand(true);
        banner_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let banner_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        banner_box.add_css_class("kb-agent-banner");
        let bicon = gtk::Image::from_icon_name("kb-agent-symbolic");
        banner_box.append(&bicon);
        banner_box.append(&banner_label);
        let stop_btn = gtk::Button::with_label("Stop");
        stop_btn.connect_clicked(|_| crate::agent::stop_all());
        banner_box.append(&stop_btn);
        let banner = gtk::Revealer::new();
        banner.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        banner.set_child(Some(&banner_box));
        let info_label = gtk::Label::new(None);
        info_label.set_xalign(0.0);
        info_label.set_hexpand(true);
        info_label.set_wrap(true);
        let info_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let info_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        info_box.add_css_class("kb-infobar");
        info_box.append(&gtk::Image::from_icon_name("kb-key-symbolic"));
        info_box.append(&info_label);
        info_box.append(&info_buttons);
        let infobar = gtk::Revealer::new();
        infobar.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        infobar.set_child(Some(&info_box));
        let suggest_list = gtk::ListBox::new();
        suggest_list.set_selection_mode(gtk::SelectionMode::Single);
        suggest_list.set_activate_on_single_click(true);
        let suggest_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        suggest_box.add_css_class("kb-suggest");
        suggest_box.append(&suggest_list);
        let suggest = gtk::Popover::new();
        suggest.set_child(Some(&suggest_box));
        suggest.set_autohide(false);
        suggest.set_has_arrow(false);
        suggest.set_can_focus(false);
        suggest.set_position(gtk::PositionType::Bottom);
        suggest.set_halign(gtk::Align::Start);
        suggest.add_css_class("kb-suggest-popover");
        suggest.set_parent(&urlbox);
        let vtabs = gtk::ListBox::new();
        vtabs.set_selection_mode(gtk::SelectionMode::Single);
        let vnew = gtk::Button::new();
        let vnew_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        vnew_box.append(&gtk::Image::from_icon_name("kb-new-tab-symbolic"));
        vnew_box.append(&gtk::Label::new(Some("New Tab")));
        vnew.set_child(Some(&vnew_box));
        vnew.add_css_class("flat");
        vnew.set_action_name(Some("win.new-tab"));
        vnew.set_margin_start(6);
        vnew.set_margin_end(6);
        vnew.set_margin_top(6);
        let vscroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&vtabs).build();
        let vtabs_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        vtabs_box.add_css_class("kb-vtabs");
        vtabs_box.set_size_request(232, -1);
        vtabs_box.append(&vnew);
        vtabs_box.append(&vscroll);
        let menu_end = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        menu_end.append(&tab_btn);
        menu_end.append(&downloads_btn);
        menu_end.append(&menu_btn);
        let chrome = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let bottom_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        bottom_bar.add_css_class("kb-bottom-bar");
        bottom_bar.set_visible(false);
        let mut desktop_toolbar = None;
        let mut desktop_nav = None;
        let mut url_clamp = None;
        let mut titlebar = None;
        let mut new_tab_btn = None;
        match layout {
            Layout::Cupertino => {
                urlbox.append(&reload);
                let tb = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                tb.add_css_class("kb-toolbar");
                tb.append(&back);
                tb.append(&forward);
                let clamp = adw::Clamp::builder().maximum_size(760).tightening_threshold(520).child(&urlbox).hexpand(true).build();
                tb.append(&clamp);
                let nt = icon_button("kb-new-tab-symbolic", "New Tab", Some("win.new-tab"));
                menu_end.prepend(&nt);
                new_tab_btn = Some(nt);
                tb.append(&menu_end);
                chrome.append(&tb);
                tabstrip.append(&tab_bar);
                chrome.append(&tabstrip);
                desktop_toolbar = Some(tb);
                url_clamp = Some(clamp);
            }
            Layout::Redmond => {
                let hb = gtk::HeaderBar::new();
                hb.add_css_class("kb-titletabs");
                hb.set_decoration_layout(Some("icon:minimize,maximize,close"));
                tabstrip.append(&tab_bar);
                tabstrip.set_hexpand(true);
                hb.set_title_widget(Some(&tabstrip));
                window.set_titlebar(Some(&hb));
                titlebar = Some(hb);
                let tb = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                tb.add_css_class("kb-toolbar");
                tb.append(&back);
                tb.append(&forward);
                tb.append(&reload);
                tb.append(&urlbox);
                tb.append(&menu_end);
                chrome.append(&tb);
                desktop_toolbar = Some(tb);
            }
            Layout::Helsinki => {
                let hb = gtk::HeaderBar::new();
                hb.add_css_class("kb-header");
                let nav = gtk::Box::new(gtk::Orientation::Horizontal, 2);
                nav.append(&back);
                nav.append(&forward);
                nav.append(&reload);
                hb.pack_start(&nav);
                let clamp = adw::Clamp::builder().maximum_size(720).tightening_threshold(480).child(&urlbox).hexpand(true).build();
                hb.set_title_widget(Some(&clamp));
                hb.pack_end(&menu_end);
                let nt = icon_button("kb-new-tab-symbolic", "New Tab", Some("win.new-tab"));
                hb.pack_end(&nt);
                new_tab_btn = Some(nt);
                window.set_titlebar(Some(&hb));
                titlebar = Some(hb);
                tabstrip.append(&tab_bar);
                chrome.append(&tabstrip);
                desktop_nav = Some(nav);
                url_clamp = Some(clamp);
            }
        }
        let overlay = gtk::Overlay::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        content.append(&vtabs_box);
        content.append(&tab_view);
        overlay.set_child(Some(&content));
        overlay.add_overlay(&progress);
        overlay.add_overlay(&status);
        overlay.set_vexpand(true);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&chrome);
        root.append(&banner);
        root.append(&infobar);
        root.append(&overlay);
        root.append(&findbar);
        root.append(&bottom_bar);
        tab_overview.set_child(Some(&root));
        let bp_bin = adw::BreakpointBin::new();
        bp_bin.set_size_request(320, 320);
        bp_bin.set_child(Some(&tab_overview));
        let compact_bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            760.0,
            adw::LengthUnit::Px,
        ));
        let narrow_bp = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            680.0,
            adw::LengthUnit::Px,
        ));
        bp_bin.add_breakpoint(compact_bp.clone());
        bp_bin.add_breakpoint(narrow_bp.clone());
        window.set_child(Some(&bp_bin));
        let w = Rc::new(Win {
            window,
            private,
            layout,
            tab_overview,
            tab_view,
            tab_bar,
            new_tab_btn,
            tabstrip,
            vtabs,
            vtabs_box,
            chrome,
            bottom_bar,
            desktop_toolbar,
            desktop_nav,
            url_clamp,
            menu_end,
            tab_btn,
            menu_btn,
            titlebar,
            urlbox,
            url,
            sec_icon,
            back,
            forward,
            reload,
            clear_url,
            star,
            reader,
            zoom,
            key,
            key_menu,
            downloads_btn,
            downloads_list,
            progress,
            status,
            findbar,
            find_entry,
            find_label,
            banner,
            banner_label,
            infobar,
            info_label,
            info_buttons,
            suggest,
            suggest_list,
            suggestions: RefCell::new(Vec::new()),
            suggest_gen: Cell::new(0),
            editing: Cell::new(false),
            url_active: Cell::new(false),
            programmatic: Cell::new(false),
            tabs: RefCell::new(Vec::new()),
            closed: RefCell::new(Vec::new()),
            logins: RefCell::new(Vec::new()),
            fullscreen: Cell::new(false),
            compact: Cell::new(init_w <= 760),
            narrow: Cell::new(start_narrow),
            bar_at_bottom: Cell::new(false),
            me: RefCell::new(Weak::new()),
        });
        w.me.replace(Rc::downgrade(&w));
        let me = w.weak();
        bp_bin.connect_current_breakpoint_notify(move |bin| {
            let Some(w) = me.upgrade() else { return };
            let cur = bin.current_breakpoint();
            let narrow = cur.as_ref() == Some(&narrow_bp);
            let compact = narrow || cur.as_ref() == Some(&compact_bp);
            w.compact.set(compact);
            w.narrow.set(narrow);
            w.update_adaptive();
        });
        sh.windows.borrow_mut().push(w.clone());
        sh.last_window.replace(Rc::downgrade(&w));
        w.setup();
        w.update_adaptive();
        w.refresh_downloads();
        crate::agent::refresh_banners();
        w
    }

    fn weak(&self) -> Weak<Win> {
        self.me.borrow().clone()
    }

    fn action<F: Fn(&Rc<Win>) + 'static>(&self, name: &str, f: F) {
        let a = gio::SimpleAction::new(name, None);
        let me = self.weak();
        a.connect_activate(move |_, _| {
            if let Some(w) = me.upgrade() {
                f(&w);
            }
        });
        self.window.add_action(&a);
    }

    fn setup(self: &Rc<Self>) {
        self.action("new-tab", |w| {
            w.add_tab(None, true, false);
            if !shared().tablet_mode.get() && !w.narrow.get() {
                w.focus_url();
            }
        });
        self.action("close-tab", |w| {
            if let Some(t) = w.current_tab() {
                w.close_tab(&t);
            }
        });
        self.action("reopen-tab", |w| {
            let u = w.closed.borrow_mut().pop();
            if let Some(u) = u {
                w.add_tab(Some(&u), true, false);
            }
        });
        self.action("new-window", |_| crate::app::open_urls(Vec::new(), false, true));
        self.action("new-private", |_| crate::app::open_urls(Vec::new(), true, true));
        self.action("close-window", |w| w.window.close());
        self.action("reload", |w| {
            if let Some(t) = w.current_tab() {
                match t.view.borrow().as_ref() {
                    Some(v) if v.is_loading() => v.stop_loading(),
                    Some(v) => v.reload(),
                    None => {
                        t.ensure_view();
                    }
                }
            }
        });
        self.action("reload-hard", |w| {
            if let Some(v) = w.current_view() {
                v.reload_bypass_cache();
            }
        });
        self.action("stop", |w| {
            if w.tab_overview.is_open() {
                w.tab_overview.set_open(false);
                return;
            }
            if w.findbar.reveals_child() {
                w.close_find();
                return;
            }
            if w.editing.get() {
                w.end_editing(true);
                return;
            }
            if let Some(v) = w.current_view() {
                if v.is_loading() {
                    v.stop_loading();
                }
            }
        });
        self.action("tab-overview", |w| {
            w.tab_overview.set_open(!w.tab_overview.is_open());
        });
        self.action("back", |w| {
            if let Some(v) = w.current_view() {
                v.go_back();
            }
        });
        self.action("forward", |w| {
            if let Some(v) = w.current_view() {
                v.go_forward();
            }
        });
        self.action("home", |w| {
            let home = shared().prefs.borrow().homepage.clone();
            if let Some(t) = w.current_tab() {
                t.load(&home);
            }
        });
        self.action("focus-url", |w| w.focus_url());
        self.action("find", |w| w.open_find());
        self.action("find-next", |w| {
            if !w.findbar.reveals_child() {
                w.open_find();
                return;
            }
            if let Some(fc) = w.current_view().and_then(|v| v.find_controller()) {
                fc.search_next();
            }
        });
        self.action("find-prev", |w| {
            if let Some(fc) = w.current_view().and_then(|v| v.find_controller()) {
                fc.search_previous();
            }
        });
        self.action("find-close", |w| w.close_find());
        self.action("zoom-in", |w| w.zoom_step(1));
        self.action("zoom-out", |w| w.zoom_step(-1));
        self.action("zoom-reset", |w| w.zoom_step(0));
        self.action("print", |w| {
            if let Some(v) = w.current_view() {
                let op = webkit::PrintOperation::new(&v);
                op.run_dialog(Some(&w.window));
            }
        });
        self.action("save-pdf", |w| w.save_pdf());
        self.action("reader", |w| {
            if let Some(t) = w.current_tab() {
                if t.reader_ok.get() || t.reader_on.get() {
                    t.toggle_reader();
                }
            }
        });
        self.action("bookmark", |w| w.toggle_bookmark());
        self.action("history", |w| {
            w.add_tab(Some("kwick:history"), true, false);
        });
        self.action("bookmarks", |w| {
            w.add_tab(Some("kwick:bookmarks"), true, false);
        });
        self.action("downloads", |w| {
            w.add_tab(Some("kwick:downloads"), true, false);
        });
        self.action("import", crate::prefs_ui::import_dialog);
        self.action("settings", crate::prefs_ui::settings_dialog);
        self.action("about", |w| {
            let a = adw::AboutDialog::builder()
                .application_name("K Browser")
                .application_icon("kwick-browser")
                .developer_name("KwickOS")
                .version(env!("CARGO_PKG_VERSION"))
                .comments("A fast, low-memory web browser for KwickOS that AI agents can drive safely.")
                .license_type(gtk::License::MitX11)
                .website("https://metaspartan.github.io/kwickos")
                .build();
            let wk = format!("WebKitGTK {}.{}.{}", webkit::functions::major_version(), webkit::functions::minor_version(), webkit::functions::micro_version());
            a.set_debug_info(&wk);
            a.present(Some(&w.window));
        });
        self.action("inspector", |w| {
            if let Some(i) = w.current_view().and_then(|v| v.inspector()) {
                i.show();
            }
        });
        self.action("view-source", |w| {
            if let Some(t) = w.current_tab() {
                let u = t.url.borrow().clone();
                if u.starts_with("http") {
                    w.add_tab(Some(&format!("view-source:{u}")), true, false);
                }
            }
        });
        self.action("next-tab", |w| {
            if !w.tab_view.select_next_page() {
                if let Some(first) = w.tab_view.pages().item(0).and_downcast::<adw::TabPage>() {
                    w.tab_view.set_selected_page(&first);
                }
            }
        });
        self.action("prev-tab", |w| {
            if !w.tab_view.select_previous_page() {
                let n = w.tab_view.n_pages();
                if let Some(last) = w.tab_view.pages().item((n - 1).max(0) as u32).and_downcast::<adw::TabPage>() {
                    w.tab_view.set_selected_page(&last);
                }
            }
        });
        self.action("fullscreen", |w| {
            if w.window.is_fullscreen() {
                w.window.unfullscreen();
            } else {
                w.window.fullscreen();
            }
        });
        let sel = gio::SimpleAction::new("select-tab", Some(glib::VariantTy::INT32));
        let me = self.weak();
        sel.connect_activate(move |_, p| {
            let (Some(w), Some(i)) = (me.upgrade(), p.and_then(|p| p.get::<i32>())) else { return };
            let n = w.tab_view.n_pages();
            let idx = if i == 9 { n - 1 } else { (i - 1).min(n - 1) };
            if let Some(pg) = w.tab_view.pages().item(idx.max(0) as u32).and_downcast::<adw::TabPage>() {
                w.tab_view.set_selected_page(&pg);
            }
        });
        self.window.add_action(&sel);
        let vt = gio::SimpleAction::new_stateful("vertical-tabs", None, &shared().prefs.borrow().vertical_tabs.to_variant());
        vt.connect_activate(|a, _| {
            let on = !a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
            let sh = shared();
            sh.prefs.borrow_mut().vertical_tabs = on;
            sh.save_prefs();
            for w in sh.windows.borrow().iter() {
                w.apply_vertical(on);
            }
        });
        self.window.add_action(&vt);
        let ms = gio::SimpleAction::new_stateful("mobile-site", None, &false.to_variant());
        let me = self.weak();
        ms.connect_activate(move |a, _| {
            let Some(w) = me.upgrade() else { return };
            let Some(t) = w.current_tab() else { return };
            let next = !t.mobile_ua.get();
            a.set_state(&next.to_variant());
            t.set_mobile_ua(next);
        });
        self.window.add_action(&ms);

        let me = self.weak();
        self.tab_overview.connect_create_tab(move |_| {
            let w = me.upgrade().expect("window");
            let t = w.add_tab(None, true, false);
            let page = t.page.borrow().clone().expect("tab page");
            page
        });

        let me = self.weak();
        self.tab_view.connect_selected_page_notify(move |tv| {
            let Some(w) = me.upgrade() else { return };
            let Some(page) = tv.selected_page() else { return };
            if let Some(t) = w.tab_for_page(&page) {
                t.wake();
                w.tab_changed(&t);
                w.progress_changed(&t);
                w.close_find();
                w.hide_infobar();
                if t.logins.borrow().is_empty() {
                    w.clear_logins();
                } else {
                    let cached = t.logins.borrow().clone();
                    w.set_logins(&t, cached);
                }
                let idx = tv.page_position(&page);
                if let Some(row) = w.vtabs.row_at_index(idx) {
                    if w.vtabs.selected_row().as_ref() != Some(&row) {
                        w.vtabs.select_row(Some(&row));
                    }
                }
                let u = t.url.borrow().clone();
                if u == "kwick:newtab" && !w.editing.get() && !shared().tablet_mode.get() && !w.narrow.get() {
                    w.focus_url();
                } else if let Some(v) = t.view.borrow().as_ref() {
                    v.grab_focus();
                }

            }
            shared().mark_session_dirty();
        });
        let me = self.weak();
        self.tab_view.connect_close_page(move |tv, page| {
            if let Some(w) = me.upgrade() {
                if let Some(t) = w.tab_for_page(page) {
                    let u = t.url.borrow().clone();
                    if !u.is_empty() && u != "kwick:newtab" && !w.private {
                        w.closed.borrow_mut().push(u);
                    }
                    let v = t.view.borrow_mut().take();
                    if let Some(v) = v {
                        v.stop_loading();
                        t.release_process(&v);
                    }
                }
            }
            tv.close_page_finish(page, true);
            glib::Propagation::Stop
        });
        let me = self.weak();
        self.tab_view.connect_page_detached(move |tv, page, _| {
            let Some(w) = me.upgrade() else { return };
            let child = page.child();
            w.tabs.borrow_mut().retain(|t| t.container.upcast_ref::<gtk::Widget>() != &child);
            shared().mark_session_dirty();
            if tv.n_pages() == 0 && !tv.is_transferring_page() {
                w.window.close();
            }
        });
        let me = self.weak();
        self.tab_view.connect_indicator_activated(move |_, page| {
            if let Some(t) = me.upgrade().and_then(|w| w.tab_for_page(page)) {
                if let Some(v) = t.view.borrow().as_ref() {
                    v.set_is_muted(!v.is_muted());
                }
            }
        });
        let me = self.weak();
        self.tab_view.connect_setup_menu(move |_, page| {
            let Some(w) = me.upgrade() else { return };
            let m = gio::Menu::new();
            if page.is_some() {
                m.append(Some("Reload"), Some("win.reload"));
                m.append(Some("Duplicate"), Some("win.tab-duplicate"));
                m.append(Some("Close Other Tabs"), Some("win.tab-close-others"));
                m.append(Some("Close Tab"), Some("win.close-tab"));
                if let Some(p) = page {
                    w.tab_view.set_selected_page(p);
                }
            }
            w.tab_view.set_menu_model(Some(&m));
        });
        self.action("tab-duplicate", |w| {
            if let Some(t) = w.current_tab() {
                let u = t.url.borrow().clone();
                w.add_tab_after(&t, Some(&u), true);
            }
        });
        self.action("tab-close-others", |w| {
            if let Some(p) = w.tab_view.selected_page() {
                w.tab_view.close_other_pages(&p);
            }
        });

        let pages = self.tab_view.pages();
        let me = self.weak();
        self.vtabs.bind_model(Some(&pages), move |obj| {
            let page = obj.clone().downcast::<adw::TabPage>().expect("tab page");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let icon = gtk::Image::new();
            icon.set_pixel_size(16);
            page.bind_property("icon", &icon, "gicon").sync_create().build();
            let fallback = page.icon().is_none();
            if fallback {
                icon.set_icon_name(Some("kb-globe-symbolic"));
            }
            let label = gtk::Label::new(None);
            label.set_xalign(0.0);
            label.set_hexpand(true);
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.add_css_class("kb-vtab-title");
            page.bind_property("title", &label, "label").sync_create().build();
            let close = gtk::Button::from_icon_name("kb-close-symbolic");
            close.add_css_class("flat");
            close.add_css_class("circular");
            let me2 = me.clone();
            let pg = page.clone();
            close.connect_clicked(move |_| {
                if let Some(w) = me2.upgrade() {
                    w.tab_view.close_page(&pg);
                }
            });
            let spinner = adw::Spinner::new();
            page.bind_property("loading", &spinner, "visible").sync_create().build();
            row.append(&icon);
            row.append(&label);
            row.append(&spinner);
            row.append(&close);
            row.upcast()
        });
        let me = self.weak();
        self.vtabs.connect_row_selected(move |_, row| {
            let (Some(w), Some(row)) = (me.upgrade(), row) else { return };
            if let Some(p) = w.tab_view.pages().item(row.index() as u32).and_downcast::<adw::TabPage>() {
                if w.tab_view.selected_page().as_ref() != Some(&p) {
                    w.tab_view.set_selected_page(&p);
                }
            }
        });

        let me = self.weak();
        self.tab_bar.connect_tabs_revealed_notify(move |_| {
            if let Some(w) = me.upgrade() {
                w.apply_vertical(shared().prefs.borrow().vertical_tabs);
            }
        });
        self.setup_url();
        self.setup_find();

        let me = self.weak();
        self.window.connect_close_request(move |_| {
            let Some(w) = me.upgrade() else { return glib::Propagation::Proceed };
            let sh = shared();
            if !w.private && sh.normal_windows().len() == 1 {
                crate::app::save_session();
            }
            sh.windows.borrow_mut().retain(|x| !Rc::ptr_eq(x, &w));
            for t in w.tabs.borrow().iter() {
                if let Some(v) = t.view.borrow().as_ref() {
                    v.terminate_web_process();
                }
            }
            w.tabs.borrow_mut().clear();
            w.suggest.unparent();
            if w.private && !sh.windows.borrow().iter().any(|x| x.private) {
                sh.private.replace(None);
            }
            if !w.private {
                sh.mark_session_dirty();
            }
            glib::Propagation::Proceed
        });
        let me = self.weak();
        self.window.connect_is_active_notify(move |win| {
            if win.is_active() {
                if let Some(w) = me.upgrade() {
                    shared().last_window.replace(Rc::downgrade(&w));
                }
            }
        });
        let me = self.weak();
        self.window.connect_map(move |_| {
            if let Some(w) = me.upgrade() {
                if shared().tablet_mode.get() || w.narrow.get() {
                    if let Some(v) = w.current_view() {
                        v.grab_focus();
                    }
                }
            }
        });
        let me = self.weak();
        self.window.connect_fullscreened_notify(move |win| {
            if let Some(w) = me.upgrade() {
                w.fullscreen.set(win.is_fullscreen());
                w.update_chrome_visibility();
            }
        });

    }

    fn setup_url(self: &Rc<Self>) {
        let me = self.weak();
        self.url.connect_activate(move |e| {
            let Some(w) = me.upgrade() else { return };
            let sel = w.suggest_list.selected_row().map(|r| r.index());
            let target = match sel {
                Some(i) if i >= 0 && w.suggest.is_visible() => w.suggestions.borrow().get(i as usize).map(|s| s.url.clone()),
                _ => shared().resolve_input(&e.text()),
            };
            w.end_editing(false);
            if let Some(u) = target {
                w.navigate(&u);
            }
        });
        let me = self.weak();
        self.clear_url.connect_clicked(move |_| {
            let Some(w) = me.upgrade() else { return };
            w.editing.set(true);
            w.url_active.set(true);
            w.programmatic.set(true);
            w.url.set_text("");
            w.programmatic.set(false);
            w.suggest_gen.set(w.suggest_gen.get() + 1);
            w.suggest.popdown();
            w.url.grab_focus();
            w.update_url_buttons();
        });
        let me = self.weak();
        self.url.connect_changed(move |e| {
            let Some(w) = me.upgrade() else { return };
            if w.programmatic.get() || !e.has_focus() && !w.url_focused() {
                return;
            }
            w.editing.set(true);
            w.update_url_buttons();
            w.update_suggestions();
        });
        let focus = gtk::EventControllerFocus::new();
        let me = self.weak();
        focus.connect_enter(move |_| {
            if let Some(w) = me.upgrade() {
                w.url_active.set(true);
                w.urlbox.add_css_class("focused");
                w.update_url_buttons();
                let e = w.url.clone();
                glib::idle_add_local_once(move || e.select_region(0, -1));
            }
        });
        let me = self.weak();
        focus.connect_leave(move |_| {
            if let Some(w) = me.upgrade() {
                w.urlbox.remove_css_class("focused");
                let me2 = Rc::downgrade(&w);
                glib::timeout_add_local_once(Duration::from_millis(150), move || {
                    if let Some(w) = me2.upgrade() {
                        if !w.url_focused() {
                            w.end_editing(true);
                        }
                    }
                });
            }
        });
        self.url.add_controller(focus);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = self.weak();
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(w) = me.upgrade() else { return glib::Propagation::Proceed };
            if !w.suggest.is_visible() {
                if key == gdk::Key::Escape && w.editing.get() {
                    w.end_editing(true);
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }
            let n = w.suggestions.borrow().len() as i32;
            let cur = w.suggest_list.selected_row().map(|r| r.index()).unwrap_or(-1);
            let next = match key {
                gdk::Key::Down | gdk::Key::KP_Down => Some((cur + 1).min(n - 1)),
                gdk::Key::Up | gdk::Key::KP_Up => Some(cur - 1),
                gdk::Key::Escape => {
                    w.end_editing(true);
                    return glib::Propagation::Stop;
                }
                _ => None,
            };
            match next {
                Some(i) if i >= 0 => {
                    if let Some(r) = w.suggest_list.row_at_index(i) {
                        w.suggest_list.select_row(Some(&r));
                        let s = w.suggestions.borrow().get(i as usize).cloned();
                        if let Some(s) = s {
                            w.programmatic.set(true);
                            let txt = if s.kind == Kind::Search || s.kind == Kind::Remote { s.title.clone() } else { s.url.clone() };
                            w.url.set_text(&txt);
                            w.url.set_position(-1);
                            w.programmatic.set(false);
                        }
                    }
                    glib::Propagation::Stop
                }
                Some(_) => {
                    w.suggest_list.unselect_all();
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        self.url.add_controller(keys);
        let me = self.weak();
        self.suggest_list.connect_row_activated(move |_, row| {
            let Some(w) = me.upgrade() else { return };
            let u = w.suggestions.borrow().get(row.index() as usize).map(|s| s.url.clone());
            w.end_editing(false);
            if let Some(u) = u {
                w.navigate(&u);
            }
        });
        let swipe = gtk::GestureSwipe::new();
        swipe.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = self.weak();
        swipe.connect_swipe(move |_, vx, vy| {
            let Some(w) = me.upgrade() else { return };
            if (w.editing.get() && w.url_focused()) || w.tab_view.n_pages() < 2 {
                return;
            }
            if vx.abs() < 180.0 || vx.abs() < vy.abs() * 1.4 {
                return;
            }
            if vx < 0.0 {
                if !w.tab_view.select_next_page() {
                    if let Some(first) = w.tab_view.pages().item(0).and_downcast::<adw::TabPage>() {
                        w.tab_view.set_selected_page(&first);
                    }
                }
            } else if !w.tab_view.select_previous_page() {
                let n = w.tab_view.n_pages();
                if let Some(last) = w.tab_view.pages().item((n - 1).max(0) as u32).and_downcast::<adw::TabPage>() {
                    w.tab_view.set_selected_page(&last);
                }
            }
        });
        self.urlbox.add_controller(swipe);
    }

    fn url_focused(&self) -> bool {
        self.url.has_focus() || self.url.focus_child().is_some() || gtk::prelude::GtkWindowExt::focus(&self.window).map(|f| f.is_ancestor(&self.url) || f == *self.url.upcast_ref::<gtk::Widget>()).unwrap_or(false)
    }

    fn setup_find(self: &Rc<Self>) {
        let me = self.weak();
        self.find_entry.connect_search_changed(move |e| {
            let Some(w) = me.upgrade() else { return };
            let Some(fc) = w.current_view().and_then(|v| v.find_controller()) else { return };
            let text = e.text();
            if text.is_empty() {
                fc.search_finish();
                w.find_label.set_text("");
                w.find_entry.remove_css_class("error");
                return;
            }
            let opts = (webkit::FindOptions::CASE_INSENSITIVE | webkit::FindOptions::WRAP_AROUND).bits();
            fc.count_matches(&text, opts, 1000);
            fc.search(&text, opts, 1000);
        });
        let me = self.weak();
        self.find_entry.connect_activate(move |_| {
            if let Some(fc) = me.upgrade().and_then(|w| w.current_view()).and_then(|v| v.find_controller()) {
                fc.search_next();
            }
        });
        let me = self.weak();
        self.find_entry.connect_stop_search(move |_| {
            if let Some(w) = me.upgrade() {
                w.close_find();
            }
        });
    }

    pub fn open_find(&self) {
        self.findbar.set_reveal_child(true);
        self.find_entry.grab_focus();
        self.find_entry.select_region(0, -1);
    }

    pub fn close_find(&self) {
        if !self.findbar.reveals_child() {
            return;
        }
        self.findbar.set_reveal_child(false);
        if let Some(fc) = self.current_view().and_then(|v| v.find_controller()) {
            fc.search_finish();
        }
        if let Some(v) = self.current_view() {
            v.grab_focus();
        }
    }

    pub fn find_result(&self, t: &Rc<Tab>, n: Option<u32>) {
        if !t.is_selected() {
            return;
        }
        let narrow = self.narrow.get();
        match n {
            Some(0) if !self.find_entry.text().is_empty() => {
                self.find_label.set_text(if narrow { "0" } else { "No matches" });
                self.find_entry.add_css_class("error");
            }
            Some(1) => {
                self.find_label.set_text(if narrow { "1" } else { "1 match" });
                self.find_entry.remove_css_class("error");
            }
            Some(n) if n > 0 => {
                let count = if n >= 1000 { "1000+".to_string() } else { n.to_string() };
                if narrow {
                    self.find_label.set_text(&count);
                } else {
                    self.find_label.set_text(&format!("{count} matches"));
                }
                self.find_entry.remove_css_class("error");
            }
            _ => {
                self.find_label.set_text("");
                self.find_entry.remove_css_class("error");
            }
        }
    }

    pub fn focus_url(&self) {
        if self.fullscreen.get() {
            return;
        }
        self.url.grab_focus();
        self.url.select_region(0, -1);
    }

    fn end_editing(&self, restore: bool) {
        self.editing.set(false);
        self.url_active.set(false);
        self.suggest_gen.set(self.suggest_gen.get() + 1);
        self.suggest.popdown();
        if restore {
            if let Some(t) = self.current_tab() {
                self.show_url(&t);
            }
        }
        self.update_url_buttons();
    }

    fn update_url_buttons(&self) {
        let active = self.url_active.get() || self.editing.get();
        let show_clear = active && !self.url.text().is_empty();
        if self.clear_url.is_visible() != show_clear {
            self.clear_url.set_visible(show_clear);
        }
        let reload_in_urlbox = self.reload.parent().as_ref() == Some(self.urlbox.upcast_ref::<gtk::Widget>());
        let show_reload = !reload_in_urlbox || !active;
        if self.reload.is_visible() != show_reload {
            self.reload.set_visible(show_reload);
        }
        if active {
            if self.zoom.is_visible() {
                self.zoom.set_visible(false);
            }
            if self.reader.is_visible() {
                self.reader.set_visible(false);
            }
            if self.key.is_visible() {
                self.key.set_visible(false);
            }
            if self.star.is_visible() {
                self.star.set_visible(false);
            }
        } else if let Some(t) = self.current_tab() {
            self.sync_url_tab_buttons(&t);
        }
    }

    fn sync_url_tab_buttons(&self, t: &Rc<Tab>) {
        let can_reader = t.reader_ok.get() || t.reader_on.get();
        if self.reader.is_visible() != can_reader {
            self.reader.set_visible(can_reader);
        }
        let has_logins = !t.logins.borrow().is_empty();
        if self.key.is_visible() != has_logins {
            self.key.set_visible(has_logins);
        }
        let z = t.view.borrow().as_ref().map(|v| v.zoom_level()).unwrap_or(1.0);
        let show_zoom = (z - 1.0).abs() > 0.001;
        if self.zoom.is_visible() != show_zoom {
            self.zoom.set_visible(show_zoom);
        }
        if show_zoom {
            let label = format!("{}%", (z * 100.0).round() as i64);
            if self.zoom.label().as_deref() != Some(label.as_str()) {
                self.zoom.set_label(&label);
            }
        }
        self.update_star_for(t);
    }

    pub fn navigate(self: &Rc<Self>, url: &str) {
        let t = match self.current_tab() {
            Some(t) => t,
            None => self.add_tab(None, true, true),
        };
        t.load(url);
        if let Some(v) = t.view.borrow().as_ref() {
            v.grab_focus();
        }
        self.tab_changed(&t);
    }

    fn update_suggestions(self: &Rc<Self>) {
        let q = self.url.text().to_string();
        let gen = self.suggest_gen.get() + 1;
        self.suggest_gen.set(gen);
        if q.trim().is_empty() {
            self.suggest.popdown();
            return;
        }
        let sh = shared();
        let entries = if self.private { Vec::new() } else { sh.store.borrow().candidates(&q, 40) };
        let engine = crate::urlx::engine(&sh.prefs.borrow().search_engine);
        let local = crate::urlx::suggestions(&q, &entries, &[], engine.search, now(), 8);
        if let Some(top) = local.first() {
            if matches!(top.kind, Kind::Navigate | Kind::Bookmark | Kind::History) {
                let top_url = top.url.clone();
                let me_dns = self.weak();
                let priv_win = self.private;
                glib::timeout_add_local_once(Duration::from_millis(80), move || {
                    if let Some(w) = me_dns.upgrade() {
                        if w.suggest_gen.get() == gen && w.editing.get() {
                            shared().prefetch_dns_url(&top_url, priv_win);
                        }
                    }
                });
            }
        }
        self.show_suggestions(local);
        let remote_ok = sh.prefs.borrow().search_suggestions && !self.private && !engine.suggest.is_empty() && matches!(crate::urlx::classify(&q), Some(crate::urlx::Target::Search(_)));
        if !remote_ok {
            return;
        }
        let me = self.weak();
        let url = crate::urlx::fill_template(engine.suggest, q.trim());
        glib::spawn_future_local(async move {
            glib::timeout_future(Duration::from_millis(120)).await;
            let Some(w) = me.upgrade() else { return };
            if w.suggest_gen.get() != gen {
                return;
            }
            let Ok(msg) = webkit::soup::Message::new("GET", &url) else { return };
            let http = shared().http.clone();
            let res = http.send_and_read_future(&msg, glib::Priority::DEFAULT).await;
            let Some(w) = me.upgrade() else { return };
            if w.suggest_gen.get() != gen || !w.editing.get() {
                return;
            }
            let Ok(bytes) = res else { return };
            let body = String::from_utf8_lossy(&bytes).to_string();
            let remote = crate::urlx::parse_remote_suggestions(&body);
            let sh = shared();
            let q = w.url.text().to_string();
            let entries = sh.store.borrow().candidates(&q, 40);
            let engine = crate::urlx::engine(&sh.prefs.borrow().search_engine);
            let all = crate::urlx::suggestions(&q, &entries, &remote, engine.search, now(), 9);
            w.show_suggestions(all);
        });
    }

    fn show_suggestions(&self, items: Vec<Suggestion>) {
        self.suggest_list.remove_all();
        if items.is_empty() {
            self.suggest.popdown();
            self.suggestions.replace(items);
            return;
        }
        for s in &items {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let icon = match s.kind {
                Kind::Navigate => "kb-globe-symbolic",
                Kind::Search | Kind::Remote => "kb-search-symbolic",
                Kind::Bookmark => "kb-star-filled-symbolic",
                Kind::History => "kb-history-symbolic",
            };
            let img = gtk::Image::from_icon_name(icon);
            img.add_css_class("kb-dim");
            row.append(&img);
            let title = gtk::Label::new(Some(&s.title));
            title.set_xalign(0.0);
            title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            title.set_hexpand(s.kind == Kind::Search || s.kind == Kind::Remote || s.kind == Kind::Navigate);
            row.append(&title);
            match s.kind {
                Kind::History | Kind::Bookmark => {
                    let u = gtk::Label::new(Some(&crate::urlx::dedupe_key(&s.url)));
                    u.add_css_class("kb-dim");
                    u.set_xalign(1.0);
                    u.set_hexpand(true);
                    u.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    u.set_max_width_chars(40);
                    row.append(&u);
                }
                Kind::Search => {
                    let e = crate::urlx::engine(&shared().prefs.borrow().search_engine);
                    let l = gtk::Label::new(Some(&format!("\u{2014} {}", e.name)));
                    l.add_css_class("kb-dim");
                    row.append(&l);
                }
                _ => {}
            }
            let r = gtk::ListBoxRow::new();
            r.set_child(Some(&row));
            self.suggest_list.append(&r);
        }
        self.suggestions.replace(items);
        let w = if self.narrow.get() {
            (self.window.width() - 16).clamp(240, 640)
        } else {
            self.urlbox.width().max(320)
        };
        self.suggest.set_size_request(w, -1);
        if !self.suggest.is_visible() && self.url_focused() {
            self.suggest.popup();
        }
    }

    pub fn current_tab(&self) -> Option<Rc<Tab>> {
        let p = self.tab_view.selected_page()?;
        self.tab_for_page(&p)
    }

    pub fn current_view(&self) -> Option<webkit::WebView> {
        self.current_tab().and_then(|t| t.view.borrow().clone())
    }

    pub fn tab_for_page(&self, page: &adw::TabPage) -> Option<Rc<Tab>> {
        let child = page.child();
        self.tabs.borrow().iter().find(|t| t.container.upcast_ref::<gtk::Widget>() == &child).cloned()
    }

    pub fn ordered_tabs(&self) -> Vec<Rc<Tab>> {
        let mut out = Vec::new();
        let pages = self.tab_view.pages();
        for i in 0..pages.n_items() {
            if let Some(p) = pages.item(i).and_downcast::<adw::TabPage>() {
                if let Some(t) = self.tab_for_page(&p) {
                    out.push(t);
                }
            }
        }
        out
    }

    fn attach(self: &Rc<Self>, t: &Rc<Tab>, position: Option<i32>, select: bool) {
        let page = match position {
            Some(p) => self.tab_view.insert(&t.container, p),
            None => self.tab_view.append(&t.container),
        };
        page.set_title(&t.display_title());
        page.set_tooltip(&t.display_title());
        page.set_keyword(&t.url.borrow());
        t.page.replace(Some(page.clone()));
        t.win.replace(Rc::downgrade(self));
        self.tabs.borrow_mut().push(t.clone());
        if select {
            self.tab_view.set_selected_page(&page);
        }
        shared().mark_session_dirty();
    }

    pub fn add_tab(self: &Rc<Self>, url: Option<&str>, select: bool, lazy: bool) -> Rc<Tab> {
        let t = Tab::new(self, url, None, lazy && !select);
        self.attach(&t, None, select);
        t
    }

    pub fn add_tab_after(self: &Rc<Self>, after: &Rc<Tab>, url: Option<&str>, select: bool) -> Rc<Tab> {
        let t = Tab::new(self, url, None, false);
        let pos = after.page.borrow().as_ref().map(|p| self.tab_view.page_position(p) + 1);
        self.attach(&t, pos, select);
        t
    }

    pub fn add_tab_related(self: &Rc<Self>, parent: &Rc<Tab>, url: Option<&str>) -> Rc<Tab> {
        let pv = parent.view.borrow().clone();
        let t = Tab::new(self, url, pv.as_ref().map(|v| (v, parent.group.get())), false);
        let pos = parent.page.borrow().as_ref().map(|p| self.tab_view.page_position(p) + 1);
        self.attach(&t, pos, true);
        t
    }

    pub fn close_tab(&self, t: &Rc<Tab>) {
        if let Some(p) = t.page.borrow().clone() {
            self.tab_view.close_page(&p);
        }
    }

    fn show_url(&self, t: &Rc<Tab>) {
        if self.editing.get() && self.url_focused() {
            return;
        }
        let u = t.url.borrow().clone();
        let shown = if u == "kwick:newtab" || u.is_empty() || u == "about:blank" { String::new() } else { u.clone() };
        self.programmatic.set(true);
        if self.url.text() != shown.as_str() {
            self.url.set_text(&shown);
        }
        self.programmatic.set(false);
        let (icon, tip, class) = if u.starts_with("https://") {
            match t.view.borrow().as_ref().and_then(|v| v.tls_info()) {
                Some((_, flags)) if flags.is_empty() => ("kb-lock-symbolic", "Connection is secure", "kb-url-secure"),
                Some(_) => ("kb-insecure-symbolic", "Certificate is not trusted", "kb-url-insecure"),
                None => ("kb-lock-symbolic", "Connection is secure", "kb-url-secure"),
            }
        } else if u.starts_with("http://") {
            ("kb-insecure-symbolic", "Connection is not secure", "kb-url-insecure")
        } else if u.starts_with("kwick:") || u.is_empty() {
            ("kb-search-symbolic", "", "kb-url-secure")
        } else {
            ("kb-page-symbolic", "", "kb-url-secure")
        };
        if self.sec_icon.icon_name().as_deref() != Some(icon) {
            self.sec_icon.set_icon_name(Some(icon));
        }
        let want_tip = if tip.is_empty() { None } else { Some(tip) };
        if self.sec_icon.tooltip_text().as_deref() != want_tip {
            self.sec_icon.set_tooltip_text(want_tip);
        }
        if !self.sec_icon.has_css_class(class) {
            self.sec_icon.remove_css_class("kb-url-secure");
            self.sec_icon.remove_css_class("kb-url-insecure");
            self.sec_icon.add_css_class(class);
        }
    }

    pub fn tab_changed(&self, t: &Rc<Tab>) {
        if let Some(p) = t.page.borrow().as_ref() {
            let title = t.display_title();
            if p.title() != title.as_str() {
                p.set_title(&title);
                p.set_tooltip(&title);
            }
        }
        if !t.is_selected() {
            return;
        }
        self.show_url(t);
        let v = t.view.borrow().clone();
        let (back, fwd, loading) = v.as_ref().map(|v| (v.can_go_back(), v.can_go_forward(), v.is_loading())).unwrap_or((false, false, false));
        if self.back.is_sensitive() != back {
            self.back.set_sensitive(back);
        }
        if self.forward.is_sensitive() != fwd {
            self.forward.set_sensitive(fwd);
        }
        let show_fwd = !self.narrow.get() || fwd;
        if self.forward.is_visible() != show_fwd {
            self.forward.set_visible(show_fwd);
        }
        if let Some(a) = self.window.lookup_action("back").and_downcast::<gio::SimpleAction>() {
            a.set_enabled(back);
        }
        if let Some(a) = self.window.lookup_action("forward").and_downcast::<gio::SimpleAction>() {
            a.set_enabled(fwd);
        }
        if let Some(a) = self.window.lookup_action("mobile-site").and_downcast::<gio::SimpleAction>() {
            a.set_state(&t.mobile_ua.get().to_variant());
        }
        let reload_icon = if loading { "kb-stop-symbolic" } else { "kb-reload-symbolic" };
        if self.reload.icon_name().as_deref() != Some(reload_icon) {
            self.reload.set_icon_name(reload_icon);
            self.reload.set_tooltip_text(Some(if loading { "Stop" } else { "Reload" }));
        }
        let reader_on = t.reader_on.get();
        let can_reader = t.reader_ok.get() || reader_on;
        if let Some(a) = self.window.lookup_action("reader").and_downcast::<gio::SimpleAction>() {
            a.set_enabled(can_reader);
        }
        if reader_on {
            if !self.reader.has_css_class("kb-reader-active") {
                self.reader.add_css_class("accent");
                self.reader.add_css_class("kb-reader-active");
                self.reader.set_tooltip_text(Some("Exit Reader View"));
            }
        } else if self.reader.has_css_class("kb-reader-active") || self.reader.has_css_class("accent") {
            self.reader.remove_css_class("accent");
            self.reader.remove_css_class("kb-reader-active");
            self.reader.set_tooltip_text(Some("Reader View"));
        }
        self.update_url_buttons();
        let title = t.display_title();
        let suffix = if self.private { "Private Browsing \u{2014} K Browser" } else { "K Browser" };
        let win_title = format!("{title} \u{2014} {suffix}");
        if self.window.title().as_deref() != Some(win_title.as_str()) {
            self.window.set_title(Some(&win_title));
        }
    }

    pub fn update_star(&self) {
        let Some(t) = self.current_tab() else { return };
        self.update_star_for(&t);
    }

    fn update_star_for(&self, t: &Rc<Tab>) {
        if self.url_active.get() || self.editing.get() {
            if self.star.is_visible() {
                self.star.set_visible(false);
            }
            return;
        }
        let u = t.url.borrow();
        let can = u.starts_with("http") || u.starts_with("file:");
        if self.star.is_visible() != can {
            self.star.set_visible(can);
        }
        if !can {
            return;
        }
        let sh = shared();
        let rev = sh.store.borrow().bookmarks_rev();
        let on = match t.bookmarked.get() {
            Some((r, b)) if r == rev => b,
            _ => {
                let b = sh.store.borrow().is_bookmarked(&u);
                t.bookmarked.set(Some((rev, b)));
                b
            }
        };
        let want_icon = if on { "kb-star-filled-symbolic" } else { "kb-star-symbolic" };
        if self.star.icon_name().as_deref() != Some(want_icon) {
            self.star.set_icon_name(want_icon);
            self.star.set_tooltip_text(Some(if on { "Remove bookmark" } else { "Bookmark this page" }));
        }
        if on {
            if !self.star.has_css_class("accent") {
                self.star.add_css_class("accent");
            }
        } else if self.star.has_css_class("accent") {
            self.star.remove_css_class("accent");
        }
    }

    fn toggle_bookmark(&self) {
        let Some(t) = self.current_tab() else { return };
        let u = t.url.borrow().clone();
        if !(u.starts_with("http") || u.starts_with("file:")) {
            return;
        }
        let sh = shared();
        if sh.store.borrow().is_bookmarked(&u) {
            sh.store.borrow().remove_bookmark_url(&u);
        } else {
            sh.store.borrow().add_bookmark(&u, &t.display_title(), "", now());
        }
        for w in sh.windows.borrow().iter() {
            w.update_star();
        }
    }

    pub fn progress_changed(&self, t: &Rc<Tab>) {
        if !t.is_selected() {
            return;
        }
        let v = t.view.borrow().clone();
        match v {
            Some(v) if v.is_loading() => {
                self.progress.set_visible(true);
                self.progress.set_fraction(v.estimated_load_progress().max(0.08));
            }
            _ => {
                if self.progress.is_visible() {
                    self.progress.set_fraction(1.0);
                    let p = self.progress.clone();
                    glib::timeout_add_local_once(Duration::from_millis(200), move || p.set_visible(false));
                }
            }
        }
    }

    pub fn show_status(&self, link: Option<String>) {
        match link {
            Some(l) if !l.is_empty() => {
                self.status.set_text(&l);
                self.status.set_visible(true);
            }
            _ => self.status.set_visible(false),
        }
    }

    pub fn set_fullscreen(&self, on: bool) {
        self.fullscreen.set(on);
        if on {
            self.window.fullscreen();
        } else {
            self.window.unfullscreen();
        }
    }

    fn zoom_step(&self, dir: i32) {
        let Some(t) = self.current_tab() else { return };
        let Some(v) = t.view.borrow().clone() else { return };
        const STEPS: &[f64] = &[0.3, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
        let cur = v.zoom_level();
        let z = match dir {
            0 => 1.0,
            1 => STEPS.iter().copied().find(|s| *s > cur + 0.001).unwrap_or(3.0),
            _ => STEPS.iter().rev().copied().find(|s| *s < cur - 0.001).unwrap_or(0.3),
        };
        v.set_zoom_level(z);
        if !t.private {
            shared().store.borrow().set_zoom(&crate::urlx::host(&t.url.borrow()), z);
        }
        self.tab_changed(&t);
    }

    fn save_pdf(&self) {
        let Some(t) = self.current_tab() else { return };
        let Some(v) = t.view.borrow().clone() else { return };
        let title: String = t.display_title().chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
        let name = format!("{}.pdf", title.trim());
        let dialog = gtk::FileDialog::builder().title("Save as PDF").initial_name(&name).initial_folder(&gio::File::for_path(crate::paths::downloads_dir())).build();
        let win = self.window.clone();
        dialog.save(Some(&win), gio::Cancellable::NONE, move |res| {
            let Ok(f) = res else { return };
            let op = webkit::PrintOperation::new(&v);
            let ps = gtk::PrintSettings::new();
            ps.set_printer("Print to File");
            ps.set(gtk::PRINT_SETTINGS_OUTPUT_FILE_FORMAT, Some("pdf"));
            ps.set(gtk::PRINT_SETTINGS_OUTPUT_URI, Some(&f.uri()));
            op.set_print_settings(&ps);
            op.print();
        });
    }

    fn sync_bar_placement(&self, narrow: bool) {
        if self.bar_at_bottom.get() == narrow {
            return;
        }
        self.bar_at_bottom.set(narrow);
        self.suggest.popdown();
        detach_widget(&self.back);
        detach_widget(&self.forward);
        detach_widget(&self.reload);
        detach_widget(&self.urlbox);
        detach_widget(&self.tab_btn);
        detach_widget(&self.downloads_btn);
        detach_widget(&self.menu_btn);
        if narrow {
            self.urlbox.append(&self.reload);
            self.bottom_bar.append(&self.back);
            self.bottom_bar.append(&self.forward);
            self.bottom_bar.append(&self.urlbox);
            self.bottom_bar.append(&self.tab_btn);
            self.bottom_bar.append(&self.downloads_btn);
            self.bottom_bar.append(&self.menu_btn);
            self.url.set_width_chars(3);
            self.url.set_placeholder_text(Some("Search or website"));
            self.suggest.set_position(gtk::PositionType::Top);
            self.progress.set_valign(gtk::Align::End);
        } else {
            match self.layout {
                Layout::Cupertino => {
                    self.urlbox.append(&self.reload);
                    if let Some(c) = &self.url_clamp {
                        c.set_child(Some(&self.urlbox));
                    }
                    if let Some(nt) = &self.new_tab_btn {
                        detach_widget(nt);
                        self.menu_end.append(nt);
                    }
                    self.menu_end.append(&self.tab_btn);
                    self.menu_end.append(&self.downloads_btn);
                    self.menu_end.append(&self.menu_btn);
                    if let Some(tb) = &self.desktop_toolbar {
                        if let Some(c) = &self.url_clamp {
                            detach_widget(c);
                        }
                        detach_widget(&self.menu_end);
                        tb.append(&self.back);
                        tb.append(&self.forward);
                        if let Some(c) = &self.url_clamp {
                            tb.append(c);
                        }
                        tb.append(&self.menu_end);
                    }
                }
                Layout::Redmond => {
                    self.menu_end.append(&self.tab_btn);
                    self.menu_end.append(&self.downloads_btn);
                    self.menu_end.append(&self.menu_btn);
                    if let Some(tb) = &self.desktop_toolbar {
                        detach_widget(&self.menu_end);
                        tb.append(&self.back);
                        tb.append(&self.forward);
                        tb.append(&self.reload);
                        tb.append(&self.urlbox);
                        tb.append(&self.menu_end);
                    }
                }
                Layout::Helsinki => {
                    if let Some(nav) = &self.desktop_nav {
                        nav.append(&self.back);
                        nav.append(&self.forward);
                        nav.append(&self.reload);
                    }
                    if let Some(c) = &self.url_clamp {
                        c.set_child(Some(&self.urlbox));
                    }
                    self.menu_end.append(&self.tab_btn);
                    self.menu_end.append(&self.downloads_btn);
                    self.menu_end.append(&self.menu_btn);
                }
            }
            self.url.set_width_chars(4);
            self.url.set_placeholder_text(Some("Search or enter address"));
            self.suggest.set_position(gtk::PositionType::Bottom);
            self.progress.set_valign(gtk::Align::Start);
        }
        self.update_url_buttons();
    }

    fn update_chrome_visibility(&self) {
        let fs = self.fullscreen.get();
        let narrow = self.narrow.get();
        self.chrome.set_visible(!fs && !narrow);
        self.bottom_bar.set_visible(!fs && narrow);
        if let Some(hb) = &self.titlebar {
            hb.set_visible(!fs && !narrow);
        }
    }

    pub fn update_adaptive(&self) {
        let touch = shared().tablet_mode.get();
        let compact = self.compact.get();
        let narrow = self.narrow.get();
        if touch {
            self.window.add_css_class("kb-touch");
        } else {
            self.window.remove_css_class("kb-touch");
        }
        if compact {
            self.window.add_css_class("kb-compact");
        } else {
            self.window.remove_css_class("kb-compact");
        }
        if narrow {
            self.window.add_css_class("kb-narrow");
        } else {
            self.window.remove_css_class("kb-narrow");
        }
        self.sync_bar_placement(narrow);
        if let Some(hb) = &self.titlebar {
            hb.set_show_title_buttons(!touch);
        }
        if let Some(nt) = &self.new_tab_btn {
            nt.set_visible(!narrow);
        }
        let can_fwd = self.current_view().map(|v| v.can_go_forward()).unwrap_or(false);
        self.forward.set_visible(!narrow || can_fwd);
        self.apply_vertical(shared().prefs.borrow().vertical_tabs);
        self.update_chrome_visibility();
    }

    pub fn apply_vertical(&self, on: bool) {
        let narrow = self.narrow.get();
        self.vtabs_box.set_visible(on && !narrow);
        match self.layout {
            Layout::Redmond => {
                self.tab_bar.set_visible(!on && !narrow);
            }
            _ => self.tabstrip.set_visible(!on && !narrow && self.tab_bar.is_tabs_revealed()),
        }
        self.update_chrome_visibility();
        if let Some(a) = self.window.lookup_action("vertical-tabs").and_downcast::<gio::SimpleAction>() {
            a.set_state(&on.to_variant());
        }
    }

    pub fn look_changed(&self) {
        let rgba = shared().window_rgba.get();
        for t in self.tabs.borrow().iter() {
            if let Some(v) = t.view.borrow().as_ref() {
                v.set_background_color(&rgba);
                if v.uri().map(|u| u.starts_with("kwick:")).unwrap_or(false) {
                    v.reload();
                }
            }
        }
    }

    pub fn refresh_downloads(&self) {
        let sh = shared();
        let items: Vec<Rc<crate::app::Dl>> = sh.downloads.borrow().iter().rev().take(30).cloned().collect();
        self.downloads_btn.set_visible(!items.is_empty());
        self.downloads_list.remove_all();
        let running = items.iter().filter(|d| d.state.get() == crate::app::DlState::Running).count();
        if running > 0 {
            self.downloads_btn.add_css_class("accent");
        } else {
            self.downloads_btn.remove_css_class("accent");
        }
        for d in items {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let icon = gtk::Image::from_icon_name("kb-page-symbolic");
            icon.set_pixel_size(24);
            row.append(&icon);
            let col = gtk::Box::new(gtk::Orientation::Vertical, 3);
            col.set_hexpand(true);
            let name = gtk::Label::new(Some(&d.name.borrow()));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            name.set_max_width_chars(34);
            col.append(&name);
            let sub = match d.state.get() {
                crate::app::DlState::Running => {
                    let pb = gtk::ProgressBar::new();
                    pb.set_fraction(d.progress.get());
                    col.append(&pb);
                    format!("{}% \u{2014} {}", (d.progress.get() * 100.0).round(), crate::urlx::display_host(&d.url))
                }
                s => format!("{} \u{2014} {}", s.label(), crate::urlx::display_host(&d.url)),
            };
            let sl = gtk::Label::new(Some(&sub));
            sl.set_xalign(0.0);
            sl.add_css_class("kb-dim");
            sl.add_css_class("caption");
            col.append(&sl);
            row.append(&col);
            let path = d.path.borrow().clone();
            match d.state.get() {
                crate::app::DlState::Running => {
                    let b = gtk::Button::from_icon_name("kb-stop-symbolic");
                    b.add_css_class("flat");
                    b.set_tooltip_text(Some("Cancel"));
                    let dl = d.download.clone();
                    b.connect_clicked(move |_| dl.cancel());
                    row.append(&b);
                }
                crate::app::DlState::Done if !path.is_empty() => {
                    let b = gtk::Button::from_icon_name("kb-folder-symbolic");
                    b.add_css_class("flat");
                    b.set_tooltip_text(Some("Show in folder"));
                    let p2 = path.clone();
                    let win = self.window.clone();
                    b.connect_clicked(move |_| {
                        gtk::FileLauncher::new(Some(&gio::File::for_path(&p2))).open_containing_folder(Some(&win), gio::Cancellable::NONE, |_| {});
                    });
                    row.append(&b);
                    let open = gtk::Button::from_icon_name("kb-open-symbolic");
                    open.add_css_class("flat");
                    open.set_tooltip_text(Some("Open"));
                    let win = self.window.clone();
                    open.connect_clicked(move |_| {
                        gtk::FileLauncher::new(Some(&gio::File::for_path(&path))).launch(Some(&win), gio::Cancellable::NONE, |_| {});
                    });
                    row.append(&open);
                }
                _ => {}
            }
            self.downloads_list.append(&row);
        }
    }

    pub fn flash_downloads(&self) {
        self.downloads_btn.set_visible(true);
        if self.window.is_active() {
            self.downloads_btn.popup();
        }
    }

    pub fn show_infobar(&self, text: &str, buttons: Vec<InfoButton>) {
        self.info_label.set_text(text);
        while let Some(c) = self.info_buttons.first_child() {
            self.info_buttons.remove(&c);
        }
        for (label, suggested, f) in buttons {
            let b = gtk::Button::with_label(label);
            if suggested {
                b.add_css_class("suggested-action");
            }
            let bar = self.infobar.clone();
            b.connect_clicked(move |_| {
                bar.set_reveal_child(false);
                f();
            });
            self.info_buttons.append(&b);
        }
        self.infobar.set_reveal_child(true);
    }

    pub fn hide_infobar(&self) {
        if self.infobar.reveals_child() {
            self.infobar.set_reveal_child(false);
        }
    }

    pub fn set_banner(&self, text: Option<&str>) {
        match text {
            Some(t) if !self.private => {
                self.banner_label.set_text(t);
                self.banner.set_reveal_child(true);
            }
            _ => self.banner.set_reveal_child(false),
        }
    }

    fn lookup_logins(self: &Rc<Self>, t: &Rc<Tab>, origin: String, fill: bool) {
        if !shared().prefs.borrow().autofill && fill {
            return;
        }
        let me = self.weak();
        let tw = Rc::downgrade(t);
        glib::spawn_future_local(async move {
            let logins = crate::passwords::lookup(origin.clone()).await;
            let (Some(w), Some(t)) = (me.upgrade(), tw.upgrade()) else { return };
            if crate::urlx::origin(&t.url.borrow()) != origin {
                return;
            }
            t.logins.replace(logins.clone());
            if t.is_selected() {
                w.set_logins(&t, logins.clone());
            }
            if fill && shared().prefs.borrow().autofill {
                let view = t.view.borrow().clone();
                if let (Some(l), Some(v)) = (logins.first(), view) {
                    let _ = v.evaluate_javascript_future(&crate::passwords::fill_script(&l.username, &l.password), Some(crate::passwords::WORLD), None).await;
                }
            }
        });
    }

    fn clear_logins(&self) {
        if self.key.is_visible() {
            self.key.set_visible(false);
        }
        if !self.logins.borrow().is_empty() {
            self.key_menu.set_child(gtk::Widget::NONE);
            self.logins.borrow_mut().clear();
        }
    }

    fn set_logins(self: &Rc<Self>, t: &Rc<Tab>, logins: Vec<crate::passwords::Login>) {
        if logins.is_empty() {
            self.clear_logins();
            return;
        }
        let show = !(self.url_active.get() || self.editing.get());
        self.key.set_visible(show);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let head = gtk::Label::new(Some("Saved for this site"));
        head.add_css_class("heading");
        head.set_xalign(0.0);
        head.set_margin_bottom(4);
        list.append(&head);
        for l in &logins {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let fill = gtk::Button::with_label(if l.username.is_empty() { "(no username)" } else { &l.username });
            fill.add_css_class("flat");
            fill.set_hexpand(true);
            let tw = Rc::downgrade(t);
            let (u, p) = (l.username.clone(), l.password.clone());
            let pop = self.key_menu.clone();
            fill.connect_clicked(move |_| {
                pop.popdown();
                if let Some(v) = tw.upgrade().and_then(|t| t.view.borrow().clone()) {
                    let s = crate::passwords::fill_script(&u, &p);
                    glib::spawn_future_local(async move {
                        let _ = v.evaluate_javascript_future(&s, Some(crate::passwords::WORLD), None).await;
                    });
                }
            });
            let del = gtk::Button::from_icon_name("kb-trash-symbolic");
            del.add_css_class("flat");
            del.set_tooltip_text(Some("Remove from keyring"));
            let origin = crate::urlx::origin(&t.url.borrow());
            let user = l.username.clone();
            let me = self.weak();
            let tw = Rc::downgrade(t);
            del.connect_clicked(move |_| {
                let (origin, user, me, tw) = (origin.clone(), user.clone(), me.clone(), tw.clone());
                glib::spawn_future_local(async move {
                    crate::passwords::remove(origin.clone(), user).await;
                    if let (Some(w), Some(t)) = (me.upgrade(), tw.upgrade()) {
                        w.lookup_logins(&t, origin, false);
                    }
                });
            });
            row.append(&fill);
            row.append(&del);
            list.append(&row);
        }
        let note = gtk::Label::new(Some("Passwords are kept in your system keyring."));
        note.add_css_class("kb-dim");
        note.add_css_class("caption");
        note.set_margin_top(6);
        list.append(&note);
        self.key_menu.set_child(Some(&list));
        self.logins.replace(logins);
    }
}

pub fn password_message(v: serde_json::Value, private: bool) {
    let sh = shared();
    let kind = v.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let href = v.get("href").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let origin = v.get("origin").and_then(|t| t.as_str()).unwrap_or("").to_string();
    if origin.is_empty() || crate::urlx::origin(&href) != origin {
        return;
    }
    let tabs: Vec<Rc<Tab>> = sh.tabs.borrow().values().filter_map(|w| w.upgrade()).filter(|t| t.private == private && crate::urlx::origin(&t.url.borrow()) == origin).collect();
    let Some(t) = tabs.iter().find(|t| *t.url.borrow() == href).or_else(|| tabs.first()).cloned() else { return };
    let Some(w) = t.win() else { return };
    match kind {
        "need" => {
            if !private {
                w.lookup_logins(&t, origin, true);
            }
        }
        "save" => {
            if private || !sh.prefs.borrow().save_passwords {
                return;
            }
            if sh.store.borrow().perm(&origin, "passwords").as_deref() == Some("never") {
                return;
            }
            let user = v.get("username").and_then(|t| t.as_str()).unwrap_or("").to_string();
            let pass = v.get("password").and_then(|t| t.as_str()).unwrap_or("").to_string();
            if pass.is_empty() {
                return;
            }
            let me = Rc::downgrade(&w);
            glib::spawn_future_local(async move {
                let existing = crate::passwords::lookup(origin.clone()).await;
                if existing.iter().any(|l| l.username == user && l.password == pass) {
                    return;
                }
                let Some(w) = me.upgrade() else { return };
                let update = existing.iter().any(|l| l.username == user);
                let host = crate::urlx::display_host(&origin);
                let text = if update {
                    format!("Update the saved password for {} on {host}?", if user.is_empty() { "this account".to_string() } else { user.clone() })
                } else if user.is_empty() {
                    format!("Save this password for {host} in your keyring?")
                } else {
                    format!("Save the password for {user} on {host} in your keyring?")
                };
                let (o1, u1, p1) = (origin.clone(), user.clone(), pass.clone());
                let wk = Rc::downgrade(&w);
                let o2 = origin.clone();
                w.show_infobar(
                    &text,
                    vec![
                        (
                            "Never for This Site",
                            false,
                            Box::new(move || shared().store.borrow().set_perm(&o2, "passwords", Some("never"))),
                        ),
                        ("Not Now", false, Box::new(|| {})),
                        (
                            if update { "Update" } else { "Save" },
                            true,
                            Box::new(move || {
                                let (o, u, p, wk) = (o1.clone(), u1.clone(), p1.clone(), wk.clone());
                                glib::spawn_future_local(async move {
                                    if let Err(e) = crate::passwords::store(o, u, p).await {
                                        if let Some(w) = wk.upgrade() {
                                            w.show_infobar(&format!("The password was not saved: {e}"), vec![("OK", false, Box::new(|| {}))]);
                                        }
                                    }
                                });
                            }),
                        ),
                    ],
                );
            });
        }
        _ => {}
    }
}

fn perm_kind(req: &webkit::PermissionRequest) -> Option<(&'static str, Vec<&'static str>)> {
    if req.is::<webkit::GeolocationPermissionRequest>() {
        return Some(("know your location", vec!["location"]));
    }
    if req.is::<webkit::NotificationPermissionRequest>() {
        return Some(("show notifications", vec!["notifications"]));
    }
    if let Some(m) = req.downcast_ref::<webkit::UserMediaPermissionRequest>() {
        let (a, v) = (m.is_for_audio_device(), m.is_for_video_device());
        return Some(match (a, v) {
            (true, true) => ("use your camera and microphone", vec!["camera", "microphone"]),
            (false, true) => ("use your camera", vec!["camera"]),
            (true, false) => ("use your microphone", vec!["microphone"]),
            _ => ("share your screen", vec!["screen"]),
        });
    }
    if req.is::<webkit::ClipboardPermissionRequest>() {
        return Some(("read your clipboard", vec!["clipboard"]));
    }
    if req.is::<webkit::WebsiteDataAccessPermissionRequest>() {
        return Some(("use cookies and site data while embedded on other sites", vec!["storage-access"]));
    }
    if req.is::<webkit::MediaKeySystemPermissionRequest>() {
        return Some(("play protected (DRM) media", vec!["drm"]));
    }
    None
}

pub fn permission_request(t: &Rc<Tab>, v: &webkit::WebView, req: &webkit::PermissionRequest) -> bool {
    if req.is::<webkit::PointerLockPermissionRequest>() {
        req.allow();
        return true;
    }
    if req.is::<webkit::DeviceInfoPermissionRequest>() {
        let sh = shared();
        let origin = crate::urlx::origin(&v.uri().map(|u| u.to_string()).unwrap_or_default());
        let st = sh.store.borrow();
        if st.perm(&origin, "camera").as_deref() == Some("allow") || st.perm(&origin, "microphone").as_deref() == Some("allow") {
            req.allow();
        } else {
            req.deny();
        }
        return true;
    }
    let Some((what, kinds)) = perm_kind(req) else {
        req.deny();
        return true;
    };
    let uri = v.uri().map(|u| u.to_string()).unwrap_or_default();
    let origin = crate::urlx::origin(&uri);
    if origin.is_empty() {
        req.deny();
        return true;
    }
    let sh = shared();
    let decisions: Vec<Option<String>> = kinds.iter().map(|k| sh.store.borrow().perm(&origin, k)).collect();
    if decisions.iter().any(|d| d.as_deref() == Some("deny")) {
        req.deny();
        return true;
    }
    if decisions.iter().all(|d| d.as_deref() == Some("allow")) {
        req.allow();
        return true;
    }
    let Some(w) = t.win() else {
        req.deny();
        return true;
    };
    let host = crate::urlx::display_host(&uri);
    let dialog = adw::AlertDialog::new(Some(&format!("Allow {host} to {what}?")), None);
    let remember = gtk::CheckButton::with_label("Remember this decision for this site");
    remember.set_active(!t.private);
    remember.set_sensitive(!t.private);
    dialog.set_extra_child(Some(&remember));
    dialog.add_responses(&[("deny", "_Block"), ("allow", "_Allow")]);
    dialog.set_response_appearance("allow", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("allow"));
    dialog.set_close_response("deny");
    let req = req.clone();
    let win = w.window.clone();
    glib::spawn_future_local(async move {
        let r = dialog.choose_future(Some(&win)).await;
        let allow = r == "allow";
        if remember.is_active() {
            let sh = shared();
            for k in &kinds {
                sh.store.borrow().set_perm(&origin, k, Some(if allow { "allow" } else { "deny" }));
            }
        }
        if allow {
            req.allow();
        } else {
            req.deny();
        }
    });
    true
}
