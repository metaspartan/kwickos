use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Cupertino,
    Redmond,
    Helsinki,
}

impl Layout {
    pub fn from_cfg(s: &str) -> Layout {
        match s.trim() {
            "windows" | "redmond" => Layout::Redmond,
            "linux" | "helsinki" => Layout::Helsinki,
            _ => Layout::Cupertino,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Layout::Cupertino => "cupertino",
            Layout::Redmond => "redmond",
            Layout::Helsinki => "helsinki",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub layout: Layout,
    pub dark: Option<bool>,
    pub accent_light: Option<String>,
    pub accent_dark: Option<String>,
}

fn valid_hex(s: &str) -> Option<String> {
    let t = s.trim();
    let h = t.strip_prefix('#')?;
    if (h.len() == 6 || h.len() == 8) && h.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", h[..6].to_ascii_lowercase()))
    } else {
        None
    }
}

impl Look {
    pub fn parse(layout: &str, appearance: Option<&str>, colors: Option<&str>) -> Look {
        let dark = match appearance.map(str::trim) {
            Some("light") => Some(false),
            Some("dark") => Some(true),
            _ => None,
        };
        let c: Option<serde_json::Value> = colors.and_then(|c| serde_json::from_str(c).ok());
        let pick = |k: &str| c.as_ref().and_then(|v| v.pointer(&format!("/{k}/accent"))).and_then(|a| a.as_str()).and_then(valid_hex);
        Look { layout: Layout::from_cfg(layout), dark, accent_light: pick("light"), accent_dark: pick("dark") }
    }

    pub fn read() -> Look {
        let rd = |n: &str| fs::read_to_string(crate::paths::kwick_config(n)).ok();
        let layout = std::env::var("KWICK_BROWSER_LAYOUT").ok().or_else(|| rd("layout")).unwrap_or_default();
        let appearance = std::env::var("KWICK_BROWSER_APPEARANCE").ok().or_else(|| rd("appearance"));
        Look::parse(&layout, appearance.as_deref(), rd("colors.json").as_deref())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub layout: Layout,
    pub accent: String,
    pub accent_fg: String,
    pub accent_text: String,
    pub window: String,
    pub toolbar: String,
    pub tabstrip: String,
    pub tab_active: String,
    pub field: String,
    pub field_focus: String,
    pub field_stroke: String,
    pub text: String,
    pub sub: String,
    pub line: String,
    pub hover: String,
    pub pressed: String,
    pub card: String,
    pub card_hover: String,
    pub popup: String,
    pub font: String,
    pub font_size: u32,
    pub radius: u32,
    pub control_radius: u32,
}

pub fn palette(look: &Look, system_dark: bool) -> Palette {
    let dark = look.dark.unwrap_or(system_dark);
    let light = !dark;
    let l = look.layout;
    let s = |a: &str, b: &str| if light { a.to_string() } else { b.to_string() };
    let mac_accent = if light { look.accent_light.clone().unwrap_or_else(|| "#007aff".into()) } else { look.accent_dark.clone().unwrap_or_else(|| "#0a84ff".into()) };
    let accent = match l {
        Layout::Cupertino => mac_accent,
        Layout::Redmond => s("#005fb8", "#60cdff"),
        Layout::Helsinki => s("#3584e4", "#3584e4"),
    };
    let accent_text = match l {
        Layout::Cupertino => accent.clone(),
        Layout::Redmond => s("#005fb8", "#60cdff"),
        Layout::Helsinki => s("#1c71d8", "#78aeed"),
    };
    let accent_fg = if l == Layout::Redmond && dark { "#000000".to_string() } else { "#ffffff".to_string() };
    match l {
        Layout::Cupertino => Palette {
            dark,
            layout: l,
            accent,
            accent_fg,
            accent_text,
            window: s("#ffffff", "#1e1e1e"),
            toolbar: s("#f6f6f6", "#2c2c2e"),
            tabstrip: s("#e8e8e8", "#232325"),
            tab_active: s("#f6f6f6", "#2c2c2e"),
            field: s("#e3e3e5", "#3a3a3c"),
            field_focus: s("#ffffff", "#1e1e1e"),
            field_stroke: s("rgba(0,0,0,0)", "rgba(0,0,0,0)"),
            text: s("#1d1d1f", "#f5f5f7"),
            sub: s("#6e6e73", "#98989d"),
            line: s("#d8d8dc", "#3a3a3c"),
            hover: s("rgba(0,0,0,0.06)", "rgba(255,255,255,0.08)"),
            pressed: s("rgba(0,0,0,0.1)", "rgba(255,255,255,0.12)"),
            card: s("#f5f5f7", "#2c2c2e"),
            card_hover: s("#ececf0", "#363638"),
            popup: s("#f6f6f6", "#2e2e2e"),
            font: "Inter".into(),
            font_size: 13,
            radius: 10,
            control_radius: 6,
        },
        Layout::Redmond => Palette {
            dark,
            layout: l,
            accent,
            accent_fg,
            accent_text,
            window: s("#f3f3f3", "#202020"),
            toolbar: s("#f9f9f9", "#2c2c2c"),
            tabstrip: s("#e8e8e8", "#1c1c1c"),
            tab_active: s("#f9f9f9", "#2c2c2c"),
            field: s("#ffffff", "#2d2d2d"),
            field_focus: s("#ffffff", "#1f1f1f"),
            field_stroke: s("rgba(0,0,0,0.12)", "rgba(255,255,255,0.08)"),
            text: s("#1b1b1b", "#ffffff"),
            sub: s("#5d5d5d", "#c5c5c5"),
            line: s("rgba(0,0,0,0.08)", "rgba(255,255,255,0.08)"),
            hover: s("rgba(0,0,0,0.05)", "rgba(255,255,255,0.07)"),
            pressed: s("rgba(0,0,0,0.09)", "rgba(255,255,255,0.11)"),
            card: s("#ffffff", "#2d2d2d"),
            card_hover: s("#f6f6f6", "#323232"),
            popup: s("#f9f9f9", "#2c2c2c"),
            font: "Selawik".into(),
            font_size: 14,
            radius: 8,
            control_radius: 4,
        },
        Layout::Helsinki => Palette {
            dark,
            layout: l,
            accent,
            accent_fg,
            accent_text,
            window: s("#fafafb", "#222226"),
            toolbar: s("#ebebed", "#2e2e32"),
            tabstrip: s("#ebebed", "#2e2e32"),
            tab_active: s("#fafafb", "#3a3a3e"),
            field: s("#e6e6e8", "#3a3a3e"),
            field_focus: s("#ffffff", "#2a2a2e"),
            field_stroke: s("rgba(0,0,0,0)", "rgba(0,0,0,0)"),
            text: s("rgba(0,0,6,0.8)", "#ffffff"),
            sub: s("rgba(0,0,6,0.55)", "rgba(255,255,255,0.6)"),
            line: s("rgba(0,0,0,0.1)", "rgba(255,255,255,0.1)"),
            hover: s("rgba(0,0,0,0.05)", "rgba(255,255,255,0.07)"),
            pressed: s("rgba(0,0,0,0.09)", "rgba(255,255,255,0.11)"),
            card: s("#ffffff", "#353539"),
            card_hover: s("#f4f4f6", "#3d3d41"),
            popup: s("#ffffff", "#36363a"),
            font: "Ubuntu Sans".into(),
            font_size: 13,
            radius: 12,
            control_radius: 6,
        },
    }
}

pub fn gtk_css(p: &Palette) -> String {
    let mut c = String::new();
    c.push_str(&format!(
        ":root {{ --accent-bg-color: {a}; --accent-color: {at}; --accent-fg-color: {af}; --window-bg-color: {w}; --window-fg-color: {t}; --view-bg-color: {w}; --view-fg-color: {t}; --headerbar-bg-color: {tb}; --headerbar-fg-color: {t}; --headerbar-backdrop-color: {tb}; --popover-bg-color: {pop}; --popover-fg-color: {t}; --dialog-bg-color: {pop}; --card-bg-color: {card}; --sidebar-bg-color: {strip}; }}\n",
        a = p.accent,
        at = p.accent_text,
        af = p.accent_fg,
        w = p.window,
        t = p.text,
        tb = p.toolbar,
        pop = p.popup,
        card = p.card,
        strip = p.tabstrip
    ));
    c.push_str(&format!(
        "window.kb-window {{ font-family: \"{f}\", \"Inter\", \"Noto Sans\", sans-serif; font-size: {fs}px; background: {w}; color: {t}; }}\n",
        f = p.font,
        fs = p.font_size,
        w = p.window,
        t = p.text
    ));
    c.push_str(&format!(
        ".kb-toolbar {{ background: {tb}; color: {t}; padding: 4px 8px; border-bottom: 1px solid {line}; min-height: 30px; }}\n\
         .kb-toolbar button.flat, .kb-tabstrip button.flat {{ min-width: 28px; min-height: 26px; padding: 0 4px; border-radius: {cr}px; color: {t}; }}\n\
         .kb-toolbar button.flat:hover, .kb-tabstrip button.flat:hover {{ background: {hover}; }}\n\
         .kb-toolbar button.flat:active {{ background: {pressed}; }}\n\
         .kb-toolbar button.flat:disabled {{ opacity: 0.35; }}\n\
         .kb-urlbox {{ background: {field}; color: {t}; border-radius: {cr}px; min-height: 28px; padding: 0 4px 0 9px; box-shadow: inset 0 0 0 1px {fstroke}; }}\n\
         .kb-urlbox.focused {{ background: {ffocus}; box-shadow: inset 0 0 0 1px {fstroke}, 0 0 0 3px alpha({a}, 0.45); }}\n\
         .kb-urlbox entry.kb-url {{ background: none; box-shadow: none; border: none; outline: none; min-height: 24px; padding: 0 2px; color: {t}; }}\n\
         .kb-urlbox button {{ min-width: 24px; min-height: 24px; padding: 0; margin: 0; border-radius: {cr}px; }}\n\
         .kb-urlbox button.kb-zoom {{ padding: 0 6px; font-size: 11px; font-weight: 600; color: {sub}; }}\n\
         .kb-urlbox .kb-sec {{ color: {sub}; margin-right: 2px; }}\n\
         .kb-urlbox button.accent, .kb-toolbar button.accent {{ color: {a}; }}\n\
         .kb-status {{ background: {pop}; color: {sub}; border-radius: 0 {cr}px 0 0; padding: 3px 8px; font-size: 12px; box-shadow: 0 0 0 1px {line}; }}\n\
         .kb-url-secure {{ color: {sub}; }}\n\
         .kb-url-insecure {{ color: #d70015; }}\n\
         .kb-tabstrip {{ background: {strip}; padding: 0 6px; }}\n\
         .kb-tabstrip tabbar, .kb-tabstrip tabbar > revealer > box {{ background: transparent; box-shadow: none; border: none; }}\n\
         .kb-tabstrip tabbar tab {{ color: {sub}; border-radius: {cr}px; }}\n\
         .kb-tabstrip tabbar tab:selected {{ background: {tabact}; color: {t}; box-shadow: 0 1px 2px rgba(0,0,0,0.12); }}\n\
         .kb-tabstrip tabbar tab:hover:not(:selected) {{ background: {hover}; }}\n\
         .kb-vtabs {{ background: {strip}; border-right: 1px solid {line}; }}\n\
         .kb-vtabs list {{ background: transparent; }}\n\
         .kb-vtabs row {{ border-radius: {cr}px; margin: 1px 6px; padding: 5px 8px; color: {t}; }}\n\
         .kb-vtabs row:hover {{ background: {hover}; }}\n\
         .kb-vtabs row:selected {{ background: {tabact}; box-shadow: 0 1px 2px rgba(0,0,0,0.10); color: {t}; }}\n\
         .kb-vtabs .kb-vtab-title {{ font-size: {small}px; }}\n\
         .kb-vtabs row button.circular {{ opacity: 0; min-width: 20px; min-height: 20px; padding: 0; }}\n\
         .kb-vtabs row:hover button.circular, .kb-vtabs row:selected button.circular {{ opacity: 1; }}\n\
         .kb-dim {{ color: {sub}; }}\n\
         .kb-findbar {{ background: {tb}; border-top: 1px solid {line}; padding: 4px 8px; }}\n\
         .kb-findbar entry {{ background: {field}; border-radius: {cr}px; min-height: 26px; box-shadow: inset 0 0 0 1px {fstroke}; }}\n\
         .kb-agent-banner {{ background: alpha({a}, 0.14); color: {t}; border-bottom: 1px solid alpha({a}, 0.35); padding: 4px 10px; }}\n\
         .kb-agent-banner button {{ background: {a}; color: {af}; border-radius: {cr}px; padding: 2px 12px; font-weight: 600; }}\n\
         .kb-infobar {{ background: {card}; color: {t}; border-bottom: 1px solid {line}; padding: 6px 10px; }}\n\
         .kb-progress {{ min-height: 2px; }}\n\
         .kb-progress trough {{ min-height: 2px; background: transparent; border: none; }}\n\
         .kb-progress progress {{ min-height: 2px; background: {a}; border-radius: 0; }}\n\
         .kb-suggest {{ background: {pop}; border-radius: {r}px; padding: 4px; }}\n\
         .kb-suggest row {{ border-radius: {cr}px; padding: 4px 8px; min-height: 28px; }}\n\
         .kb-suggest row:selected {{ background: {a}; color: {af}; }}\n\
         .kb-suggest row:selected .kb-dim {{ color: alpha({af}, 0.8); }}\n\
         .kb-downloads row {{ padding: 6px 4px; }}\n\
         .kb-private .kb-toolbar {{ background: {ptb}; color: #ffffff; }}\n\
         .kb-private .kb-urlbox {{ background: rgba(255,255,255,0.14); }}\n\
         .kb-private .kb-urlbox entry.kb-url, .kb-private .kb-urlbox .kb-sec, .kb-private .kb-urlbox button {{ color: #ffffff; }}\n\
         .kb-private .kb-toolbar button.flat, .kb-private .kb-tab-btn button {{ color: #ffffff; }}\n\
         .kb-tab-btn button {{ min-width: 28px; min-height: 26px; padding: 0 4px; border-radius: {cr}px; color: {t}; }}\n\
         .kb-tab-btn button:hover {{ background: {hover}; }}\n\
         .kb-touch .kb-toolbar {{ padding: 6px 8px; min-height: 46px; }}\n\
         .kb-touch .kb-toolbar button.flat, .kb-touch headerbar.kb-header button, .kb-touch .kb-tab-btn button {{ min-width: 44px; min-height: 44px; border-radius: 10px; }}\n\
         .kb-touch .kb-urlbox {{ min-height: 44px; border-radius: 12px; padding: 0 6px 0 12px; }}\n\
         .kb-touch .kb-urlbox entry.kb-url {{ min-height: 40px; font-size: 15px; }}\n\
         .kb-touch .kb-urlbox button {{ min-width: 36px; min-height: 36px; border-radius: 9px; }}\n\
         .kb-touch .kb-tabstrip tabbar tab {{ min-height: 40px; }}\n\
         .kb-touch .kb-suggest row {{ min-height: 44px; padding: 8px 12px; }}\n\
         .kb-touch .kb-findbar {{ padding: 6px 8px; }}\n\
         .kb-touch .kb-findbar entry {{ min-height: 40px; }}\n\
         .kb-compact .kb-toolbar {{ padding: 4px 6px; }}\n\
         .kb-narrow .kb-toolbar {{ padding: 4px; }}\n\
         .kb-badge {{ background: {a}; color: {af}; border-radius: 9px; padding: 0 6px; font-size: 11px; font-weight: 700; }}\n\
         .kb-sad {{ padding: 48px; }}\n",
        tb = p.toolbar,
        t = p.text,
        sub = p.sub,
        line = p.line,
        cr = p.control_radius,
        r = p.radius,
        hover = p.hover,
        pressed = p.pressed,
        field = p.field,
        ffocus = p.field_focus,
        fstroke = p.field_stroke,
        a = p.accent,
        af = p.accent_fg,
        strip = p.tabstrip,
        tabact = p.tab_active,
        card = p.card,
        pop = p.popup,
        small = p.font_size.saturating_sub(1),
        ptb = if p.dark { "#3b2b5e" } else { "#4b3a78" },
    ));
    match p.layout {
        Layout::Cupertino => {
            c.push_str(&format!(
                ".kb-cupertino .kb-toolbar {{ padding: 5px 10px; min-height: 32px; }}\n\
                 .kb-cupertino .kb-urlbox {{ min-height: 28px; }}\n\
                 .kb-cupertino .kb-urlbox entry.kb-url {{ font-size: 13px; }}\n\
                 .kb-cupertino .kb-tabstrip {{ border-bottom: 1px solid {line}; min-height: 30px; padding: 3px 8px; }}\n\
                 .kb-cupertino .kb-tabstrip tabbar tab {{ min-height: 24px; border-radius: 6px; }}\n",
                line = p.line
            ));
        }
        Layout::Redmond => {
            c.push_str(&format!(
                ".kb-redmond headerbar.kb-titletabs {{ background: {strip}; min-height: 40px; padding: 0 0 0 6px; box-shadow: none; border: none; }}\n\
                 .kb-redmond headerbar.kb-titletabs windowcontrols button {{ min-width: 46px; min-height: 32px; border-radius: 0; margin: 0; padding: 0; background: transparent; }}\n\
                 .kb-redmond headerbar.kb-titletabs windowcontrols button:hover {{ background: {hover}; }}\n\
                 .kb-redmond headerbar.kb-titletabs windowcontrols button.close:hover {{ background: #c42b1c; color: #ffffff; }}\n\
                 .kb-redmond headerbar.kb-titletabs windowcontrols button image {{ background: none; box-shadow: none; }}\n\
                 .kb-redmond .kb-tabstrip tabbar tab {{ min-height: 30px; margin-top: 6px; border-radius: 8px 8px 0 0; }}\n\
                 .kb-redmond .kb-tabstrip tabbar tab:selected {{ box-shadow: none; }}\n\
                 .kb-redmond .kb-toolbar {{ min-height: 34px; padding: 4px 6px; border-bottom: 1px solid {line}; }}\n\
                 .kb-redmond .kb-urlbox {{ border-radius: 16px; min-height: 32px; padding: 0 6px 0 12px; }}\n\
                 .kb-redmond .kb-urlbox.focused {{ box-shadow: inset 0 0 0 2px {a}; }}\n",
                strip = p.tabstrip,
                hover = p.hover,
                line = p.line,
                a = p.accent
            ));
        }
        Layout::Helsinki => {
            c.push_str(&format!(
                ".kb-helsinki headerbar.kb-header {{ background: {tb}; min-height: 46px; box-shadow: inset 0 -1px {line}; }}\n\
                 .kb-helsinki headerbar.kb-header button.flat, .kb-helsinki headerbar.kb-header button {{ min-width: 34px; min-height: 34px; border-radius: 6px; }}\n\
                 .kb-helsinki .kb-urlbox {{ min-height: 34px; border-radius: 6px; }}\n\
                 .kb-helsinki .kb-tabstrip {{ background: {tb}; border-bottom: 1px solid {line}; padding: 3px 6px; }}\n\
                 .kb-helsinki .kb-tabstrip tabbar tab {{ min-height: 30px; border-radius: 6px; }}\n",
                tb = p.toolbar,
                line = p.line
            ));
        }
    }
    c
}

pub fn page_css(p: &Palette) -> String {
    format!(
        ":root {{ color-scheme: {cs}; --accent: {a}; --accent-fg: {af}; --bg: {w}; --text: {t}; --sub: {sub}; --card: {card}; --card-hover: {ch}; --line: {line}; --field: {field}; --radius: {r}px; --cr: {cr}px; }}\n\
         html, body {{ margin: 0; background: var(--bg); color: var(--text); font: {fs}px/1.45 \"{f}\", \"Inter\", \"Noto Sans\", system-ui, sans-serif; }}\n\
         a {{ color: {at}; text-decoration: none; }}\n\
         a:hover {{ text-decoration: underline; }}\n\
         .wrap {{ max-width: 920px; margin: 0 auto; padding: 32px 24px 48px; }}\n\
         h1 {{ font-size: 22px; font-weight: 650; margin: 0 0 18px; letter-spacing: -0.01em; }}\n\
         h2 {{ font-size: 13px; font-weight: 600; color: var(--sub); text-transform: none; margin: 24px 0 8px; }}\n\
         input[type=search], input[type=text] {{ font: inherit; color: var(--text); background: var(--field); border: none; border-radius: var(--cr); padding: 7px 10px; width: 100%; box-sizing: border-box; outline: none; }}\n\
         input:focus {{ box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 45%, transparent); }}\n\
         button {{ font: inherit; color: var(--text); background: var(--card); border: 1px solid var(--line); border-radius: var(--cr); padding: 5px 12px; cursor: default; }}\n\
         button:hover {{ background: var(--card-hover); }}\n\
         button.primary {{ background: var(--accent); color: var(--accent-fg); border-color: transparent; }}\n\
         .list {{ background: var(--card); border-radius: var(--radius); overflow: hidden; }}\n\
         .row {{ display: flex; align-items: center; gap: 10px; padding: 8px 12px; border-top: 1px solid var(--line); min-height: 22px; }}\n\
         .row:first-child {{ border-top: none; }}\n\
         .row:hover {{ background: var(--card-hover); }}\n\
         .row .t {{ flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}\n\
         .row .u {{ color: var(--sub); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 45%; }}\n\
         .row .time {{ color: var(--sub); font-size: 12px; width: 52px; flex: none; font-variant-numeric: tabular-nums; }}\n\
         .row .x {{ border: none; background: transparent; color: var(--sub); padding: 2px 6px; visibility: hidden; }}\n\
         .row:hover .x {{ visibility: visible; }}\n\
         .fav {{ width: 16px; height: 16px; border-radius: 4px; flex: none; background: color-mix(in srgb, var(--accent) 18%, transparent); color: var(--accent); font-size: 10px; font-weight: 700; display: grid; place-items: center; text-transform: uppercase; }}\n\
         .empty {{ color: var(--sub); padding: 40px 0; text-align: center; }}\n\
         .bar {{ display: flex; gap: 8px; align-items: center; margin-bottom: 16px; flex-wrap: wrap; }}\n\
         .bar input[type=search], .bar input[type=text] {{ flex: 1; min-width: 180px; }}\n\
         @media (max-width: 640px), (pointer: coarse) {{\n\
           .wrap {{ padding: 18px 14px 36px; }}\n\
           input[type=search], input[type=text], button {{ min-height: 44px; padding: 10px 14px; font-size: 15px; }}\n\
           .row {{ min-height: 44px; padding: 10px 12px; gap: 10px; }}\n\
           .row .u {{ display: none; }}\n\
           .row .x {{ visibility: visible; min-width: 36px; min-height: 36px; display: inline-grid; place-items: center; }}\n\
           .fav {{ width: 22px; height: 22px; font-size: 12px; border-radius: 6px; }}\n\
         }}\n",
        cs = if p.dark { "dark" } else { "light" },
        a = p.accent,
        af = p.accent_fg,
        at = p.accent_text,
        w = p.window,
        t = p.text,
        sub = p.sub,
        card = p.card,
        ch = p.card_hover,
        line = p.line,
        field = p.field,
        r = p.radius,
        cr = p.control_radius,
        f = p.font,
        fs = p.font_size,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kwick_config() {
        let l = Look::parse("windows\n", Some("light\n"), Some(r##"{"light":{"accent":"#FF2D55"},"dark":{"accent":"bad"}}"##));
        assert_eq!(l.layout, Layout::Redmond);
        assert_eq!(l.dark, Some(false));
        assert_eq!(l.accent_light.as_deref(), Some("#ff2d55"));
        assert_eq!(l.accent_dark, None);
        assert_eq!(Look::parse("", None, None).layout, Layout::Cupertino);
        assert_eq!(Look::parse("linux", Some("auto"), Some("{")).dark, None);
    }

    #[test]
    fn palette_follows_layout_and_accent() {
        let l = Look::parse("macos", Some("dark"), Some(r##"{"dark":{"accent":"#30d158"}}"##));
        let p = palette(&l, false);
        assert!(p.dark);
        assert_eq!(p.accent, "#30d158");
        assert_eq!(p.font, "Inter");
        let r = palette(&Look::parse("windows", None, None), true);
        assert_eq!(r.accent, "#60cdff");
        assert_eq!(r.accent_fg, "#000000");
        let h = palette(&Look::parse("linux", Some("light"), None), true);
        assert_eq!(h.accent, "#3584e4");
        assert!(gtk_css(&h).contains(".kb-helsinki"));
        assert!(gtk_css(&h).contains(".kb-touch .kb-urlbox"));
        assert!(page_css(&h).contains("color-scheme: light"));
        assert!(page_css(&h).contains("@media (max-width: 640px)"));
    }
}
