use adw::prelude::*;
use gtk::glib;
use std::rc::Rc;

use crate::app::{now, shared};
use crate::window::Win;

fn switch_row(title: &str, subtitle: &str, active: bool, f: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let r = adw::SwitchRow::builder().title(title).active(active).build();
    if !subtitle.is_empty() {
        r.set_subtitle(subtitle);
    }
    r.connect_active_notify(move |r| f(r.is_active()));
    r
}

fn set<F: FnOnce(&mut crate::prefs::Prefs)>(f: F) {
    let sh = shared();
    f(&mut sh.prefs.borrow_mut());
    sh.save_prefs();
}

fn apply_settings() {
    let sh = shared();
    let p = sh.prefs.borrow().clone();
    let mut list = vec![sh.normal.settings.clone()];
    if let Some(pp) = sh.private.borrow().as_ref() {
        list.push(pp.settings.clone());
    }
    for s in list {
        s.set_enable_smooth_scrolling(p.smooth_scrolling);
        s.set_enable_javascript(p.javascript);
    }
}

pub fn settings_dialog(w: &Rc<Win>) {
    let sh = shared();
    let p = sh.prefs.borrow().clone();
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title("Settings");
    dialog.set_search_enabled(true);

    let general = adw::PreferencesPage::builder().title("General").icon_name("kb-sliders-symbolic").build();
    let search = adw::PreferencesGroup::builder().title("Search").build();
    let names: Vec<&str> = crate::urlx::ENGINES.iter().map(|e| e.name).collect();
    let engines = gtk::StringList::new(&names);
    let engine_row = adw::ComboRow::builder().title("Search engine").subtitle("Used for searches from the address bar and the new tab page").model(&engines).build();
    engine_row.set_selected(crate::urlx::ENGINES.iter().position(|e| e.id == p.search_engine).unwrap_or(0) as u32);
    engine_row.connect_selected_notify(|r| {
        let id = crate::urlx::ENGINES.get(r.selected() as usize).map(|e| e.id).unwrap_or("duckduckgo");
        set(|p| p.search_engine = id.to_string());
    });
    search.add(&engine_row);
    search.add(&switch_row("Search suggestions", "Ask the search engine for suggestions while you type (never in private windows)", p.search_suggestions, |v| set(|p| p.search_suggestions = v)));
    general.add(&search);
    let startup = adw::PreferencesGroup::builder().title("Startup and Tabs").build();
    startup.add(&switch_row("Reopen tabs from last time", "", p.restore_session, |v| set(|p| p.restore_session = v)));
    startup.add(&switch_row("Vertical tabs", "Show tabs in a sidebar instead of a strip", p.vertical_tabs, |v| {
        set(|p| p.vertical_tabs = v);
        for w in shared().windows.borrow().iter() {
            w.apply_vertical(v);
        }
    }));
    startup.add(&switch_row("Ask where to save each download", "", p.ask_download_location, |v| set(|p| p.ask_download_location = v)));
    general.add(&startup);
    let browsing = adw::PreferencesGroup::builder().title("Browsing").build();
    browsing.add(&switch_row("Smooth scrolling", "", p.smooth_scrolling, |v| {
        set(|p| p.smooth_scrolling = v);
        apply_settings();
    }));
    browsing.add(&switch_row("JavaScript", "Most sites need it", p.javascript, |v| {
        set(|p| p.javascript = v);
        apply_settings();
    }));
    browsing.add(&switch_row("Hardware video decoding", "Prefer VA-API decoders (takes effect after restarting K Browser)", p.hardware_video, |v| set(|p| p.hardware_video = v)));
    general.add(&browsing);
    dialog.add(&general);

    let privacy = adw::PreferencesPage::builder().title("Privacy").icon_name("kb-shield-symbolic").build();
    let blocking = adw::PreferencesGroup::builder().title("Content Blocking").description("Blocks ads and trackers with WebKit content rules compiled from filter lists. Pages load faster and use less memory.").build();
    blocking.add(&switch_row("Block ads and trackers", "Uses the built-in list of common ad and tracking hosts", p.content_blocking, |v| {
        set(|p| p.content_blocking = v);
        crate::blocking::rebuild();
    }));
    for l in crate::blocker::LISTS {
        let on = p.lists.iter().any(|x| x == l.id);
        let sub = match crate::blocking::list_info(l.id) {
            Some((size, t)) => format!("{} KB, updated {}", size / 1024, glib::DateTime::from_unix_local(t).ok().and_then(|d| d.format("%e %b %Y").ok()).map(|s| s.trim().to_string()).unwrap_or_default()),
            None => "Downloaded from easylist.to when turned on".to_string(),
        };
        let id = l.id;
        let row = switch_row(l.name, &sub, on, move |v| {
            set(|p| {
                p.lists.retain(|x| x != id);
                if v {
                    p.lists.push(id.to_string());
                }
            });
            if v && crate::blocking::list_info(id).is_none() {
                crate::blocking::update_lists(None);
            } else {
                crate::blocking::rebuild();
            }
        });
        blocking.add(&row);
    }
    let update = adw::ButtonRow::builder().title("Update Filter Lists Now").build();
    let dw = dialog.downgrade();
    update.connect_activated(move |r| {
        r.set_sensitive(false);
        let r2 = r.clone();
        let dw = dw.clone();
        crate::blocking::update_lists(Some(Box::new(move |res| {
            r2.set_sensitive(true);
            if let Some(d) = dw.upgrade() {
                let msg = match res {
                    Ok(n) => format!("Updated {n} filter list(s)"),
                    Err(e) => e,
                };
                d.add_toast(adw::Toast::new(&msg));
            }
        })));
    });
    blocking.add(&update);
    privacy.add(&blocking);
    let passwords = adw::PreferencesGroup::builder().title("Passwords").description("Passwords are stored in your system keyring (Secret Service), never in K Browser itself.").build();
    passwords.add(&switch_row("Offer to save passwords", "", p.save_passwords, |v| set(|p| p.save_passwords = v)));
    passwords.add(&switch_row("Fill in saved passwords", "", p.autofill, |v| set(|p| p.autofill = v)));
    privacy.add(&passwords);
    let data = adw::PreferencesGroup::builder().title("Browsing Data").build();
    let clear = adw::ButtonRow::builder().title("Clear History, Cookies and Site Data\u{2026}").build();
    clear.add_css_class("destructive-action");
    let dw = dialog.downgrade();
    clear.connect_activated(move |_| {
        let Some(d) = dw.upgrade() else { return };
        let a = adw::AlertDialog::new(Some("Clear all browsing data?"), Some("History, cookies, cached files and site data are deleted. You will be signed out of websites. Bookmarks and saved passwords stay."));
        a.add_responses(&[("cancel", "_Cancel"), ("clear", "_Clear")]);
        a.set_response_appearance("clear", adw::ResponseAppearance::Destructive);
        a.set_close_response("cancel");
        let d2 = d.clone();
        glib::spawn_future_local(async move {
            if a.choose_future(Some(&d2)).await == "clear" {
                let sh = shared();
                sh.store.borrow().clear_history_since(0);
                if let Some(m) = sh.normal.session.website_data_manager() {
                    m.clear(webkit::WebsiteDataTypes::ALL, glib::TimeSpan::from_seconds(0), gtk::gio::Cancellable::NONE, |_| {});
                }
                d2.add_toast(adw::Toast::new("Browsing data cleared"));
            }
        });
    });
    data.add(&clear);
    privacy.add(&data);
    let perms = adw::PreferencesGroup::builder().title("Site Permissions").description("Camera, microphone, location and notification decisions you asked K Browser to remember.").build();
    let list = sh.store.borrow().perms();
    if list.is_empty() {
        perms.add(&adw::ActionRow::builder().title("No saved decisions").sensitive(false).build());
    }
    for sp in list {
        let row = adw::ActionRow::builder().title(crate::urlx::display_host(&sp.origin)).subtitle(format!("{}: {}", sp.kind, if sp.decision == "allow" { "allowed" } else if sp.decision == "never" { "never save passwords" } else { "blocked" })).build();
        let del = gtk::Button::from_icon_name("kb-trash-symbolic");
        del.add_css_class("flat");
        del.set_valign(gtk::Align::Center);
        del.set_tooltip_text(Some("Forget"));
        let (o, k) = (sp.origin.clone(), sp.kind.clone());
        let r2 = row.clone();
        del.connect_clicked(move |_| {
            shared().store.borrow().set_perm(&o, &k, None);
            r2.set_visible(false);
        });
        row.add_suffix(&del);
        perms.add(&row);
    }
    privacy.add(&perms);
    dialog.add(&privacy);

    let perf = adw::PreferencesPage::builder().title("Memory").icon_name("kb-gauge-symbolic").build();
    let mem = adw::PreferencesGroup::builder().title("Memory").description("Background tabs are unloaded after they have been idle for a while and reload when you return to them. Tabs playing audio or used by an agent stay loaded.").build();
    let susp = adw::SpinRow::with_range(0.0, 240.0, 1.0);
    susp.set_title("Unload idle background tabs after (minutes)");
    susp.set_subtitle("0 keeps every tab loaded");
    susp.set_value(p.suspend_after_minutes as f64);
    susp.connect_value_notify(|r| set(|p| p.suspend_after_minutes = r.value() as u32));
    mem.add(&susp);
    let procs = adw::SpinRow::with_range(0.0, 64.0, 1.0);
    procs.set_title("Maximum web processes");
    procs.set_subtitle(&format!("Tabs share processes beyond this; 0 picks {} for this computer", p.effective_process_limit()));
    procs.set_value(p.max_web_processes as f64);
    procs.connect_value_notify(|r| set(|p| p.max_web_processes = r.value() as u32));
    mem.add(&procs);
    perf.add(&mem);
    dialog.add(&perf);

    let agents = adw::PreferencesPage::builder().title("Agents").icon_name("kb-agent-symbolic").build();
    let ag = adw::PreferencesGroup::builder()
        .title("AI Agents")
        .description("Agents on this computer can drive K Browser through a local socket that is never exposed on the network. Each agent asks you the first time, and a banner with a Stop button shows while one is in control.")
        .build();
    ag.add(&switch_row("Allow agents to ask for control", "", p.agent_access, |v| {
        set(|p| p.agent_access = v);
        if !v {
            crate::agent::stop_all();
        }
    }));
    let known = sh.store.borrow().agents();
    for (name, decision, js) in known {
        let row = adw::ActionRow::builder().title(&name).subtitle(if decision == "allow" { if js { "Always allowed, including scripts" } else { "Always allowed" } } else { "Not allowed" }).build();
        let del = gtk::Button::with_label("Revoke");
        del.add_css_class("flat");
        del.set_valign(gtk::Align::Center);
        let r2 = row.clone();
        del.connect_clicked(move |_| {
            shared().store.borrow().set_agent(&name, None, false);
            r2.set_visible(false);
        });
        row.add_suffix(&del);
        ag.add(&row);
    }
    let sock = adw::ActionRow::builder().title("Automation socket").subtitle(crate::paths::socket_path().to_string_lossy().to_string()).subtitle_selectable(true).build();
    ag.add(&sock);
    let mcp = adw::ActionRow::builder().title("MCP server").subtitle("kwick-browser --mcp").subtitle_selectable(true).build();
    ag.add(&mcp);
    agents.add(&ag);
    dialog.add(&agents);

    dialog.present(Some(&w.window));
}

pub fn import_dialog(w: &Rc<Win>) {
    let profiles = crate::import::discover(&crate::paths::home_dir());
    if profiles.is_empty() {
        let a = adw::AlertDialog::new(Some("No browser profiles found"), Some("K Browser looked for Firefox, LibreWolf and Chromium-based browser profiles in your home folder and found none."));
        a.add_response("ok", "_OK");
        a.present(Some(&w.window));
        return;
    }
    let a = adw::AlertDialog::new(Some("Import Bookmarks"), Some("Choose a browser profile. Its bookmarks are added to a folder named after the browser; nothing is removed."));
    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);
    let mut group: Option<gtk::CheckButton> = None;
    let mut checks = Vec::new();
    for p in &profiles {
        let c = gtk::CheckButton::new();
        if let Some(g) = &group {
            c.set_group(Some(g));
        } else {
            c.set_active(true);
            group = Some(c.clone());
        }
        let row = adw::ActionRow::builder().title(p.label()).subtitle(p.path.to_string_lossy().replace(&*crate::paths::home_dir().to_string_lossy(), "~")).activatable_widget(&c).build();
        row.add_prefix(&c);
        list.append(&row);
        checks.push(c);
    }
    a.set_extra_child(Some(&list));
    a.add_responses(&[("cancel", "_Cancel"), ("import", "_Import")]);
    a.set_response_appearance("import", adw::ResponseAppearance::Suggested);
    a.set_default_response(Some("import"));
    a.set_close_response("cancel");
    let win = w.window.clone();
    let wk = Rc::downgrade(w);
    glib::spawn_future_local(async move {
        if a.choose_future(Some(&win)).await != "import" {
            return;
        }
        let Some(i) = checks.iter().position(|c| c.is_active()) else { return };
        let p = profiles[i].clone();
        let label = p.label();
        let res = gtk::gio::spawn_blocking(move || crate::import::read_profile(&p)).await;
        let msg = match res {
            Ok(Ok(items)) => {
                let n = shared().store.borrow_mut().import_bookmarks(&items, now());
                format!("Imported {n} bookmarks from {label}.")
            }
            Ok(Err(e)) => format!("Could not import from {label}: {e}"),
            Err(_) => "The import failed.".to_string(),
        };
        if let Some(w) = wk.upgrade() {
            w.show_infobar(&msg, vec![("Show Bookmarks", true, Box::new({
                let wk = Rc::downgrade(&w);
                move || {
                    if let Some(w) = wk.upgrade() {
                        w.add_tab(Some("kwick:bookmarks"), true, false);
                    }
                }
            })), ("Close", false, Box::new(|| {}))]);
            for w in shared().windows.borrow().iter() {
                w.update_star();
            }
        }
    });
}
