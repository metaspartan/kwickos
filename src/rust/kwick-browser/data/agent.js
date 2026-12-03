if (!globalThis.__kb) {
  const refs = new Map();
  const ids = new WeakMap();
  let next = 1;
  const refOf = (el) => {
    let id = ids.get(el);
    if (!id) {
      id = "e" + next++;
      ids.set(el, id);
    }
    refs.set(id, el);
    return id;
  };
  const prune = () => {
    for (const [k, el] of refs) if (!el.isConnected) refs.delete(k);
  };
  const byRef = (r) => {
    const el = refs.get(r);
    if (!el || !el.isConnected) throw new Error("ref " + r + " is gone; call browser_snapshot again");
    return el;
  };
  const visible = (el) => {
    if (!(el instanceof Element)) return false;
    const s = getComputedStyle(el);
    if (s.display === "none" || s.visibility === "hidden" || s.visibility === "collapse" || parseFloat(s.opacity) === 0 && el.tagName !== "INPUT") return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 || s.display === "contents";
  };
  const clean = (t) => (t || "").replace(/\s+/g, " ").trim();
  const implicitRole = (el) => {
    const t = el.tagName.toLowerCase();
    const type = (el.getAttribute("type") || "").toLowerCase();
    switch (t) {
      case "a": return el.hasAttribute("href") ? "link" : null;
      case "button": return "button";
      case "input":
        if (type === "hidden") return null;
        if (["button", "submit", "reset", "image"].includes(type)) return "button";
        if (type === "checkbox") return "checkbox";
        if (type === "radio") return "radio";
        if (type === "range") return "slider";
        if (type === "search") return "searchbox";
        if (type === "number") return "spinbutton";
        return "textbox";
      case "textarea": return "textbox";
      case "select": return el.multiple || el.size > 1 ? "listbox" : "combobox";
      case "option": return "option";
      case "img": return el.getAttribute("alt") === "" ? null : "img";
      case "h1": case "h2": case "h3": case "h4": case "h5": case "h6": return "heading";
      case "nav": return "navigation";
      case "main": return "main";
      case "header": return el.closest("article,section,main,aside,nav") ? null : "banner";
      case "footer": return el.closest("article,section,main,aside,nav") ? null : "contentinfo";
      case "aside": return "complementary";
      case "form": return "form";
      case "dialog": return "dialog";
      case "table": return "table";
      case "ul": case "ol": return "list";
      case "li": return "listitem";
      case "summary": return "button";
      case "details": return "group";
      case "label": return null;
      case "video": return "video";
      case "audio": return "audio";
      case "iframe": return "iframe";
      case "p": return "paragraph";
    }
    if (el.isContentEditable && (!el.parentElement || !el.parentElement.isContentEditable)) return "textbox";
    return null;
  };
  const roleOf = (el) => {
    const r = (el.getAttribute("role") || "").trim().split(/\s+/)[0];
    return r || implicitRole(el);
  };
  const interactive = new Set(["link", "button", "checkbox", "radio", "textbox", "searchbox", "combobox", "listbox", "option", "slider", "spinbutton", "switch", "tab", "menuitem", "menuitemcheckbox", "menuitemradio", "treeitem"]);
  const landmarks = new Set(["navigation", "main", "banner", "contentinfo", "complementary", "form", "dialog", "search", "region", "alertdialog", "alert", "tablist", "menu", "menubar", "toolbar", "table", "list", "iframe", "video", "audio", "img", "group"]);
  const nameOf = (el) => {
    const lb = el.getAttribute("aria-labelledby");
    if (lb) {
      const t = lb.split(/\s+/).map((i) => document.getElementById(i)).filter(Boolean).map((e) => e.innerText || e.textContent).join(" ");
      if (clean(t)) return clean(t);
    }
    const al = el.getAttribute("aria-label");
    if (clean(al)) return clean(al);
    if (el.labels && el.labels.length) {
      const t = Array.from(el.labels).map((l) => l.innerText).join(" ");
      if (clean(t)) return clean(t);
    }
    const t = el.tagName;
    if (t === "IMG" || t === "AREA") return clean(el.getAttribute("alt"));
    if (t === "INPUT") {
      const type = (el.type || "").toLowerCase();
      if (["button", "submit", "reset"].includes(type)) return clean(el.value) || type;
      if (type === "image") return clean(el.alt) || "image button";
      return clean(el.getAttribute("placeholder")) || clean(el.getAttribute("title")) || clean(el.name);
    }
    if (t === "TEXTAREA" || t === "SELECT") return clean(el.getAttribute("placeholder")) || clean(el.getAttribute("title")) || clean(el.name);
    const txt = clean(el.innerText);
    if (txt) return txt.length > 120 ? txt.slice(0, 117) + "..." : txt;
    return clean(el.getAttribute("title"));
  };
  const stateOf = (el, role) => {
    const s = [];
    if (role === "heading") s.push("level=" + (el.getAttribute("aria-level") || el.tagName.slice(1)));
    if (el.disabled || el.getAttribute("aria-disabled") === "true") s.push("disabled");
    if (role === "checkbox" || role === "radio" || role === "switch" || role === "menuitemcheckbox") {
      const c = el.checked !== undefined ? el.checked : el.getAttribute("aria-checked") === "true";
      s.push(c ? "checked" : "unchecked");
    }
    const ex = el.getAttribute("aria-expanded");
    if (ex) s.push(ex === "true" ? "expanded" : "collapsed");
    if (el.getAttribute("aria-selected") === "true" || el.selected) s.push("selected");
    if (el.required) s.push("required");
    if (document.activeElement === el) s.push("focused");
    return s;
  };
  const valueOf = (el, role) => {
    if (role === "textbox" || role === "searchbox" || role === "spinbutton" || role === "slider") {
      if (el.isContentEditable) return clean(el.innerText).slice(0, 200);
      if ((el.type || "") === "password") return el.value ? "••••" : "";
      return (el.value || "").slice(0, 200);
    }
    if (role === "combobox" && el.tagName === "SELECT") {
      const o = el.options[el.selectedIndex];
      return o ? clean(o.text) : "";
    }
    return null;
  };
  const q = (s) => JSON.stringify(s);
  const outline = (max) => {
    prune();
    const lines = [];
    let count = 0;
    let truncated = false;
    const walk = (node, depth) => {
      if (truncated) return;
      for (let el = node.firstElementChild; el; el = el.nextElementSibling) {
        if (count >= max) { truncated = true; return; }
        const tag = el.tagName;
        if (tag === "SCRIPT" || tag === "STYLE" || tag === "NOSCRIPT" || tag === "TEMPLATE" || tag.toLowerCase() === "svg" && !el.getAttribute("role")) continue;
        if (el.getAttribute("aria-hidden") === "true" || el.hidden) continue;
        if (!visible(el) && tag !== "OPTION") {
          if (el.shadowRoot) walk(el.shadowRoot, depth);
          continue;
        }
        const role = roleOf(el);
        let d = depth;
        if (role && (interactive.has(role) || landmarks.has(role) || role === "heading" || role === "paragraph" || role === "listitem")) {
          if (role === "paragraph" || role === "listitem") {
            const hasInteractive = el.querySelector("a[href],button,input,select,textarea,[role]");
            if (!hasInteractive) {
              const t = clean(el.innerText);
              if (t) {
                lines.push("  ".repeat(depth) + "- text " + q(t.length > 300 ? t.slice(0, 297) + "..." : t));
                count++;
              }
              continue;
            }
            if (role === "paragraph") { walk(el, depth); continue; }
          }
          const name = interactive.has(role) || role === "heading" || role === "img" ? nameOf(el) : clean(el.getAttribute("aria-label")) || clean(el.getAttribute("title"));
          let line = "  ".repeat(depth) + "- " + role;
          if (name && role !== "list" && role !== "listitem" && role !== "table" && role !== "main" && role !== "form") line += " " + q(name);
          const st = stateOf(el, role);
          if (interactive.has(role)) st.push("ref=" + refOf(el));
          if (st.length) line += " [" + st.join(", ") + "]";
          const v = valueOf(el, role);
          if (v !== null && v !== "") line += ": " + q(v);
          if (role === "link") {
            const h = el.getAttribute("href");
            if (h && !h.startsWith("javascript:")) line += " -> " + h.slice(0, 160);
          }
          lines.push(line);
          count++;
          if (interactive.has(role) && role !== "listbox" && role !== "combobox") continue;
          d = depth + 1;
        }
        walk(el, d);
        if (el.shadowRoot) walk(el.shadowRoot, d);
      }
    };
    walk(document.body || document.documentElement, 0);
    return { outline: lines.join("\n"), nodes: count, truncated };
  };
  const findByText = (text) => {
    const want = clean(text).toLowerCase();
    const cands = Array.from(document.querySelectorAll("a[href],button,input[type=button],input[type=submit],[role=button],[role=link],[role=tab],[role=menuitem],summary,label"));
    let best = null;
    for (const el of cands) {
      if (!visible(el)) continue;
      const n = nameOf(el).toLowerCase();
      if (n === want) return el;
      if (!best && n.includes(want)) best = el;
    }
    if (best) return best;
    throw new Error("no visible link or button with text " + JSON.stringify(text));
  };
  const resolve = (a) => {
    if (a.ref) return byRef(a.ref);
    if (a.selector) {
      const el = document.querySelector(a.selector);
      if (!el) throw new Error("no element matches " + a.selector);
      return el;
    }
    if (a.text) return findByText(a.text);
    if (a.x !== undefined) {
      const el = document.elementFromPoint(a.x, a.y);
      if (!el) throw new Error("nothing at " + a.x + "," + a.y);
      return el;
    }
    return null;
  };
  const center = (el) => {
    const r = el.getBoundingClientRect();
    return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  };
  const describe = (el) => {
    const role = roleOf(el) || el.tagName.toLowerCase();
    return role + (nameOf(el) ? " " + q(nameOf(el)) : "");
  };
  const pointer = (el, type, p) => {
    const init = { bubbles: true, cancelable: true, composed: true, clientX: p.x, clientY: p.y, button: 0, buttons: type.endsWith("down") ? 1 : 0, view: window, pointerId: 1, pointerType: "mouse", isPrimary: true };
    el.dispatchEvent(type.startsWith("pointer") ? new PointerEvent(type, init) : new MouseEvent(type, init));
  };
  const click = (a) => {
    let el = resolve(a);
    if (a.x === undefined) el.scrollIntoView({ block: "center", inline: "center" });
    const p = a.x !== undefined ? { x: a.x, y: a.y } : center(el);
    if (a.x === undefined) {
      const top = document.elementFromPoint(p.x, p.y);
      if (top && (el.contains(top) || top.contains(el))) el = el.contains(top) ? top : el;
    }
    pointer(el, "pointerover", p);
    pointer(el, "mouseover", p);
    pointer(el, "pointerdown", p);
    pointer(el, "mousedown", p);
    if (el.focus) el.focus({ preventScroll: true });
    pointer(el, "pointerup", p);
    pointer(el, "mouseup", p);
    const go = el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, composed: true, clientX: p.x, clientY: p.y, button: 0, detail: 1, view: window }));
    const anchor = el.closest && el.closest("a[href]");
    const href = anchor ? anchor.getAttribute("href") || "" : "";
    const submit = el.closest && el.closest("button:not([type=button]):not([type=reset]), input[type=submit], input[type=image]");
    const nav = go && (anchor && !href.startsWith("#") && !/^\s*javascript:/i.test(href) && (anchor.target || "_self") !== "_blank" || !!(submit && submit.form));
    return { clicked: describe(el), expect_navigation: !!nav };
  };
  const setNative = (el, v) => {
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : el.tagName === "SELECT" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    const d = Object.getOwnPropertyDescriptor(proto, "value");
    if (d && d.set) d.set.call(el, v); else el.value = v;
  };
  const type = (a) => {
    let el = a.ref || a.selector || a.x !== undefined ? resolve(a) : document.activeElement;
    if (!el || el === document.body) throw new Error("no field is focused; give ref or selector");
    if (el.tagName === "LABEL" && el.control) el = el.control;
    el.scrollIntoView({ block: "center" });
    el.focus();
    if (el.tagName === "SELECT") {
      const want = a.text.toLowerCase();
      const opt = Array.from(el.options).find((o) => o.text.trim().toLowerCase() === want || o.value.toLowerCase() === want) || Array.from(el.options).find((o) => o.text.toLowerCase().includes(want));
      if (!opt) throw new Error("no option " + JSON.stringify(a.text));
      setNative(el, opt.value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { selected: opt.text.trim() };
    }
    const editable = el.isContentEditable;
    if (!editable && !("value" in el)) throw new Error(describe(el) + " is not a text field");
    if (a.clear) {
      if (editable) { document.execCommand("selectAll", false); document.execCommand("delete", false); }
      else { el.select && el.select(); setNative(el, ""); el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "deleteContentBackward" })); }
    }
    const before = editable ? el.innerText : el.value;
    const ok = document.execCommand("insertText", false, a.text);
    const after = editable ? el.innerText : el.value;
    if (!ok || after === before && a.text) {
      if (editable) el.innerText = (a.clear ? "" : before) + a.text;
      else setNative(el, (a.clear ? "" : el.value) + a.text);
      el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: a.text }));
    }
    el.dispatchEvent(new Event("change", { bubbles: true }));
    if (a.submit) press({ key: "Enter" });
    return { typed: a.text.length, into: describe(el) };
  };
  const keyCodes = { Enter: 13, Tab: 9, Escape: 27, Backspace: 8, Delete: 46, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, PageUp: 33, PageDown: 34, Home: 36, End: 35, " ": 32, Space: 32 };
  const press = (a) => {
    const key = a.key === "Space" ? " " : a.key;
    const el = document.activeElement || document.body;
    const init = { key, code: key.length === 1 ? "Key" + key.toUpperCase() : key, keyCode: keyCodes[key] || (key.length === 1 ? key.toUpperCase().charCodeAt(0) : 0), which: keyCodes[key] || 0, bubbles: true, cancelable: true, composed: true };
    const go = el.dispatchEvent(new KeyboardEvent("keydown", init));
    if (key.length === 1) el.dispatchEvent(new KeyboardEvent("keypress", init));
    el.dispatchEvent(new KeyboardEvent("keyup", init));
    if (!go) return { pressed: key, handled: "page" };
    const scrollKeys = { PageDown: innerHeight * 0.85, PageUp: -innerHeight * 0.85, ArrowDown: 60, ArrowUp: -60, " ": innerHeight * 0.85 };
    const field = el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable || el.tagName === "SELECT");
    if (key === "Enter") {
      if (el.tagName === "INPUT" && el.form) {
        const f = el.form;
        if (f.requestSubmit) f.requestSubmit(); else f.submit();
      } else if (el.tagName === "A" || el.tagName === "BUTTON" || el.getAttribute && el.getAttribute("role") === "button") {
        el.click();
      } else if (el.tagName === "TEXTAREA" || el.isContentEditable) {
        document.execCommand("insertLineBreak", false);
      }
    } else if (key === "Tab") {
      const f = Array.from(document.querySelectorAll("a[href],button,input,select,textarea,[tabindex]:not([tabindex='-1']),[contenteditable=true]")).filter((e) => !e.disabled && visible(e));
      const i = f.indexOf(el);
      const n = f[(i + 1) % f.length];
      if (n) n.focus();
    } else if (key === "Escape") {
      if (el && el.blur) el.blur();
    } else if (key === "Backspace" && field && !el.isContentEditable && el.tagName !== "SELECT") {
      document.execCommand("delete", false);
    } else if (!field && scrollKeys[key] !== undefined) {
      scrollBy({ top: scrollKeys[key], behavior: "instant" });
    } else if (!field && key === "Home") {
      scrollTo({ top: 0, behavior: "instant" });
    } else if (!field && key === "End") {
      scrollTo({ top: document.documentElement.scrollHeight, behavior: "instant" });
    } else if (field && key.length === 1) {
      document.execCommand("insertText", false, key);
    }
    return { pressed: key };
  };
  const scroll = (a) => {
    if (a.ref || a.selector) {
      const el = resolve(a);
      el.scrollIntoView({ block: "center", behavior: "instant" });
      return { scrolled_to: describe(el), y: scrollY };
    }
    if (a.to === "top") scrollTo({ top: 0, behavior: "instant" });
    else if (a.to === "bottom") scrollTo({ top: document.documentElement.scrollHeight, behavior: "instant" });
    else scrollBy({ left: a.dx || 0, top: a.dy || 0, behavior: "instant" });
    return { x: scrollX, y: scrollY, height: document.documentElement.scrollHeight, viewport: innerHeight };
  };
  const text = (max) => {
    const t = (document.body ? document.body.innerText : document.documentElement.innerText || "").replace(/\n{3,}/g, "\n\n").trim();
    return { title: document.title, url: location.href, text: t.length > max ? t.slice(0, max) + "\n[truncated]" : t, length: t.length };
  };
  const present = (a) => {
    if (a.selector) {
      const el = document.querySelector(a.selector);
      return !!el && visible(el);
    }
    if (a.text) return (document.body ? document.body.innerText : "").toLowerCase().includes(a.text.toLowerCase());
    return document.readyState === "complete";
  };
  const viewport = () => ({ width: innerWidth, height: innerHeight, dpr: devicePixelRatio, x: scrollX, y: scrollY });
  globalThis.__kb = { outline, click, type, press, scroll, text, present, viewport };
}
