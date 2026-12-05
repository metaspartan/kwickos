(() => {
  const textLen = (el) => (el.innerText || "").replace(/\s+/g, " ").trim().length;
  const score = (el) => {
    let s = 0;
    for (const p of el.querySelectorAll("p")) {
      const n = textLen(p);
      if (n > 40) s += n;
    }
    const links = Array.from(el.querySelectorAll("a")).reduce((a, x) => a + textLen(x), 0);
    const all = textLen(el) || 1;
    return s * (1 - Math.min(0.9, links / all));
  };
  const candidates = () => {
    const direct = Array.from(document.querySelectorAll("article, [itemprop=articleBody], main, [role=main], .post-content, .entry-content, .article-body, #content"));
    const blocks = Array.from(document.querySelectorAll("div, section"));
    return direct.concat(blocks);
  };
  const find = () => {
    let best = null;
    let bestScore = 0;
    for (const c of candidates()) {
      const s = score(c) * (c.tagName === "ARTICLE" || c.getAttribute("itemprop") === "articleBody" ? 1.25 : 1);
      if (s > bestScore * 1.05) { best = c; bestScore = s; }
    }
    return bestScore > 900 ? best : null;
  };
  if (globalThis.__kbReaderProbe) return find() !== null;
  const art = find();
  if (!art) return false;
  const keep = new Set(["P", "H1", "H2", "H3", "H4", "H5", "H6", "UL", "OL", "LI", "BLOCKQUOTE", "PRE", "CODE", "EM", "STRONG", "B", "I", "A", "IMG", "FIGURE", "FIGCAPTION", "PICTURE", "SOURCE", "TABLE", "THEAD", "TBODY", "TFOOT", "TR", "TD", "TH", "CAPTION", "BR", "HR", "SUP", "SUB", "DL", "DT", "DD", "SPAN", "DIV", "SECTION", "MARK", "SMALL", "ABBR", "TIME", "Q", "KBD", "SAMP", "VAR", "S", "DEL", "INS", "U"]);
  const drop = "script,style,noscript,iframe,form,button,input,select,textarea,nav,aside,footer,header:not(:first-child),svg,canvas,video,audio,object,embed,[role=complementary],[role=navigation],[aria-hidden=true],.ad,.ads,.advert,.share,.social,.related,.newsletter,.comments,#comments";
  const clone = art.cloneNode(true);
  clone.querySelectorAll(drop).forEach((n) => n.remove());
  const walk = (el) => {
    for (const c of Array.from(el.children)) {
      if (!keep.has(c.tagName)) { c.remove(); continue; }
      const lazySrc = c.tagName === "IMG" ? (c.getAttribute("data-src") || c.getAttribute("data-lazy-src") || c.getAttribute("data-original")) : null;
      const lazySrcset = (c.tagName === "IMG" || c.tagName === "SOURCE") ? (c.getAttribute("data-srcset") || c.getAttribute("data-lazy-srcset")) : null;
      for (const at of Array.from(c.attributes)) {
        const n = at.name.toLowerCase();
        if (c.tagName === "A" && n === "href") continue;
        if ((c.tagName === "IMG" || c.tagName === "SOURCE") && (n === "src" || n === "srcset" || n === "alt")) continue;
        if ((c.tagName === "TD" || c.tagName === "TH") && (n === "colspan" || n === "rowspan")) continue;
        c.removeAttribute(at.name);
      }
      if (c.tagName === "IMG") {
        if (!c.getAttribute("src") && lazySrc) c.setAttribute("src", lazySrc);
        if (!c.getAttribute("srcset") && lazySrcset) c.setAttribute("srcset", lazySrcset);
        c.setAttribute("loading", "lazy");
      }
      if (c.tagName === "SOURCE" && !c.getAttribute("srcset") && lazySrcset) {
        c.setAttribute("srcset", lazySrcset);
      }
      if (c.tagName === "A") {
        const h = c.getAttribute("href") || "";
        if (/^\s*javascript:/i.test(h)) c.removeAttribute("href");
      }
      walk(c);
    }
  };
  walk(clone);
  for (const tbl of Array.from(clone.querySelectorAll("table"))) {
    if (tbl.parentElement && tbl.parentElement.classList.contains("kb-table-wrap")) continue;
    const tw = document.createElement("div");
    tw.className = "kb-table-wrap";
    tbl.parentNode.insertBefore(tw, tbl);
    tw.appendChild(tbl);
  }
  const title = (document.querySelector("meta[property='og:title']") || {}).content || (art.querySelector("h1") || {}).innerText || document.title;
  const byline = (document.querySelector("meta[name=author]") || {}).content || "";
  const site = (document.querySelector("meta[property='og:site_name']") || {}).content || location.hostname.replace(/^www\./, "");
  const firstH1 = clone.querySelector("h1");
  if (firstH1 && firstH1.innerText.trim() === (title || "").trim()) firstH1.remove();
  const words = (clone.innerText || clone.textContent || "").trim().split(/\s+/).filter(Boolean).length;
  const minutes = Math.max(1, Math.round(words / 230));
  const PREFS_KEY = "kb_reader_prefs_v1";
  const SIZES = [15, 17, 19, 21, 23, 25, 28];
  const defaultDark = typeof globalThis.__kbReaderDark === "boolean"
    ? globalThis.__kbReaderDark
    : matchMedia("(prefers-color-scheme: dark)").matches;
  const readPrefs = () => {
    const def = { size: 19, font: "serif", theme: defaultDark ? "dark" : "light" };
    let raw = null;
    try { raw = localStorage.getItem(PREFS_KEY); } catch (_) {}
    if (!raw) {
      try { raw = sessionStorage.getItem(PREFS_KEY); } catch (_) {}
    }
    if (!raw && globalThis.__kbReaderPrefs) return Object.assign(def, globalThis.__kbReaderPrefs);
    if (!raw) return def;
    try {
      const p = JSON.parse(raw);
      if (SIZES.includes(p.size)) def.size = p.size;
      if (p.font === "serif" || p.font === "sans") def.font = p.font;
      if (p.theme === "light" || p.theme === "sepia" || p.theme === "dark") def.theme = p.theme;
    } catch (_) {}
    return def;
  };
  const writePrefs = (p) => {
    globalThis.__kbReaderPrefs = Object.assign({}, p);
    const s = JSON.stringify(p);
    try { localStorage.setItem(PREFS_KEY, s); } catch (_) {}
    try { sessionStorage.setItem(PREFS_KEY, s); } catch (_) {}
  };
  const prefs = readPrefs();
  const css = `
    :root {
      --kb-size: ${prefs.size}px;
      --kb-ui-font: "Inter", "Noto Sans", system-ui, sans-serif;
      --kb-mono-font: "JetBrains Mono", "Liberation Mono", ui-monospace, monospace;
      --kb-body-font: "Noto Serif", "Charis SIL", Georgia, "Times New Roman", serif;
    }
    html[data-kb-font="sans"] { --kb-body-font: "Inter", "Noto Sans", system-ui, sans-serif; }
    html[data-kb-font="serif"] { --kb-body-font: "Noto Serif", "Charis SIL", Georgia, "Times New Roman", serif; }
    html[data-kb-theme="light"] {
      color-scheme: light;
      --kb-bg: #fbfaf7;
      --kb-fg: #1d1d1f;
      --kb-sub: #636368;
      --kb-accent: #0a5bd3;
      --kb-surface: #f2f0ea;
      --kb-code: #eeece5;
      --kb-line: rgba(29,29,31,0.11);
      --kb-bar: rgba(251,250,247,0.88);
      --kb-bar-active: #ffffff;
      --kb-bar-hover: rgba(29,29,31,0.06);
      --kb-bar-shadow: 0 4px 18px rgba(0,0,0,0.08), 0 1px 2px rgba(0,0,0,0.04);
    }
    html[data-kb-theme="sepia"] {
      color-scheme: light;
      --kb-bg: #f4ecd8;
      --kb-fg: #3b2f1e;
      --kb-sub: #76634a;
      --kb-accent: #8f470e;
      --kb-surface: #ebe0c6;
      --kb-code: #e6dabf;
      --kb-line: rgba(59,47,30,0.14);
      --kb-bar: rgba(244,236,216,0.90);
      --kb-bar-active: #fbf5e6;
      --kb-bar-hover: rgba(59,47,30,0.07);
      --kb-bar-shadow: 0 4px 18px rgba(59,47,30,0.10), 0 1px 2px rgba(59,47,30,0.05);
    }
    html[data-kb-theme="dark"] {
      color-scheme: dark;
      --kb-bg: #1a1a1d;
      --kb-fg: #e6e6e8;
      --kb-sub: #98989f;
      --kb-accent: #64a8ff;
      --kb-surface: #252529;
      --kb-code: #27272c;
      --kb-line: rgba(255,255,255,0.12);
      --kb-bar: rgba(34,34,38,0.88);
      --kb-bar-active: #36363c;
      --kb-bar-hover: rgba(255,255,255,0.08);
      --kb-bar-shadow: 0 6px 22px rgba(0,0,0,0.38), 0 1px 2px rgba(0,0,0,0.22);
    }
    *, *::before, *::after { box-sizing: border-box; }
    html { background: var(--kb-bg); -webkit-text-size-adjust: 100%; }
    body {
      margin: 0;
      background: var(--kb-bg);
      color: var(--kb-fg);
      font-family: var(--kb-body-font);
      font-size: var(--kb-size);
      line-height: 1.65;
      -webkit-font-smoothing: antialiased;
      transition: background-color 0.16s ease, color 0.16s ease;
    }
    .kb-reader {
      width: 100%;
      max-width: 680px;
      margin: 0 auto;
      padding: 36px 28px 96px;
    }
    .kb-bar-wrap {
      position: sticky;
      top: 10px;
      z-index: 20;
      display: flex;
      justify-content: center;
      margin-bottom: 28px;
      pointer-events: none;
    }
    .kb-bar {
      pointer-events: auto;
      display: inline-flex;
      align-items: center;
      gap: 3px;
      max-width: 100%;
      padding: 4px 5px;
      border-radius: 999px;
      background: var(--kb-bar);
      border: 1px solid var(--kb-line);
      box-shadow: var(--kb-bar-shadow);
      -webkit-backdrop-filter: blur(14px);
      backdrop-filter: blur(14px);
      font-family: var(--kb-ui-font);
      overflow-x: auto;
      scrollbar-width: none;
    }
    .kb-bar::-webkit-scrollbar { display: none; }
    .kb-sep {
      width: 1px;
      height: 18px;
      background: var(--kb-line);
      margin: 0 3px;
      flex: none;
    }
    .kb-btn {
      appearance: none;
      border: none;
      background: transparent;
      color: var(--kb-sub);
      font: 500 13px/1 var(--kb-ui-font);
      min-height: 32px;
      padding: 0 10px;
      border-radius: 999px;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 5px;
      white-space: nowrap;
      flex: none;
      cursor: pointer;
    }
    .kb-btn:hover:not(:disabled) { background: var(--kb-bar-hover); color: var(--kb-fg); }
    .kb-btn:disabled { opacity: 0.35; cursor: default; }
    .kb-btn.active {
      background: var(--kb-bar-active);
      color: var(--kb-fg);
      font-weight: 600;
      box-shadow: inset 0 0 0 1px var(--kb-line), 0 1px 3px rgba(0,0,0,0.10);
    }
    .kb-dot {
      width: 8px;
      height: 8px;
      border-radius: 50%;
      border: 1px solid rgba(128,128,128,0.35);
      flex: none;
    }
    .kb-dot-light { background: #fbfaf7; }
    .kb-dot-sepia { background: #ead9b7; }
    .kb-dot-dark { background: #222226; }
    .kb-header {
      margin-bottom: 28px;
      padding-bottom: 20px;
      border-bottom: 1px solid var(--kb-line);
    }
    .kb-site {
      font: 600 12px/1.4 var(--kb-ui-font);
      color: var(--kb-accent);
      text-transform: uppercase;
      letter-spacing: 0.06em;
    }
    h1.kb-title {
      font: 700 34px/1.2 var(--kb-ui-font);
      margin: 8px 0 10px;
      letter-spacing: -0.02em;
      color: var(--kb-fg);
      overflow-wrap: break-word;
    }
    .kb-meta {
      font: 13.5px/1.4 var(--kb-ui-font);
      color: var(--kb-sub);
    }
    .kb-article {
      overflow-wrap: break-word;
      word-break: break-word;
    }
    .kb-article p { margin: 0 0 1.15em; }
    .kb-article h2, .kb-article h3, .kb-article h4 {
      font-family: var(--kb-ui-font);
      line-height: 1.3;
      margin: 1.6em 0 0.6em;
      letter-spacing: -0.01em;
    }
    .kb-article h2 { font-size: 1.35em; }
    .kb-article h3 { font-size: 1.15em; }
    .kb-article a {
      color: var(--kb-accent);
      text-decoration: underline;
      text-decoration-thickness: 1px;
      text-underline-offset: 2px;
    }
    .kb-article img, .kb-article picture, .kb-article figure {
      max-width: 100%;
      height: auto;
    }
    .kb-article img {
      display: block;
      margin: 20px auto;
      border-radius: 10px;
    }
    .kb-article figure { margin: 24px 0; }
    .kb-article figcaption {
      font: 13.5px/1.45 var(--kb-ui-font);
      color: var(--kb-sub);
      margin-top: 8px;
      text-align: center;
    }
    .kb-article ul, .kb-article ol {
      padding-left: 1.4em;
      margin: 0 0 1.15em;
    }
    .kb-article li { margin-bottom: 0.4em; }
    .kb-article blockquote {
      margin: 22px 0;
      padding: 12px 18px;
      border-left: 3.5px solid var(--kb-accent);
      background: var(--kb-surface);
      border-radius: 0 10px 10px 0;
      color: var(--kb-sub);
    }
    .kb-article blockquote p:last-child { margin-bottom: 0; }
    .kb-article code, .kb-article pre, .kb-article kbd, .kb-article samp {
      font-family: var(--kb-mono-font);
    }
    .kb-article code {
      font-size: 0.85em;
      padding: 0.14em 0.38em;
      border-radius: 5px;
      background: var(--kb-code);
    }
    .kb-article pre {
      overflow-x: auto;
      -webkit-overflow-scrolling: touch;
      max-width: 100%;
      padding: 15px 16px;
      margin: 22px 0;
      border-radius: 10px;
      background: var(--kb-code);
      border: 1px solid var(--kb-line);
      font-size: 0.82em;
      line-height: 1.55;
    }
    .kb-article pre code {
      background: transparent;
      padding: 0;
      font-size: inherit;
    }
    .kb-table-wrap {
      width: 100%;
      max-width: 100%;
      overflow-x: auto;
      -webkit-overflow-scrolling: touch;
      margin: 22px 0;
      border-radius: 10px;
      border: 1px solid var(--kb-line);
    }
    .kb-table-wrap table {
      width: 100%;
      border-collapse: collapse;
      font-family: var(--kb-ui-font);
      font-size: 0.82em;
      line-height: 1.45;
    }
    .kb-table-wrap th, .kb-table-wrap td {
      padding: 9px 12px;
      text-align: left;
      border-bottom: 1px solid var(--kb-line);
      vertical-align: top;
    }
    .kb-table-wrap th {
      background: var(--kb-surface);
      font-weight: 600;
      white-space: nowrap;
    }
    .kb-table-wrap tr:last-child td { border-bottom: none; }
    .kb-article hr {
      border: none;
      border-top: 1px solid var(--kb-line);
      margin: 28px 0;
    }
    @media (max-width: 640px) {
      .kb-reader { padding: 20px 18px 72px; }
      .kb-bar-wrap { top: 8px; margin-bottom: 20px; }
      .kb-bar { padding: 3px 4px; gap: 2px; }
      .kb-sep { margin: 0 2px; height: 16px; }
      .kb-btn { min-height: 32px; padding: 0 7px; font-size: 12px; gap: 4px; }
      .kb-dot { width: 7px; height: 7px; }
      .kb-header { margin-bottom: 22px; padding-bottom: 16px; }
      h1.kb-title { font-size: 26px; }
      .kb-article pre { padding: 12px 13px; }
      .kb-article blockquote { padding: 10px 14px; }
    }
    @media (max-width: 420px) {
      .kb-bar { padding: 3px; gap: 1px; }
      .kb-sep { margin: 0 1.5px; }
      .kb-btn { padding: 0 6px; font-size: 11.5px; gap: 3px; }
    }
  `;
  const doc = document.implementation.createHTMLDocument(title);
  doc.documentElement.dataset.kbTheme = prefs.theme;
  doc.documentElement.dataset.kbFont = prefs.font;
  const meta = doc.createElement("meta");
  meta.name = "viewport";
  meta.content = "width=device-width, initial-scale=1";
  doc.head.appendChild(meta);
  const style = doc.createElement("style");
  style.textContent = css;
  doc.head.appendChild(style);
  const wrap = doc.createElement("main");
  wrap.className = "kb-reader";
  const barWrap = doc.createElement("div");
  barWrap.className = "kb-bar-wrap";
  const bar = doc.createElement("div");
  bar.className = "kb-bar";
  bar.setAttribute("role", "toolbar");
  bar.setAttribute("aria-label", "Reader settings");
  const mkBtn = (label, attrs) => {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = "kb-btn";
    for (const [k, v] of Object.entries(attrs)) b.setAttribute(k, v);
    b.textContent = label;
    return b;
  };
  const mkSep = () => {
    const sp = doc.createElement("span");
    sp.className = "kb-sep";
    sp.setAttribute("aria-hidden", "true");
    return sp;
  };
  bar.appendChild(mkBtn("A-", { "data-kb-act": "smaller", "aria-label": "Decrease text size" }));
  bar.appendChild(mkBtn("A+", { "data-kb-act": "larger", "aria-label": "Increase text size" }));
  bar.appendChild(mkSep());
  bar.appendChild(mkBtn("Serif", { "data-kb-font": "serif" }));
  bar.appendChild(mkBtn("Sans", { "data-kb-font": "sans" }));
  bar.appendChild(mkSep());
  for (const [id, label] of [["light", "Light"], ["sepia", "Sepia"], ["dark", "Dark"]]) {
    const b = doc.createElement("button");
    b.type = "button";
    b.className = "kb-btn kb-theme-btn";
    b.setAttribute("data-kb-theme", id);
    const dot = doc.createElement("span");
    dot.className = "kb-dot kb-dot-" + id;
    dot.setAttribute("aria-hidden", "true");
    b.appendChild(dot);
    b.appendChild(doc.createTextNode(label));
    bar.appendChild(b);
  }
  barWrap.appendChild(bar);
  wrap.appendChild(barWrap);
  const header = doc.createElement("header");
  header.className = "kb-header";
  const s = doc.createElement("div"); s.className = "kb-site"; s.textContent = site; header.appendChild(s);
  const h = doc.createElement("h1"); h.className = "kb-title"; h.textContent = title; header.appendChild(h);
  const m = doc.createElement("div"); m.className = "kb-meta"; m.textContent = (byline ? byline + " \u00b7 " : "") + minutes + " min read"; header.appendChild(m);
  wrap.appendChild(header);
  const bodyWrap = doc.createElement("article");
  bodyWrap.className = "kb-article";
  bodyWrap.appendChild(doc.importNode(clone, true));
  wrap.appendChild(bodyWrap);
  doc.body.appendChild(wrap);
  document.documentElement.replaceWith(document.importNode(doc.documentElement, true));
  const applyPrefs = () => {
    const root = document.documentElement;
    root.dataset.kbTheme = prefs.theme;
    root.dataset.kbFont = prefs.font;
    root.style.setProperty("--kb-size", prefs.size + "px");
    const idx = SIZES.indexOf(prefs.size);
    const dec = document.querySelector("[data-kb-act='smaller']");
    const inc = document.querySelector("[data-kb-act='larger']");
    if (dec) dec.disabled = idx <= 0;
    if (inc) inc.disabled = idx >= SIZES.length - 1;
    document.querySelectorAll("[data-kb-font]").forEach((el) => {
      const on = el.getAttribute("data-kb-font") === prefs.font;
      el.classList.toggle("active", on);
      el.setAttribute("aria-pressed", on ? "true" : "false");
    });
    document.querySelectorAll("[data-kb-theme]").forEach((el) => {
      const on = el.getAttribute("data-kb-theme") === prefs.theme;
      el.classList.toggle("active", on);
      el.setAttribute("aria-pressed", on ? "true" : "false");
    });
  };
  const liveBar = document.querySelector(".kb-bar");
  if (liveBar) {
    liveBar.addEventListener("click", (ev) => {
      const btn = ev.target && ev.target.closest ? ev.target.closest("button") : null;
      if (!btn) return;
      const act = btn.getAttribute("data-kb-act");
      const font = btn.getAttribute("data-kb-font");
      const theme = btn.getAttribute("data-kb-theme");
      if (act === "smaller") {
        const i = SIZES.indexOf(prefs.size);
        if (i > 0) prefs.size = SIZES[i - 1];
      } else if (act === "larger") {
        const i = SIZES.indexOf(prefs.size);
        if (i >= 0 && i < SIZES.length - 1) prefs.size = SIZES[i + 1];
      } else if (font === "serif" || font === "sans") {
        prefs.font = font;
      } else if (theme === "light" || theme === "sepia" || theme === "dark") {
        prefs.theme = theme;
      } else {
        return;
      }
      writePrefs(prefs);
      applyPrefs();
    });
  }
  applyPrefs();
  scrollTo(0, 0);
  return true;
})()
