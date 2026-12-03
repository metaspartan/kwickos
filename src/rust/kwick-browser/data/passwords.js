(() => {
  if (window.top !== window || !/^https:$|^http:$/.test(location.protocol)) return;
  const secure = location.protocol === "https:" || /^(localhost|127\.0\.0\.1|\[::1\])$/.test(location.hostname);
  if (!secure) return;
  const post = (m) => { try { window.webkit.messageHandlers.kwickpw.postMessage(m); } catch (e) {} };
  const visible = (el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  const userFieldFor = (pw) => {
    const scope = pw.form || document;
    const fields = Array.from(scope.querySelectorAll("input")).filter((i) => {
      const t = (i.type || "text").toLowerCase();
      return (t === "text" || t === "email" || t === "tel") && visible(i);
    });
    let best = null;
    for (const f of fields) {
      if (f.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING) best = f;
    }
    const ac = fields.find((f) => /username|email/.test(f.autocomplete || ""));
    return ac || best;
  };
  const pwFields = () => Array.from(document.querySelectorAll("input[type=password]")).filter(visible);
  let asked = false;
  const ask = () => {
    if (asked) return;
    const pws = pwFields();
    if (!pws.length) return;
    if (pws.some((p) => (p.autocomplete || "") === "new-password") && pws.length > 1) return;
    asked = true;
    post({ type: "need", origin: location.origin, href: location.href });
  };
  let lastSent = "";
  const capture = (root) => {
    const pws = Array.from((root || document).querySelectorAll("input[type=password]")).filter((p) => p.value);
    if (!pws.length) return;
    const pw = pws[0];
    const u = userFieldFor(pw);
    const key = (u ? u.value : "") + "\u0000" + pw.value;
    if (key === lastSent) return;
    lastSent = key;
    post({ type: "save", origin: location.origin, href: location.href, username: u ? u.value : "", password: pw.value, signup: pws.length > 1 || (pw.autocomplete || "") === "new-password" });
  };
  document.addEventListener("submit", (e) => capture(e.target), true);
  document.addEventListener("click", (e) => {
    const b = e.target && e.target.closest && e.target.closest("button,input[type=submit],[role=button]");
    if (!b) return;
    const f = b.form || b.closest("form");
    if (f && f.querySelector("input[type=password]")) setTimeout(() => capture(f), 0);
    else if (!f && pwFields().length) setTimeout(() => capture(document), 0);
  }, true);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target && e.target.tagName === "INPUT") {
      const f = e.target.form;
      setTimeout(() => capture(f || document), 0);
    }
  }, true);
  globalThis.__kbfill = (username, password) => {
    const pws = pwFields();
    if (!pws.length) return false;
    const pw = pws[0];
    const set = (el, v) => {
      const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
      d.set.call(el, v);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
    };
    const u = userFieldFor(pw);
    if (u && username && !u.value) set(u, username);
    if (!pw.value) set(pw, password);
    pw.style.backgroundColor = "rgba(250, 204, 21, 0.18)";
    if (u && username) u.style.backgroundColor = "rgba(250, 204, 21, 0.18)";
    return true;
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", ask); else ask();
  let pending = false;
  const mo = new MutationObserver(() => {
    if (asked || pending) return;
    pending = true;
    setTimeout(() => { pending = false; ask(); if (asked) mo.disconnect(); }, 400);
  });
  mo.observe(document.documentElement, { childList: true, subtree: true });
  setTimeout(() => mo.disconnect(), 30000);
})();
