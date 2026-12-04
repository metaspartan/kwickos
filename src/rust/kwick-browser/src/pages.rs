use crate::look::Palette;
use crate::store::{Bookmark, Visit};

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

fn shell(p: &Palette, title: &str, extra_css: &str, body: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=utf-8><meta name=viewport content=\"width=device-width, initial-scale=1\"><title>{}</title><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src kwick: data:; form-action kwick: https: http:; script-src 'none'\"><style>{}{}</style></head><body>{}</body></html>",
        esc(title),
        crate::look::page_css(p),
        extra_css,
        body
    )
}

fn letter(url: &str, title: &str) -> String {
    let h = crate::urlx::display_host(url);
    let src = if h.is_empty() { title } else { &h };
    src.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "\u{2022}".into())
}

fn hue(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h % 360
}

pub fn qparam(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|x| u8::from_str_radix(x, 16).ok());
                match h {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn newtab(p: &Palette, top: &[Visit], engine_name: &str, search_url: &str, private: bool) -> String {
    let action = search_url.split('?').next().unwrap_or("https://duckduckgo.com/");
    let param = search_url.split('?').nth(1).and_then(|q| q.split('&').find(|kv| kv.contains("{q}"))).and_then(|kv| kv.split('=').next()).unwrap_or("q");
    let mut tiles = String::new();
    for v in top.iter().take(8) {
        let title = if v.title.trim().is_empty() { crate::urlx::display_host(&v.url) } else { v.title.clone() };
        let host = crate::urlx::display_host(&v.url);
        tiles.push_str(&format!(
            "<a class=tile href=\"{u}\" title=\"{t}\"><span class=ic style=\"--h:{h}\">{l}</span><span class=tt>{host}</span></a>",
            u = esc(&v.url),
            t = esc(&title),
            h = hue(&host),
            l = esc(&letter(&v.url, &title)),
            host = esc(&host)
        ));
    }
    let tiles_html = if tiles.is_empty() { String::new() } else { format!("<div class=tiles>{tiles}</div>") };
    let note = if private {
        "<p class=note>Private window: pages you visit here are not kept in history, and cookies and site data are deleted when you close the last private window.</p>"
    } else {
        ""
    };
    let css = format!(
        "body {{ min-height: 100vh; display: flex; align-items: flex-start; justify-content: center; }}\n\
         .home {{ width: min(640px, calc(100vw - 24px)); margin-top: clamp(36px, 16vh, 160px); padding-bottom: 32px; text-align: center; }}\n\
         .mark {{ font-size: clamp(22px, 5vw, 28px); font-weight: 700; letter-spacing: -0.02em; margin-bottom: 22px; color: var(--text); }}\n\
         .mark b {{ color: var(--accent); }}\n\
         form {{ position: relative; }}\n\
         .home form input[type=search] {{ font-size: 16px; min-height: 46px; padding: 12px 18px 12px 44px; border-radius: 999px; background: var(--card); box-shadow: 0 1px 3px rgba(0,0,0,.08), inset 0 0 0 1px var(--line); }}\n\
         .home form input[type=search]:focus {{ box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 45%, transparent); }}\n\
         form svg {{ position: absolute; left: 17px; top: 50%; transform: translateY(-50%); width: 16px; height: 16px; color: var(--sub); pointer-events: none; }}\n\
         .tiles {{ display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 14px; margin-top: 32px; }}\n\
         .tile {{ display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 14px 6px 10px; min-height: 44px; border-radius: var(--radius); color: var(--text); text-decoration: none; }}\n\
         .tile:hover {{ background: var(--card); text-decoration: none; }}\n\
         .ic {{ width: 48px; height: 48px; border-radius: 12px; display: grid; place-items: center; font-size: 20px; font-weight: 650; color: #fff; background: hsl(var(--h) 55% {l}%); }}\n\
         .tt {{ font-size: 12px; color: var(--sub); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}\n\
         .note {{ color: var(--sub); font-size: 13px; margin-top: 28px; }}\n\
         @media (max-width: 520px) {{\n\
           .home {{ margin-top: 28px; }}\n\
           .tiles {{ grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; margin-top: 24px; }}\n\
           .tile {{ padding: 12px 8px; }}\n\
         }}\n",
        l = if p.dark { 42 } else { 48 }
    );
    let body = format!(
        "<div class=home><div class=mark>K <b>Browser</b></div><form action=\"{a}\" method=get><svg viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.6\"><circle cx=\"7\" cy=\"7\" r=\"5\"/><path d=\"M11 11l3.5 3.5\" stroke-linecap=\"round\"/></svg><input type=search name=\"{n}\" placeholder=\"Search with {e} or enter an address\" autocomplete=off></form>{tiles}{note}</div>",
        a = esc(action),
        n = esc(param),
        e = esc(engine_name),
        tiles = tiles_html,
        note = note
    );
    shell(p, "New Tab", &css, &body)
}

fn day_label(ts: i64, now: i64) -> String {
    let d = gtk::glib::DateTime::from_unix_local(ts).ok();
    let n = gtk::glib::DateTime::from_unix_local(now).ok();
    match (d, n) {
        (Some(d), Some(n)) => {
            let dd = (d.year(), d.day_of_year());
            let nd = (n.year(), n.day_of_year());
            if dd == nd {
                "Today".into()
            } else if n.add_days(-1).map(|y| (y.year(), y.day_of_year()) == dd).unwrap_or(false) {
                "Yesterday".into()
            } else {
                d.format("%A, %e %B %Y").map(|s| s.to_string().replace("  ", " ")).unwrap_or_default()
            }
        }
        _ => String::new(),
    }
}

fn clock(ts: i64) -> String {
    gtk::glib::DateTime::from_unix_local(ts).ok().and_then(|d| d.format("%H:%M").ok()).map(|s| s.to_string()).unwrap_or_default()
}

pub fn history(p: &Palette, visits: &[Visit], query: &str, now: i64) -> String {
    let mut body = format!(
        "<div class=wrap><h1>History</h1><form class=bar action=\"kwick:history\" method=get><input type=search name=q value=\"{}\" placeholder=\"Search history\" autocomplete=off><button type=submit>Search</button></form>",
        esc(query)
    );
    if visits.is_empty() {
        body.push_str(if query.is_empty() { "<div class=empty>Pages you visit will appear here.</div>" } else { "<div class=empty>No pages in your history match.</div>" });
    }
    let mut cur = String::new();
    let mut open = false;
    for v in visits {
        let day = day_label(v.last_visit, now);
        if day != cur {
            if open {
                body.push_str("</div>");
            }
            body.push_str(&format!("<h2>{}</h2><div class=list>", esc(&day)));
            cur = day;
            open = true;
        }
        let title = if v.title.trim().is_empty() { v.url.clone() } else { v.title.clone() };
        body.push_str(&format!(
            "<div class=row><span class=time>{tm}</span><span class=fav>{l}</span><a class=t href=\"{u}\">{t}</a><span class=u>{h}</span><a class=x title=\"Remove from history\" href=\"kwick:history?q={q}&amp;del={ue}\">\u{2715}</a></div>",
            tm = esc(&clock(v.last_visit)),
            l = esc(&letter(&v.url, &title)),
            u = esc(&v.url),
            t = esc(&title),
            h = esc(&crate::urlx::display_host(&v.url)),
            q = crate::urlx::encode_component(query),
            ue = crate::urlx::encode_component(&v.url)
        ));
    }
    if open {
        body.push_str("</div>");
    }
    body.push_str("<p style=\"margin-top:28px\"><a href=\"kwick:history?clear=hour\">Clear the last hour</a> \u{00b7} <a href=\"kwick:history?clear=day\">Clear today</a> \u{00b7} <a href=\"kwick:history?clear=all\">Clear all history</a></p></div>");
    shell(p, "History", "", &body)
}

pub fn bookmarks(p: &Palette, items: &[Bookmark]) -> String {
    let mut body = String::from("<div class=wrap><h1>Bookmarks</h1><div class=bar><a href=\"kwick:bookmarks?import=1\"><button>Import from Firefox or Chromium\u{2026}</button></a></div>");
    if items.is_empty() {
        body.push_str("<div class=empty>Bookmark a page with the star in the address bar, or import your bookmarks.</div>");
    }
    let mut cur: Option<String> = None;
    for b in items {
        if cur.as_deref() != Some(b.folder.as_str()) {
            if cur.is_some() {
                body.push_str("</div>");
            }
            let name = if b.folder.is_empty() { "Bookmarks".to_string() } else { b.folder.replace('/', " \u{203a} ") };
            body.push_str(&format!("<h2>{}</h2><div class=list>", esc(&name)));
            cur = Some(b.folder.clone());
        }
        let title = if b.title.trim().is_empty() { b.url.clone() } else { b.title.clone() };
        body.push_str(&format!(
            "<div class=row><span class=fav>{l}</span><a class=t href=\"{u}\">{t}</a><span class=u>{h}</span><a class=x title=\"Delete bookmark\" href=\"kwick:bookmarks?del={id}\">\u{2715}</a></div>",
            l = esc(&letter(&b.url, &title)),
            u = esc(&b.url),
            t = esc(&title),
            h = esc(&crate::urlx::display_host(&b.url)),
            id = b.id
        ));
    }
    if cur.is_some() {
        body.push_str("</div>");
    }
    body.push_str("</div>");
    shell(p, "Bookmarks", "", &body)
}

pub struct DownloadRow {
    pub name: String,
    pub url: String,
    pub path: String,
    pub state: String,
}

pub fn downloads(p: &Palette, items: &[DownloadRow]) -> String {
    let mut body = String::from("<div class=wrap><h1>Downloads</h1>");
    if items.is_empty() {
        body.push_str("<div class=empty>Files you download in this session appear here.</div>");
    } else {
        body.push_str("<div class=list>");
        for d in items {
            body.push_str(&format!(
                "<div class=row><span class=fav>\u{2193}</span><span class=t title=\"{p}\">{n}</span><span class=u>{s}</span><span class=u>{u}</span></div>",
                n = esc(&d.name),
                s = esc(&d.state),
                u = esc(&crate::urlx::display_host(&d.url)),
                p = esc(&d.path)
            ));
        }
        body.push_str("</div>");
    }
    body.push_str("</div>");
    shell(p, "Downloads", "", &body)
}

pub fn error(p: &Palette, url: &str, message: &str) -> String {
    let host = crate::urlx::display_host(url);
    let head = if host.is_empty() { "This page could not be loaded".to_string() } else { format!("Cannot reach {host}") };
    let css = ".wrap { max-width: 560px; padding-top: 16vh; } .wrap p { color: var(--sub); } .ic { font-size: 40px; margin-bottom: 12px; }";
    let body = format!(
        "<div class=wrap><div class=ic>\u{26a0}\u{fe0f}</div><h1>{h}</h1><p>{m}</p><p class=u>{u}</p><p style=\"margin-top:24px\"><a href=\"{ua}\"><button class=primary>Try Again</button></a></p></div>",
        h = esc(&head),
        m = esc(message),
        u = esc(url),
        ua = esc(url)
    );
    shell(p, &head, css, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{palette, Look};

    fn pal() -> Palette {
        palette(&Look::parse("macos", Some("light"), None), false)
    }

    #[test]
    fn escapes_html() {
        assert_eq!(esc("<a href=\"x\">'&'</a>"), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
    }

    #[test]
    fn decodes_query() {
        assert_eq!(qparam("q=a+b%20c&del=https%3A%2F%2Fx.org%2F", "del").unwrap(), "https://x.org/");
        assert_eq!(qparam("q=a+b%20c", "q").unwrap(), "a b c");
        assert_eq!(qparam("q=%zz%", "q").unwrap(), "%zz%");
        assert!(qparam("a=1", "b").is_none());
    }

    #[test]
    fn newtab_lists_top_sites() {
        let top = vec![Visit { url: "https://www.debian.org/".into(), title: "Debian <script>".into(), visits: 3, last_visit: 0 }];
        let h = newtab(&pal(), &top, "DuckDuckGo", "https://duckduckgo.com/?q={q}", false);
        assert!(h.contains("action=\"https://duckduckgo.com/\""));
        assert!(h.contains("name=\"q\""));
        assert!(h.contains("debian.org"));
        assert!(h.contains("Debian &lt;script&gt;"));
        assert!(!h.contains("Debian <script>"));
        let h = newtab(&pal(), &[], "Wikipedia", "https://en.wikipedia.org/w/index.php?search={q}", true);
        assert!(h.contains("name=\"search\""));
        assert!(h.contains("Private window"));
    }

    #[test]
    fn history_groups_and_links_delete() {
        let now = 1_800_000_000;
        let v = vec![Visit { url: "https://kde.org/a?b=c".into(), title: "".into(), visits: 1, last_visit: now - 60 }];
        let h = history(&pal(), &v, "kde", now);
        assert!(h.contains("Today"));
        assert!(h.contains("kwick:history?q=kde&amp;del=https%3A%2F%2Fkde.org%2Fa%3Fb%3Dc"));
        assert!(history(&pal(), &[], "", now).contains("will appear here"));
    }

    #[test]
    fn bookmarks_group_by_folder() {
        let b = vec![
            Bookmark { id: 1, url: "https://a.org/".into(), title: "A".into(), folder: "".into(), added: 0 },
            Bookmark { id: 2, url: "https://b.org/".into(), title: "B".into(), folder: "Imported from Firefox/Toolbar".into(), added: 0 },
        ];
        let h = bookmarks(&pal(), &b);
        assert!(h.contains("Imported from Firefox \u{203a} Toolbar"));
        assert!(h.contains("kwick:bookmarks?del=2"));
    }

    #[test]
    fn error_page_names_host() {
        let h = error(&pal(), "https://nowhere.invalid/x", "Could not resolve host");
        assert!(h.contains("Cannot reach nowhere.invalid"));
    }
}
