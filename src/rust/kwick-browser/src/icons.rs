const ICONS: &[(&str, &str)] = &[
    ("back", r#"<path d="M10.3 2.3 4.6 8l5.7 5.7 1.4-1.4L7.4 8l4.3-4.3z"/>"#),
    ("forward", r#"<path d="M5.7 2.3 11.4 8l-5.7 5.7-1.4-1.4L8.6 8 4.3 3.7z"/>"#),
    ("reload", r#"<path d="M8 1.5a6.5 6.5 0 1 0 6.3 8.1h-1.7A4.9 4.9 0 1 1 8 3.1a4.9 4.9 0 0 1 3.5 1.5L9.6 6.5H15v-5.4l-2.3 2.3A6.5 6.5 0 0 0 8 1.5z"/>"#),
    ("stop", r#"<path d="M3.8 2.4 2.4 3.8 6.6 8l-4.2 4.2 1.4 1.4L8 9.4l4.2 4.2 1.4-1.4L9.4 8l4.2-4.2-1.4-1.4L8 6.6z"/>"#),
    ("close", r#"<path d="M4.5 3.4 3.4 4.5 6.9 8l-3.5 3.5 1.1 1.1L8 9.1l3.5 3.5 1.1-1.1L9.1 8l3.5-3.5-1.1-1.1L8 6.9z"/>"#),
    ("lock", r#"<path d="M8 1.4A3.6 3.6 0 0 0 4.4 5v2h1.5V5a2.1 2.1 0 0 1 4.2 0v2h1.5V5A3.6 3.6 0 0 0 8 1.4z"/><rect x="3" y="7" width="10" height="7.6" rx="1.8"/>"#),
    ("insecure", r#"<path d="M7.1 1.2 0.6 13.5c-.4.7.1 1.5.9 1.5h13c.8 0 1.3-.8.9-1.5L8.9 1.2a1 1 0 0 0-1.8 0zM7.2 5.5h1.6l-.2 4.8H7.4zM8 11.3a1 1 0 1 1 0 2 1 1 0 0 1 0-2z" fill-rule="evenodd"/>"#),
    ("search", r#"<path fill-rule="evenodd" d="M6.6 1.2a5.4 5.4 0 1 0 3.2 9.8l3.6 3.6 1.3-1.3-3.6-3.6A5.4 5.4 0 0 0 6.6 1.2zm0 1.7a3.7 3.7 0 1 1 0 7.4 3.7 3.7 0 0 1 0-7.4z"/>"#),
    ("star", r#"<path fill-rule="evenodd" d="M8 1.2 10 5.7l4.9.5-3.7 3.3 1.1 4.8L8 11.8l-4.3 2.5 1.1-4.8L1.1 6.2 6 5.7zm0 3.2L6.9 6.9l-2.7.3 2 1.8-.6 2.6L8 10.2l2.4 1.4-.6-2.6 2-1.8-2.7-.3z"/>"#),
    ("star-filled", r#"<path d="M8 1.2 10 5.7l4.9.5-3.7 3.3 1.1 4.8L8 11.8l-4.3 2.5 1.1-4.8L1.1 6.2 6 5.7z"/>"#),
    ("download", r#"<path d="M7.2 1.5h1.6v7.3l2.6-2.6 1.1 1.1L8 11.8 3.5 7.3l1.1-1.1 2.6 2.6z"/><rect x="2" y="13" width="12" height="1.6" rx=".8"/>"#),
    ("menu", r#"<rect x="2" y="3.2" width="12" height="1.6" rx=".8"/><rect x="2" y="7.2" width="12" height="1.6" rx=".8"/><rect x="2" y="11.2" width="12" height="1.6" rx=".8"/>"#),
    ("new-tab", r#"<path d="M7.2 2h1.6v5.2H14v1.6H8.8V14H7.2V8.8H2V7.2h5.2z"/>"#),
    ("reader", r#"<rect x="2" y="2.6" width="12" height="1.5" rx=".75"/><rect x="2" y="5.8" width="12" height="1.5" rx=".75"/><rect x="2" y="9" width="12" height="1.5" rx=".75"/><rect x="2" y="12.2" width="7.5" height="1.5" rx=".75"/>"#),
    ("key", r#"<path fill-rule="evenodd" d="M5 4.3a3.7 3.7 0 1 0 3.5 4.5H11v2h1.6v-2h.8v2.6H15V7.2H8.5A3.7 3.7 0 0 0 5 4.3zm0 1.6a2.1 2.1 0 1 1 0 4.2 2.1 2.1 0 0 1 0-4.2z"/>"#),
    ("agent", r#"<path d="M3 1.2v12.6l3.3-3.1 2.1 4.4 1.9-.9-2.1-4.3h4.6z"/>"#),
    ("up", r#"<path d="M8 4.6 2.3 10.3l1.4 1.4L8 7.4l4.3 4.3 1.4-1.4z"/>"#),
    ("down", r#"<path d="M8 11.4 2.3 5.7l1.4-1.4L8 8.6l4.3-4.3 1.4 1.4z"/>"#),
    ("globe", r#"<path fill-rule="evenodd" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm-.8 1.7C6.1 4.1 5.5 5.6 5.4 7.2H2.7a5.4 5.4 0 0 1 4.5-4.5zm1.6 0a5.4 5.4 0 0 1 4.5 4.5h-2.7c-.1-1.6-.7-3.1-1.8-4.5zM8 3.3c.9 1.1 1.4 2.5 1.5 3.9h-3c.1-1.4.6-2.8 1.5-3.9zM2.7 8.8h2.7c.1 1.6.7 3.1 1.8 4.5a5.4 5.4 0 0 1-4.5-4.5zm3.8 0h3c-.1 1.4-.6 2.8-1.5 3.9-.9-1.1-1.4-2.5-1.5-3.9zm4.1 0h2.7a5.4 5.4 0 0 1-4.5 4.5c1.1-1.4 1.7-2.9 1.8-4.5z"/>"#),
    ("history", r#"<path fill-rule="evenodd" d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm0 1.6a5.4 5.4 0 1 1 0 10.8A5.4 5.4 0 0 1 8 2.6zM7.2 4v4.5l3.2 2 .8-1.3-2.4-1.5V4z"/>"#),
    ("folder", r#"<path d="M1 3.6A1.6 1.6 0 0 1 2.6 2h3.8l1.6 1.6h5.4A1.6 1.6 0 0 1 15 5.2v7.2a1.6 1.6 0 0 1-1.6 1.6H2.6A1.6 1.6 0 0 1 1 12.4z"/>"#),
    ("open", r#"<path d="M9 1.5h5.5V7l-2-2-3.7 3.7-1.5-1.5L11 3.5z"/><path d="M2 3.5h5v1.6H3.6v7.3h7.3V10h1.6v4H2z"/>"#),
    ("audio", r#"<path d="M1 5.6h3l4-3.4v11.6l-4-3.4H1z"/><path d="M10 4.6a4.2 4.2 0 0 1 0 6.8V9.5a2.4 2.4 0 0 0 0-3z"/><path d="M11.4 2.2a6.6 6.6 0 0 1 0 11.6v-1.9a4.9 4.9 0 0 0 0-7.8z"/>"#),
    ("muted", r#"<path d="M1 5.6h3l4-3.4v11.6l-4-3.4H1z"/><path d="M10.2 5.7l1.1-1.1 1.7 1.7 1.7-1.7 1.1 1.1-1.7 1.7 1.7 1.7-1.1 1.1-1.7-1.7-1.7 1.7-1.1-1.1 1.7-1.7z"/>"#),
    ("trash", r#"<path d="M6 1h4v1.5h4V4H2V2.5h4z"/><path d="M3.2 5h9.6l-.7 9.2a1 1 0 0 1-1 .8H4.9a1 1 0 0 1-1-.8z"/>"#),
    ("page", r#"<path fill-rule="evenodd" d="M3.5 1h6l3.5 3.5V14a1 1 0 0 1-1 1h-8.5a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1zm.6 1.6v10.8h7.3V5.4H8.8V2.6z"/>"#),
    ("sliders", r#"<rect x="1" y="3.2" width="14" height="1.5" rx=".75"/><rect x="1" y="7.25" width="14" height="1.5" rx=".75"/><rect x="1" y="11.3" width="14" height="1.5" rx=".75"/><circle cx="5" cy="4" r="2"/><circle cx="11" cy="8" r="2"/><circle cx="6.5" cy="12" r="2"/>"#),
    ("shield", r#"<path d="M8 1 2 3.4v4.4c0 3.3 2.5 6.3 6 7.2 3.5-.9 6-3.9 6-7.2V3.4z"/>"#),
    ("gauge", r#"<path d="M8 2.6A7 7 0 0 0 1.9 13l1.4-.8A5.4 5.4 0 1 1 13.4 10c0 .8-.2 1.5-.5 2.2l1.4.8A7 7 0 0 0 8 2.6z"/><path d="M11.3 5.6 8.9 10.2a1.3 1.3 0 1 1-1.2-.8z"/>"#),
    ("tabs", r#"<path fill-rule="evenodd" d="M2.5 2h11A1.5 1.5 0 0 1 15 3.5v9a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 1 12.5v-9A1.5 1.5 0 0 1 2.5 2zm.1 4.4v6h10.8v-6zm0-2.8v1.6h4V3.6z"/>"#),
];

pub fn install() -> Option<std::path::PathBuf> {
    let base = crate::paths::cache_dir().join("icons");
    let dir = base.join("hicolor").join("scalable").join("actions");
    std::fs::create_dir_all(&dir).ok()?;
    for (name, body) in ICONS {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" viewBox=\"0 0 16 16\"><g fill=\"#2e3436\">{body}</g></svg>\n");
        let p = dir.join(format!("kb-{name}-symbolic.svg"));
        if std::fs::read_to_string(&p).map(|c| c != svg).unwrap_or(true) {
            let _ = std::fs::write(&p, svg);
        }
    }
    Some(base)
}

#[cfg(test)]
mod tests {
    #[test]
    fn icons_are_fill_only_and_unique() {
        let mut names = std::collections::HashSet::new();
        for (n, body) in super::ICONS {
            assert!(names.insert(*n), "duplicate {n}");
            assert!(!body.contains("stroke"), "{n} uses strokes, which symbolic recoloring ignores");
        }
    }
}
