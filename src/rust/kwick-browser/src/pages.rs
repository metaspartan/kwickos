use crate::look::Palette;
use crate::store::{Bookmark, Visit};

const EMBLEM_SVG: &str = concat!(
    "<svg class=emblem viewBox=\"0 0 128 128\" aria-hidden=true>",
    "<defs>",
    "<linearGradient id=\"kb-bg\" x1=\"0.12\" y1=\"0\" x2=\"0.88\" y2=\"1\">",
    "<stop offset=\"0\" stop-color=\"#f8fbff\"/><stop offset=\"0.55\" stop-color=\"#e8f1ff\"/><stop offset=\"1\" stop-color=\"#c9dcf7\"/>",
    "</linearGradient>",
    "<radialGradient id=\"kb-dial\" cx=\"0.38\" cy=\"0.24\" r=\"0.82\">",
    "<stop offset=\"0\" stop-color=\"#48c6ff\"/><stop offset=\"0.46\" stop-color=\"#1d6cf5\"/><stop offset=\"0.86\" stop-color=\"#133cb5\"/><stop offset=\"1\" stop-color=\"#0d267a\"/>",
    "</radialGradient>",
    "<linearGradient id=\"kb-stem\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">",
    "<stop offset=\"0\" stop-color=\"#ffffff\"/><stop offset=\"1\" stop-color=\"#dcebff\"/>",
    "</linearGradient>",
    "<linearGradient id=\"kb-nt\" x1=\"0\" y1=\"1\" x2=\"1\" y2=\"0\">",
    "<stop offset=\"0\" stop-color=\"#ff3b30\"/><stop offset=\"1\" stop-color=\"#ff6b4a\"/>",
    "</linearGradient>",
    "<linearGradient id=\"kb-nb\" x1=\"0\" y1=\"1\" x2=\"1\" y2=\"0\">",
    "<stop offset=\"0\" stop-color=\"#c81e1e\"/><stop offset=\"1\" stop-color=\"#ef4444\"/>",
    "</linearGradient>",
    "<linearGradient id=\"kb-st\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">",
    "<stop offset=\"0\" stop-color=\"#ffffff\"/><stop offset=\"1\" stop-color=\"#cfe8ff\"/>",
    "</linearGradient>",
    "<linearGradient id=\"kb-sb\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\">",
    "<stop offset=\"0\" stop-color=\"#9cc8f5\"/><stop offset=\"1\" stop-color=\"#60a5fa\"/>",
    "</linearGradient>",
    "</defs>",
    "<rect x=\"8\" y=\"8\" width=\"112\" height=\"112\" rx=\"26.5\" fill=\"url(#kb-bg)\"/>",
    "<rect x=\"8.75\" y=\"8.75\" width=\"110.5\" height=\"110.5\" rx=\"25.75\" fill=\"none\" stroke=\"#ffffff\" stroke-opacity=\"0.85\" stroke-width=\"1.5\"/>",
    "<circle cx=\"64\" cy=\"64\" r=\"46\" fill=\"url(#kb-dial)\"/>",
    "<g stroke=\"#ffffff\" stroke-linecap=\"round\" opacity=\"0.85\">",
    "<line x1=\"64\" y1=\"22\" x2=\"64\" y2=\"28.5\" stroke-width=\"2.2\"/>",
    "<line x1=\"64\" y1=\"99.5\" x2=\"64\" y2=\"106\" stroke-width=\"2.2\"/>",
    "<line x1=\"22\" y1=\"64\" x2=\"28.5\" y2=\"64\" stroke-width=\"2.2\"/>",
    "<line x1=\"99.5\" y1=\"64\" x2=\"106\" y2=\"64\" stroke-width=\"2.2\"/>",
    "</g>",
    "<polygon points=\"51,64 89.5,91 61,62.5\" fill=\"url(#kb-st)\"/>",
    "<polygon points=\"51,64 89.5,91 55.5,72.5\" fill=\"url(#kb-sb)\"/>",
    "<polygon points=\"51,64 89.5,37 55.5,55.5\" fill=\"url(#kb-nt)\"/>",
    "<polygon points=\"51,64 89.5,37 61,65.5\" fill=\"url(#kb-nb)\"/>",
    "<rect x=\"43.5\" y=\"36\" width=\"10.5\" height=\"56\" rx=\"5.25\" fill=\"url(#kb-stem)\"/>",
    "<circle cx=\"51\" cy=\"64\" r=\"3.6\" fill=\"#ffffff\"/>",
    "<circle cx=\"51\" cy=\"64\" r=\"1.5\" fill=\"#cbd5e1\"/>",
    "</svg>"
);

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

fn fmt_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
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

fn quick_access_tiles() -> String {
    let items: &[(&str, &str, &str, &str)] = &[
        (
            "kwick:bookmarks",
            "Bookmarks",
            "linear-gradient(145deg,#3b82f6,#1d4ed8)",
            "<svg viewBox=\"0 0 24 24\" fill=\"currentColor\"><path d=\"M12 3.2l2.6 5.4 6 .8-4.4 4.2 1.1 6-5.3-2.9-5.3 2.9 1.1-6-4.4-4.2 6-.8z\"/></svg>",
        ),
        (
            "kwick:history",
            "History",
            "linear-gradient(145deg,#0ea5e9,#0369a1)",
            "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.1\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><circle cx=\"12\" cy=\"12\" r=\"8.5\"/><path d=\"M12 7.5v4.8l3.2 2\"/></svg>",
        ),
        (
            "kwick:downloads",
            "Downloads",
            "linear-gradient(145deg,#10b981,#047857)",
            "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M12 4.5v10.5\"/><path d=\"M7.5 11.2L12 15.7l4.5-4.5\"/><path d=\"M5 19.2h14\"/></svg>",
        ),
        (
            "https://metaspartan.github.io/kwickos",
            "KwickOS",
            "linear-gradient(145deg,#2563eb,#1e3a8a)",
            "<span>K</span>",
        ),
        (
            "https://duckduckgo.com/",
            "DuckDuckGo",
            "linear-gradient(145deg,#f97316,#c2410c)",
            "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.2\" stroke-linecap=\"round\"><circle cx=\"10.8\" cy=\"10.8\" r=\"6.2\"/><path d=\"M15.6 15.6L20 20\"/></svg>",
        ),
        (
            "https://www.wikipedia.org/",
            "Wikipedia",
            "linear-gradient(145deg,#64748b,#334155)",
            "<span style=\"font-family:Georgia,serif\">W</span>",
        ),
        (
            "https://github.com/",
            "GitHub",
            "linear-gradient(145deg,#475569,#1e293b)",
            "<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.1\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M9 7l-4.5 5L9 17\"/><path d=\"M15 7l4.5 5-4.5 5\"/></svg>",
        ),
        (
            "https://developer.mozilla.org/",
            "MDN Web",
            "linear-gradient(145deg,#6366f1,#4338ca)",
            "<span>M</span>",
        ),
    ];
    let mut out = String::new();
    for (url, label, bg, icon) in items {
        out.push_str(&format!(
            "<a class=tile href=\"{u}\" title=\"{l}\"><span class=ic style=\"background:{bg}\">{icon}</span><span class=tt>{l}</span></a>",
            u = esc(url),
            l = esc(label),
            bg = bg,
            icon = icon
        ));
    }
    out
}

pub fn newtab(p: &Palette, top: &[Visit], engine_name: &str, search_url: &str, private: bool, blocking_on: bool, rule_count: usize) -> String {
    let action = search_url.split('?').next().unwrap_or("https://duckduckgo.com/");
    let param = search_url
        .split('?')
        .nth(1)
        .and_then(|q| q.split('&').find(|kv| kv.contains("{q}")))
        .and_then(|kv| kv.split('=').next())
        .unwrap_or("q");
    let (section_title, tiles_inner) = if top.is_empty() {
        ("Quick Access", quick_access_tiles())
    } else {
        let mut tiles = String::new();
        for v in top.iter().take(8) {
            let title = if v.title.trim().is_empty() { crate::urlx::display_host(&v.url) } else { v.title.clone() };
            let host = crate::urlx::display_host(&v.url);
            tiles.push_str(&format!(
                "<a class=tile href=\"{u}\" title=\"{t}\"><span class=\"ic mono\" style=\"--h:{h}\">{l}</span><span class=tt>{host}</span></a>",
                u = esc(&v.url),
                t = esc(&title),
                h = hue(&host),
                l = esc(&letter(&v.url, &title)),
                host = esc(&host)
            ));
        }
        ("Favorites", tiles)
    };
    let (shield_cls, report_title, report_sub) = if blocking_on {
        let sub = if rule_count > 0 {
            format!("{} native bytecode rules \u{00b7} Fast, private browsing", fmt_count(rule_count))
        } else {
            "Built-in tracker shield \u{00b7} Fast, private browsing".to_string()
        };
        ("rc-ic active", "Tracking Protection Active", sub)
    } else {
        (
            "rc-ic paused",
            "Tracking Protection Paused",
            "Turn on content blocking in Settings for faster, private browsing".to_string(),
        )
    };
    let private_badge = if private { "<span class=priv-pill>Private</span>" } else { "" };
    let private_card = if private {
        "<div class=priv-card><strong>Private window</strong><p>Pages you visit here are not kept in history, and cookies and site data are deleted when you close the last private window.</p></div>"
    } else {
        ""
    };
    let glow = if p.dark {
        "radial-gradient(ellipse 80% 42% at 50% 0%, color-mix(in srgb, var(--accent) 11%, transparent), transparent 72%)"
    } else {
        "radial-gradient(ellipse 80% 42% at 50% 0%, color-mix(in srgb, var(--accent) 8%, transparent), transparent 72%)"
    };
    let (l1, l2) = if p.dark { (48, 36) } else { (54, 42) };
    let css = format!(
        "body {{ min-height: 100vh; display: flex; justify-content: center; background: {glow}, var(--bg); }}\n\
         .home {{ width: 100%; max-width: 600px; padding: clamp(28px, 9vh, 88px) 20px 36px; display: flex; flex-direction: column; align-items: center; }}\n\
         .hero {{ display: flex; align-items: center; justify-content: center; gap: 13px; margin-bottom: 24px; }}\n\
         .emblem {{ width: 48px; height: 48px; flex: none; filter: drop-shadow(0 4px 10px rgba(13,38,122,0.22)); }}\n\
         .hero-text {{ display: flex; align-items: center; gap: 8px; }}\n\
         .brand {{ font-size: 26px; font-weight: 700; letter-spacing: -0.025em; color: var(--text); line-height: 1.1; }}\n\
         .priv-pill {{ font-size: 11px; font-weight: 600; padding: 3px 8px; border-radius: 999px; background: color-mix(in srgb, #7c3aed 22%, transparent); color: {priv_fg}; }}\n\
         .search-form {{ width: 100%; max-width: 560px; margin-bottom: 28px; }}\n\
         .search-pill {{ display: flex; align-items: center; gap: 10px; width: 100%; height: 48px; padding: 0 16px; border-radius: 999px; background: var(--card); border: 1px solid var(--hairline); box-shadow: var(--shadow); transition: box-shadow .15s ease, border-color .15s ease; }}\n\
         .search-pill:focus-within {{ border-color: var(--accent); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 32%, transparent); }}\n\
         .search-pill svg {{ width: 16px; height: 16px; flex: none; color: var(--sub); }}\n\
         .search-pill input[type=search] {{ flex: 1; min-width: 0; width: 100%; height: 100%; border: none; background: transparent; padding: 0; margin: 0; font-size: 15px; color: var(--text); outline: none; box-shadow: none; }}\n\
         .search-pill input[type=search]::placeholder {{ color: var(--sub); opacity: 0.85; }}\n\
         .section {{ width: 100%; max-width: 560px; }}\n\
         .sec-head {{ font-size: 12px; font-weight: 600; color: var(--sub); letter-spacing: 0.03em; text-transform: uppercase; margin: 0 0 12px 4px; text-align: left; }}\n\
         .tiles {{ display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 14px 12px; margin-bottom: 26px; }}\n\
         .tile {{ display: flex; flex-direction: column; align-items: center; gap: 7px; padding: 8px 4px; border-radius: 14px; color: var(--text); text-decoration: none; min-width: 0; transition: background .12s ease, transform .1s ease; }}\n\
         .tile:hover {{ background: var(--card); text-decoration: none; }}\n\
         .tile:active {{ transform: scale(0.96); }}\n\
         .ic {{ width: 54px; height: 54px; border-radius: 15px; display: grid; place-items: center; font-size: 22px; font-weight: 700; color: #ffffff; box-shadow: inset 0 1px 0 rgba(255,255,255,0.24), 0 3px 10px rgba(0,0,0,0.16); }}\n\
         .ic.mono {{ background: linear-gradient(145deg, hsl(var(--h) 62% {l1}%), hsl(var(--h) 58% {l2}%)); }}\n\
         .ic svg {{ width: 24px; height: 24px; }}\n\
         .tt {{ font-size: 12px; font-weight: 500; color: var(--sub); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: center; }}\n\
         .report-card {{ width: 100%; display: flex; align-items: center; gap: 14px; padding: 14px 16px; border-radius: 16px; background: var(--card); border: 1px solid var(--hairline); box-shadow: var(--shadow); text-align: left; }}\n\
         .rc-ic {{ width: 40px; height: 40px; border-radius: 12px; flex: none; display: grid; place-items: center; }}\n\
         .rc-ic.active {{ background: color-mix(in srgb, #10b981 18%, transparent); color: {ok_fg}; }}\n\
         .rc-ic.paused {{ background: color-mix(in srgb, #f59e0b 18%, transparent); color: {warn_fg}; }}\n\
         .rc-ic svg {{ width: 20px; height: 20px; }}\n\
         .rc-body {{ flex: 1; min-width: 0; }}\n\
         .rc-title {{ font-size: 14px; font-weight: 600; color: var(--text); line-height: 1.3; }}\n\
         .rc-sub {{ font-size: 12.5px; color: var(--sub); line-height: 1.35; margin-top: 2px; }}\n\
         .priv-card {{ width: 100%; margin-top: 14px; padding: 13px 16px; border-radius: 16px; background: color-mix(in srgb, #7c3aed 12%, var(--card)); border: 1px solid color-mix(in srgb, #7c3aed 26%, var(--hairline)); text-align: left; }}\n\
         .priv-card strong {{ display: block; font-size: 13px; color: var(--text); margin-bottom: 3px; }}\n\
         .priv-card p {{ margin: 0; font-size: 12.5px; color: var(--sub); line-height: 1.4; }}\n\
         @media (max-width: 600px) {{\n\
           .home {{ padding: 26px 16px 28px; }}\n\
           .hero {{ gap: 10px; margin-bottom: 20px; }}\n\
           .emblem {{ width: 42px; height: 42px; }}\n\
           .brand {{ font-size: 22px; }}\n\
           .search-form {{ margin-bottom: 24px; }}\n\
           .search-pill {{ height: 46px; padding: 0 14px; }}\n\
           .search-pill input[type=search] {{ min-height: 0; font-size: 15px; }}\n\
           .tiles {{ grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px 6px; margin-bottom: 22px; }}\n\
           .tile {{ padding: 6px 2px; gap: 6px; }}\n\
           .ic {{ width: 50px; height: 50px; border-radius: 14px; font-size: 20px; }}\n\
           .ic svg {{ width: 22px; height: 22px; }}\n\
           .tt {{ font-size: 11.5px; }}\n\
           .report-card {{ padding: 13px 12px; gap: 11px; }}\n\
           .rc-ic {{ width: 36px; height: 36px; border-radius: 10px; }}\n\
           .rc-ic svg {{ width: 18px; height: 18px; }}\n\
           .rc-sub {{ font-size: 11.5px; }}\n\
         }}\n",
        glow = glow,
        l1 = l1,
        l2 = l2,
        ok_fg = if p.dark { "#34d399" } else { "#059669" },
        warn_fg = if p.dark { "#fbbf24" } else { "#d97706" },
        priv_fg = if p.dark { "#c4b5fd" } else { "#6d28d9" },
    );
    let body = format!(
        "<main class=home>\
         <header class=hero>{emblem}<div class=hero-text><span class=brand>K Browser</span>{pb}</div></header>\
         <form class=search-form action=\"{a}\" method=get><div class=search-pill><svg viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" aria-hidden=true><circle cx=\"7\" cy=\"7\" r=\"5\"/><path d=\"M11 11l3.5 3.5\" stroke-linecap=\"round\"/></svg><input type=search name=\"{n}\" placeholder=\"Search or enter website\" aria-label=\"Search with {e}\" autocomplete=off></div></form>\
         <section class=section><div class=sec-head>{sec}</div><div class=tiles>{tiles}</div></section>\
         <section class=section><div class=sec-head>Privacy Report</div><div class=report-card><span class=\"{scls}\" aria-hidden=true><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M12 3l7 3v5.5c0 4.5-3 8.4-7 9.5-4-1.1-7-5-7-9.5V6l7-3z\"/><path d=\"M9 12.2l2 2 4.2-4.4\"/></svg></span><div class=rc-body><div class=rc-title>{rt}</div><div class=rc-sub>{rs}</div></div></div>{pc}</section>\
         </main>",
        emblem = EMBLEM_SVG,
        pb = private_badge,
        a = esc(action),
        n = esc(param),
        e = esc(engine_name),
        sec = esc(section_title),
        tiles = tiles_inner,
        scls = shield_cls,
        rt = esc(report_title),
        rs = esc(&report_sub),
        pc = private_card,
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
        "<div class=wrap><h1>History</h1><form class=bar action=\"kwick:history\" method=get><input type=search name=q value=\"{}\" placeholder=\"Search history\" autocomplete=off><button class=primary type=submit>Search</button></form>",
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
            "<div class=row><span class=fav>{l}</span><div class=meta><a class=t href=\"{u}\">{t}</a><span class=u>{h}</span></div><span class=time>{tm}</span><a class=x title=\"Remove from history\" href=\"kwick:history?q={q}&amp;del={ue}\">\u{2715}</a></div>",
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
    body.push_str("<div class=actions-card><a href=\"kwick:history?clear=hour\">Clear the last hour</a><a href=\"kwick:history?clear=day\">Clear today</a><a href=\"kwick:history?clear=all\">Clear all history</a></div></div>");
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
            "<div class=row><span class=fav>{l}</span><div class=meta><a class=t href=\"{u}\">{t}</a><span class=u>{h}</span></div><a class=x title=\"Delete bookmark\" href=\"kwick:bookmarks?del={id}\">\u{2715}</a></div>",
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
                "<div class=row><span class=fav>\u{2193}</span><div class=meta><span class=t title=\"{p}\">{n}</span><span class=u>{s} \u{00b7} {u}</span></div></div>",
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
    let css = ".wrap { max-width: 560px; padding-top: 14vh; } .err-card { background: var(--card); border: 1px solid var(--hairline); border-radius: 18px; padding: 24px 22px; box-shadow: var(--shadow); } .err-card p { color: var(--sub); margin: 8px 0 0; overflow-wrap: anywhere; } .ic { font-size: 36px; margin-bottom: 10px; }";
    let body = format!(
        "<div class=wrap><div class=err-card><div class=ic>\u{26a0}\u{fe0f}</div><h1>{h}</h1><p>{m}</p><p>{u}</p><p style=\"margin-top:24px\"><a href=\"{ua}\"><button class=primary>Try Again</button></a></p></div></div>",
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
        let h = newtab(&pal(), &top, "DuckDuckGo", "https://duckduckgo.com/?q={q}", false, true, 1240);
        assert!(h.contains("action=\"https://duckduckgo.com/\""));
        assert!(h.contains("name=\"q\""));
        assert!(h.contains("debian.org"));
        assert!(h.contains("Debian &lt;script&gt;"));
        assert!(!h.contains("Debian <script>"));
        assert!(h.contains("1,240 native bytecode rules"));
        assert!(h.contains("Tracking Protection Active"));
        let h = newtab(&pal(), &[], "Wikipedia", "https://en.wikipedia.org/w/index.php?search={q}", true, false, 0);
        assert!(h.contains("name=\"search\""));
        assert!(h.contains("Private window"));
        assert!(h.contains("Quick Access"));
        assert!(h.contains("Tracking Protection Paused"));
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
