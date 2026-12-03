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
  const keep = new Set(["P", "H1", "H2", "H3", "H4", "H5", "H6", "UL", "OL", "LI", "BLOCKQUOTE", "PRE", "CODE", "EM", "STRONG", "B", "I", "A", "IMG", "FIGURE", "FIGCAPTION", "PICTURE", "SOURCE", "TABLE", "THEAD", "TBODY", "TR", "TD", "TH", "BR", "HR", "SUP", "SUB", "DL", "DT", "DD", "SPAN", "DIV", "SECTION", "MARK", "SMALL", "ABBR", "TIME", "Q", "KBD", "SAMP", "VAR", "S", "DEL", "INS", "U"]);
  const drop = "script,style,noscript,iframe,form,button,input,select,textarea,nav,aside,footer,header:not(:first-child),svg,canvas,video,audio,object,embed,[role=complementary],[role=navigation],[aria-hidden=true],.ad,.ads,.advert,.share,.social,.related,.newsletter,.comments,#comments";
  const clone = art.cloneNode(true);
  clone.querySelectorAll(drop).forEach((n) => n.remove());
  const walk = (el) => {
    for (const c of Array.from(el.children)) {
      if (!keep.has(c.tagName)) { c.remove(); continue; }
      for (const at of Array.from(c.attributes)) {
        const n = at.name.toLowerCase();
        if (c.tagName === "A" && n === "href") continue;
        if ((c.tagName === "IMG" || c.tagName === "SOURCE") && (n === "src" || n === "srcset" || n === "alt" || n === "width" || n === "height")) continue;
        c.removeAttribute(at.name);
      }
      if (c.tagName === "IMG") {
        const lazy = c.getAttribute("data-src") || c.getAttribute("data-lazy-src");
        if (!c.getAttribute("src") && lazy) c.setAttribute("src", lazy);
      }
      if (c.tagName === "A") {
        const h = c.getAttribute("href") || "";
        if (/^\s*javascript:/i.test(h)) c.removeAttribute("href");
      }
      walk(c);
    }
  };
  walk(clone);
  const title = (document.querySelector("meta[property='og:title']") || {}).content || (art.querySelector("h1") || {}).innerText || document.title;
  const byline = (document.querySelector("meta[name=author]") || {}).content || "";
  const site = (document.querySelector("meta[property='og:site_name']") || {}).content || location.hostname.replace(/^www\./, "");
  const firstH1 = clone.querySelector("h1");
  if (firstH1 && firstH1.innerText.trim() === (title || "").trim()) firstH1.remove();
  const words = (clone.innerText || clone.textContent || "").trim().split(/\s+/).length;
  const minutes = Math.max(1, Math.round(words / 230));
  const dark = matchMedia("(prefers-color-scheme: dark)").matches;
  const css = `
    :root { color-scheme: ${dark ? "dark" : "light"}; }
    html { background: ${dark ? "#1c1c1e" : "#fbfaf7"}; }
    body { margin: 0; color: ${dark ? "#e6e6e6" : "#222"}; font: 20px/1.6 "Noto Serif", "Charis SIL", Georgia, serif; }
    .kb-reader { max-width: 680px; margin: 0 auto; padding: 56px 24px 96px; }
    .kb-site { font: 600 13px/1.4 "Inter", system-ui, sans-serif; color: ${dark ? "#9a9aa0" : "#6e6e73"}; text-transform: uppercase; letter-spacing: .06em; }
    h1.kb-title { font: 700 36px/1.2 "Inter Display", "Inter", system-ui, sans-serif; margin: 10px 0 8px; letter-spacing: -0.015em; }
    .kb-meta { font: 14px/1.4 "Inter", system-ui, sans-serif; color: ${dark ? "#9a9aa0" : "#6e6e73"}; margin-bottom: 32px; }
    img, picture, figure { max-width: 100%; height: auto; }
    figure { margin: 24px 0; }
    figcaption { font: 14px/1.4 "Inter", system-ui, sans-serif; color: ${dark ? "#9a9aa0" : "#6e6e73"}; margin-top: 6px; }
    a { color: ${dark ? "#64a8ff" : "#0a5bd3"}; }
    pre, code { font-family: "JetBrains Mono", monospace; font-size: 15px; }
    pre { overflow: auto; padding: 14px; border-radius: 8px; background: ${dark ? "#2a2a2c" : "#f0eee9"}; }
    blockquote { margin: 0; padding-left: 18px; border-left: 3px solid ${dark ? "#444" : "#ddd"}; color: ${dark ? "#c8c8c8" : "#444"}; }
    h2, h3, h4 { font-family: "Inter", system-ui, sans-serif; line-height: 1.3; margin-top: 1.6em; }
    table { border-collapse: collapse; font-size: 16px; }
    td, th { border: 1px solid ${dark ? "#3a3a3c" : "#ddd"}; padding: 4px 8px; }
  `;
  const doc = document.implementation.createHTMLDocument(title);
  const style = doc.createElement("style");
  style.textContent = css;
  doc.head.appendChild(style);
  const meta = doc.createElement("meta");
  meta.name = "viewport";
  meta.content = "width=device-width, initial-scale=1";
  doc.head.appendChild(meta);
  const wrap = doc.createElement("div");
  wrap.className = "kb-reader";
  const s = doc.createElement("div"); s.className = "kb-site"; s.textContent = site; wrap.appendChild(s);
  const h = doc.createElement("h1"); h.className = "kb-title"; h.textContent = title; wrap.appendChild(h);
  const m = doc.createElement("div"); m.className = "kb-meta"; m.textContent = (byline ? byline + " · " : "") + minutes + " min read"; wrap.appendChild(m);
  wrap.appendChild(doc.importNode(clone, true));
  doc.body.appendChild(wrap);
  document.documentElement.replaceWith(document.importNode(doc.documentElement, true));
  scrollTo(0, 0);
  return true;
})()
