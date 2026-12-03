(function () {
  var mq = function (q) { return window.matchMedia && window.matchMedia(q).matches; };
  var reduce = mq("(prefers-reduced-motion: reduce)");

  var items = document.querySelectorAll(".reveal");
  if (reduce || !("IntersectionObserver" in window)) {
    items.forEach(function (el) { el.classList.add("in"); });
  } else {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (e) {
        if (e.isIntersecting) { e.target.classList.add("in"); io.unobserve(e.target); }
      });
    }, { rootMargin: "0px 0px -6% 0px", threshold: 0.06 });
    items.forEach(function (el) { io.observe(el); });
  }

  var IO = "IntersectionObserver" in window;
  var watch = function (el, opts, fn) {
    if (!IO) { fn(true); return null; }
    var o = new IntersectionObserver(function (es) { es.forEach(function (e) { fn(e.isIntersecting, e); }); }, opts);
    o.observe(el);
    return o;
  };

  var shots = {
    kde: { macos: "layout-macos.png", windows: "layout-windows.png", linux: "layout-linux.png" },
    gnome: { macos: "vm-gnome-macos.png", windows: "vm-gnome-windows.png", linux: "vm-gnome-linux.png" },
    hypr: { macos: "vm-tiling-macos.png", windows: "vm-tiling-windows.png", linux: "vm-tiling-linux.png" }
  };
  var deNames = { kde: "KDE Plasma", gnome: "GNOME", hypr: "Hyprland" };
  var layoutNames = { macos: "Cupertino", windows: "Redmond", linux: "Helsinki" };
  var lines = {
    macos: "A menu bar on top, a floating dock and traffic lights on every window.",
    windows: "A centered taskbar, a Start button and crisp window buttons.",
    linux: "A slim top bar and a dock down the side, out of your way."
  };
  var order = ["macos", "windows", "linux"];
  var load = function (src, done) {
    var i = new Image();
    i.decoding = "async";
    i.onload = i.onerror = function () {
      if (i.decode) i.decode().then(function () { done(i); }, function () { done(i); });
      else done(i);
    };
    i.src = src;
    return i;
  };

  document.querySelectorAll("[data-switcher]").forEach(function (box) {
    var wrap = box.querySelector("[data-layers]");
    var cur = wrap.querySelector("img");
    var line = box.querySelector("[data-line]");
    var cmd = box.querySelector("[data-cmd]");
    var files = box.querySelector("[data-files]");
    var fimg = box.querySelector("[data-files-img]");
    var st = { layout: "macos", de: "kde" };
    var token = 0, timer = 0, touched = false, seen = false;
    var dwell = 4200;
    var press = function (attr, val) {
      box.querySelectorAll("[data-" + attr + "]").forEach(function (o) {
        o.setAttribute("aria-pressed", o.getAttribute("data-" + attr) === val ? "true" : "false");
      });
    };
    var render = function () {
      var my = ++token;
      var src = "img/" + shots[st.de][st.layout];
      line.textContent = lines[st.layout];
      cmd.textContent = st.layout;
      if (files) {
        files.classList.toggle("off", st.de !== "kde");
        var fs = "img/files-" + st.layout + ".png";
        if (st.de === "kde" && fimg.getAttribute("src") !== fs) {
          files.classList.add("swap");
          var t0 = Date.now();
          load(fs, function () {
            setTimeout(function () {
              if (my !== token) return;
              fimg.src = fs;
              fimg.alt = "Files in the " + layoutNames[st.layout] + " layout";
              files.classList.remove("swap");
            }, Math.max(0, 260 - (Date.now() - t0)));
          });
        }
      }
      if (cur.getAttribute("src") === src) return;
      load(src, function (next) {
        if (my !== token) return;
        next.className = "layer";
        next.width = 1920;
        next.height = 1080;
        next.alt = deNames[st.de] + " in the " + layoutNames[st.layout] + " layout";
        wrap.appendChild(next);
        requestAnimationFrame(function () {
          requestAnimationFrame(function () {
            var old = cur;
            cur = next;
            next.classList.add("on");
            old.classList.remove("on");
            setTimeout(function () { if (old !== cur && old.parentNode) old.parentNode.removeChild(old); }, 900);
          });
        });
      });
    };
    var stop = function () { clearTimeout(timer); timer = 0; box.classList.remove("auto"); };
    var tick = function () {
      timer = setTimeout(function () {
        st.layout = order[(order.indexOf(st.layout) + 1) % order.length];
        press("layout", st.layout);
        box.classList.remove("auto");
        void box.offsetWidth;
        box.classList.add("auto");
        render();
        tick();
      }, dwell);
    };
    var play = function () {
      if (touched || reduce || timer) return;
      box.style.setProperty("--dwell", dwell + "ms");
      box.classList.add("auto");
      tick();
    };
    box.querySelectorAll("button").forEach(function (b) {
      var key = b.hasAttribute("data-layout") ? "layout" : "de";
      b.addEventListener("click", function () {
        touched = true;
        stop();
        st[key] = b.getAttribute("data-" + key);
        press(key, st[key]);
        render();
      });
      b.addEventListener("pointerenter", function () {
        new Image().src = "img/" + shots[b.getAttribute("data-de") || st.de][b.getAttribute("data-layout") || st.layout];
      });
    });
    watch(box, { rootMargin: "400px 0px" }, function (on) {
      if (!on || seen) return;
      seen = true;
      var pre = function () {
        order.forEach(function (l) { new Image().src = "img/" + shots.kde[l]; new Image().src = "img/files-" + l + ".png"; });
      };
      if ("requestIdleCallback" in window) requestIdleCallback(pre, { timeout: 1500 }); else setTimeout(pre, 300);
    });
    watch(box, { threshold: 0.45 }, function (on) {
      if (on && !document.hidden) play(); else stop();
    });
  });

  var show = document.querySelector("[data-show]");
  if (show) {
    var steps = [].slice.call(show.querySelectorAll("[data-step]"));
    var stage = show.querySelector("[data-stage]");
    var dots = show.querySelector("[data-dots]");
    var layers = document.createElement("div");
    layers.className = "layers";
    var zs = steps.map(function (s, i) {
      var z = s.querySelector(".zoom").cloneNode(false);
      if (!i) z.classList.add("on");
      layers.appendChild(z);
      var d = document.createElement("li");
      if (!i) d.className = "on";
      dots.appendChild(d);
      return z;
    });
    stage.appendChild(layers);
    var near = watch(show.closest("section") || show, { rootMargin: "600px 0px" }, function (on) {
      if (!on || show.classList.contains("near")) return;
      show.classList.add("near");
      if (near) near.disconnect();
      zs.forEach(function (z, i) {
        var src = steps[i].querySelector(".zoom img");
        var im = document.createElement("img");
        im.alt = "";
        im.width = +src.getAttribute("width");
        im.height = +src.getAttribute("height");
        im.loading = "lazy";
        im.decoding = "async";
        z.appendChild(im);
        im.src = src.getAttribute("src");
      });
    });
    var active = 0;
    var setStep = function (i) {
      if (i === active || i < 0) return;
      [steps, zs, dots.children].forEach(function (list) { list[active].classList.remove("on"); list[i].classList.add("on"); });
      active = i;
    };
    if (IO) {
      var so = new IntersectionObserver(function (es) {
        es.forEach(function (e) { if (e.isIntersecting) setStep(steps.indexOf(e.target)); });
      }, { rootMargin: "-48% 0px -48% 0px" });
      steps.forEach(function (s) { so.observe(s); });
    } else {
      steps.forEach(function (s) { s.classList.add("on"); });
    }
  }

  var term = document.querySelector("[data-term]");
  if (term && !reduce && IO) {
    var out = term.querySelector("[data-term-out]");
    var pre = out.parentNode;
    var script = out.textContent.replace(/\s+$/, "").split("\n");
    var started = false;
    var el = function (tag, cls, text) {
      var n = document.createElement(tag);
      if (cls) n.className = cls;
      if (text) n.textContent = text;
      return n;
    };
    var run = function () {
      pre.style.height = pre.offsetHeight + "px";
      out.textContent = "";
      var cursor = el("span", "cur");
      var i = 0;
      var next = function () {
        if (i >= script.length) return;
        var raw = script[i++];
        var m = /^(\$|root@kwick:\/#)\s?(.*)$/.exec(raw);
        if (i > 1) out.appendChild(document.createTextNode("\n"));
        if (m) {
          out.appendChild(el("span", "p", m[1]));
          out.appendChild(document.createTextNode(" "));
          var txt = document.createTextNode("");
          out.appendChild(txt);
          out.appendChild(cursor);
          var cmdText = m[2], k = 0;
          if (!cmdText) return;
          var type = function () {
            txt.data = cmdText.slice(0, ++k);
            if (k < cmdText.length) setTimeout(type, 26 + Math.random() * 38);
            else setTimeout(next, i === 1 ? 900 : 420);
          };
          setTimeout(type, 520);
        } else {
          if (cursor.parentNode) cursor.parentNode.removeChild(cursor);
          out.appendChild(el("span", raw === "active" ? "" : "dim", raw));
          setTimeout(next, 140);
        }
      };
      next();
    };
    watch(term, { threshold: 0.5 }, function (on) {
      if (on && !started) { started = true; run(); }
    });
  }

  var dl = document.querySelector("[data-dl]");
  if (dl) {
    var base = "https://github.com/metaspartan/kwickos/releases/latest/download/";
    var nbsp = " ";
    var picks = {
      amd64: { t: "KwickOS Desktop for amd64", n: "KDE Plasma" + nbsp + "6 live and installer ISO. Boots in UEFI and BIOS, from a USB stick or in a VM.", f: "kwickos-amd64-desktop.iso", w: "For 64-bit PCs and VMs" },
      arm64: { t: "KwickOS Desktop for arm64", n: "KDE Plasma" + nbsp + "6 live and installer ISO for UEFI. On Apple Silicon, run it in UTM, Parallels or any Virtualization.framework VM.", f: "kwickos-arm64-desktop.iso", w: "For Apple Silicon VMs and arm64 machines" },
      riscv64: { t: "KwickOS for riscv64", n: "The headless live ISO for UEFI, such as QEMU virt. Runs from RAM; kwick-installer puts it on a disk.", f: "kwickos-riscv64.iso", w: "For riscv64 boards and VMs" }
    };
    var q = function (s) { return dl.querySelector(s); };
    var setArch = function (a, label) {
      var p = picks[a];
      q("[data-dl-for]").textContent = label || p.w;
      q("[data-dl-title]").textContent = p.t;
      q("[data-dl-note]").textContent = p.n;
      q("[data-dl-link]").href = base + p.f;
      dl.querySelectorAll("[data-arch]").forEach(function (b) { b.setAttribute("aria-pressed", b.getAttribute("data-arch") === a ? "true" : "false"); });
    };
    dl.querySelectorAll("[data-arch]").forEach(function (b) {
      b.addEventListener("click", function () { setArch(b.getAttribute("data-arch")); });
    });
    var ua = navigator.userAgent;
    var mobile = /Android|iPhone|iPad|iPod/i.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1);
    var mac = !mobile && /Macintosh|Mac OS X/.test(ua);
    var win = /Windows/.test(ua);
    var arch = /riscv/i.test(ua) ? "riscv64" : /aarch64|arm64|armv8/i.test(ua) ? "arm64" : mac ? "arm64" : "amd64";
    var label = function () {
      if (mobile) return "For a PC or a VM";
      if (mac) return arch === "arm64" ? "Recommended for an arm64 VM" : "Recommended for this computer";
      if (win) return "Recommended for your PC";
      return "Recommended for this computer";
    };
    setArch(arch, label());
    var uad = navigator.userAgentData;
    if (!mobile && uad && uad.getHighEntropyValues) {
      uad.getHighEntropyValues(["architecture", "bitness"]).then(function (h) {
        var a = h.architecture === "arm" ? "arm64" : h.architecture === "x86" ? "amd64" : "";
        if (a && a !== arch) { arch = a; setArch(arch, label()); }
      }, function () {});
    }
  }

  var menu = document.querySelector("[data-menu]");
  if (menu) {
    var setMenu = function (open) {
      menu.setAttribute("aria-expanded", open ? "true" : "false");
      document.body.classList.toggle("menu-open", open);
    };
    menu.addEventListener("click", function () { setMenu(menu.getAttribute("aria-expanded") !== "true"); });
    document.getElementById(menu.getAttribute("aria-controls")).addEventListener("click", function (e) {
      if (e.target.closest("a")) setMenu(false);
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && document.body.classList.contains("menu-open")) { setMenu(false); menu.focus(); }
    });
    window.matchMedia("(min-width: 901px)").addEventListener("change", function (m) { if (m.matches) setMenu(false); });
  }

  document.querySelectorAll("[data-copy]").forEach(function (b) {
    b.addEventListener("click", function () {
      var el = document.getElementById(b.getAttribute("data-copy"));
      if (!el || !navigator.clipboard) return;
      navigator.clipboard.writeText(el.textContent).then(function () {
        b.textContent = "Copied";
        setTimeout(function () { b.textContent = "Copy"; }, 1600);
      });
    });
  });

  var hero = document.querySelector("[data-hero]");
  var cv = hero && hero.querySelector("[data-field]");
  if (!cv) return;
  var visible = true;
  var send = function () {};
  var setIdle = function () {
    var on = visible && !document.hidden;
    hero.classList.toggle("idle", !on);
    send({ t: "run", on: on });
  };
  if ("IntersectionObserver" in window) {
    new IntersectionObserver(function (e) { visible = e[0].isIntersecting; setIdle(); }).observe(hero);
  }
  document.addEventListener("visibilitychange", setIdle);

  var conn = navigator.connection || {};
  var low = reduce || conn.saveData || /2g/.test(conn.effectiveType || "") ||
    mq("(pointer: coarse)") || window.innerWidth < 760 ||
    (navigator.deviceMemory && navigator.deviceMemory < 4) ||
    (navigator.hardwareConcurrency && navigator.hardwareConcurrency < 4);
  if (low) return;

  function field(cv, out) {
    var VS = "attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}";
    var FS = [
      "#ifdef GL_FRAGMENT_PRECISION_HIGH",
      "precision highp float;",
      "#else",
      "precision mediump float;",
      "#endif",
      "uniform vec3 R;uniform float T;uniform vec3 M;",
      "vec3 pal(float s){",
      "vec3 a=vec3(.10,.92,.84),b=vec3(.24,.76,.95),c=vec3(.45,.50,.95),d=vec3(.64,.32,.98);",
      "s=clamp(s,0.,1.)*3.;",
      "return s<1.?mix(a,b,s):s<2.?mix(b,c,s-1.):mix(c,d,s-2.);}",
      "float h(vec2 p){return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453);}",
      "void main(){",
      "vec2 o=vec2(.5*R.x,R.y-.5*R.z);",
      "vec2 p=(gl_FragCoord.xy-o)/R.z;",
      "float cs=.9,sn=.436;",
      "vec2 q=vec2(cs*p.x+sn*p.y,-sn*p.x+cs*p.y);",
      "vec2 m=(M.xy-o)/R.z;m=vec2(cs*m.x+sn*m.y,-sn*m.x+cs*m.y);",
      "vec3 col=vec3(.014,.016,.04)+vec3(.012,.004,.03)*clamp(.6-p.y,0.,2.);",
      "col+=vec3(.04,.36,.38)*.12*exp(-dot(p-vec2(-.95,.5),p-vec2(-.95,.5))*1.4);",
      "col+=vec3(.36,.16,.7)*.16*exp(-dot(p-vec2(.95,-.45),p-vec2(.95,-.45))*1.2);",
      "float sc=1.-.7*exp(-(p.x*p.x*.95+(p.y+.02)*(p.y+.02)*3.6));",
      "vec3 acc=vec3(0.);",
      "for(int i=0;i<5;i++){",
      "float f=float(i);",
      "float x=q.x;",
      "float y=-.06+(f-2.)*.075+.2*sin(x*.85+T*.14+f*.32)+.085*sin(x*1.9-T*.21+f*.8)+.03*sin(x*3.6+T*.33+f*1.9);",
      "vec2 dm=q-m;float pull=M.z*exp(-dot(dm,dm)*6.);",
      "y+=(m.y-y)*.2*pull;",
      "float d=q.y-y;",
      "float tw=abs(sin(x*1.15+T*.17+f*.55));",
      "float w=.004+.05*tw;",
      "float body=exp(-d*d/(w*w))*(.16+.5*(1.-tw));",
      "float haze=exp(-abs(d)*(9.-f*.6))*.05;",
      "float e1=abs(d)-w;float edge=exp(-e1*e1*14000.)*(.12+.3*tw);",
      "float pulse=.55+.45*sin(x*1.5-T*.6+f*.45);",
      "float spark=pow(max(0.,sin(x*.7-T*.75+f*.9)),28.);",
      "float fade=smoothstep(-1.7,-.5,x)*smoothstep(1.8,.6,x);",
      "vec3 c=pal(.5+x*.38+.1*sin(T*.09+f*.9));",
      "acc+=c*fade*((body+edge)*pulse+haze+(body+edge)*spark*1.4)*(1.+pull*.8);",
      "}",
      "col+=acc*sc;",
      "col=1.-exp(-col*1.6);",
      "col*=1.-.3*smoothstep(.6,1.5,length(p*vec2(.6,1.)));",
      "col+=(h(gl_FragCoord.xy+fract(T)*37.)-.5)/96.;",
      "gl_FragColor=vec4(col,1.);",
      "}"
    ].join("\n");
    var gl;
    try {
      gl = cv.getContext("webgl", { alpha: false, antialias: false, depth: false, stencil: false, premultipliedAlpha: false, preserveDrawingBuffer: false, powerPreference: "low-power", failIfMajorPerformanceCaveat: true });
    } catch (e) { gl = null; }
    var dbg = gl && gl.getExtension("WEBGL_debug_renderer_info");
    if (!gl || (dbg && /swiftshader|llvmpipe|softpipe|software|basic render/i.test(gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL)))) { out("fail"); return function () {}; }
    var sh = function (type, src) {
      var o = gl.createShader(type);
      gl.shaderSource(o, src);
      gl.compileShader(o);
      return o;
    };
    var pr = gl.createProgram();
    gl.attachShader(pr, sh(gl.VERTEX_SHADER, VS));
    gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(pr);
    var par = gl.getExtension("KHR_parallel_shader_compile");
    var tick = typeof requestAnimationFrame === "function" ? function (f) { return requestAnimationFrame(f); } : function (f) { return setTimeout(function () { f(performance.now()); }, 16); };
    var scale = 0.75, cw = 0, ch = 0, vh = 0, w = 0, h = 0, uR, uT, uM;
    var px = 0.5, py = 0.5, tx = 0.5, ty = 0.5, pm = 0, tm = 0;
    var raf = 0, last = 0, t = 4, slow = 0, frames = 0, shown = false, dead = false, ready = false, run = false;
    var size = function () {
      var s = Math.min(scale, Math.sqrt(1200000 / Math.max(1, cw * ch)));
      w = cv.width = Math.max(2, Math.round(cw * s));
      h = cv.height = Math.max(2, Math.round(ch * s));
      gl.viewport(0, 0, w, h);
    };
    var setup = function () {
      if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) return false;
      gl.useProgram(pr);
      gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
      var loc = gl.getAttribLocation(pr, "a");
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
      uR = gl.getUniformLocation(pr, "R");
      uT = gl.getUniformLocation(pr, "T");
      uM = gl.getUniformLocation(pr, "M");
      return true;
    };
    var frame = function (now) {
      raf = 0;
      if (dead || !run || !cw) return;
      if (!ready) {
        if (par && !gl.getProgramParameter(pr, par.COMPLETION_STATUS_KHR)) { raf = tick(frame); return; }
        if (!setup()) { dead = true; out("fail"); return; }
        ready = true;
      }
      var dt = last ? Math.min(now - last, 100) : 16.7;
      last = now;
      t += dt / 1000;
      if (t > 4000) t = 4;
      px += (tx - px) * 0.045;
      py += (ty - py) * 0.045;
      pm += (tm - pm) * 0.03;
      gl.uniform3f(uR, w, h, Math.min(h, vh * h / ch));
      gl.uniform1f(uT, t);
      gl.uniform3f(uM, px * w, (1 - py) * h, pm);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      if (!shown) { shown = true; out("on"); }
      if (++frames > 20) {
        slow = dt > 26 ? slow + 1 : Math.max(0, slow - 1);
        if (slow > 40) {
          slow = 0;
          if (scale > 0.4) { scale *= 0.75; size(); } else { dead = true; return; }
        }
      }
      raf = tick(frame);
    };
    if (cv.addEventListener) cv.addEventListener("webglcontextlost", function (e) { e.preventDefault(); dead = true; out("fail"); });
    return function (m) {
      if (m.t === "size") { cw = m.w; ch = m.h; vh = m.vh; scale = Math.min(m.dpr, 1) * 0.75; size(); }
      else if (m.t === "ptr") { tx = m.x; ty = m.y; tm = m.m; }
      else if (m.t === "run") run = m.on;
      if (run && !raf && !dead) { last = 0; raf = tick(frame); }
    };
  }

  var recv = function (m) {
    if (m === "on") cv.classList.add("on");
    else if (m === "fail") cv.classList.remove("on");
  };
  var start = function () {
    var worker = null;
    if (cv.transferControlToOffscreen && window.Worker && window.OffscreenCanvas) {
      try {
        var src = "var h;onmessage=function(e){var d=e.data;if(d.t==='init')h=(" + field.toString() + ")(d.c,function(m){postMessage(m)});else if(h)h(d)};";
        worker = new Worker(URL.createObjectURL(new Blob([src], { type: "text/javascript" })));
        var oc = cv.transferControlToOffscreen();
        worker.onmessage = function (e) { recv(e.data); };
        worker.postMessage({ t: "init", c: oc }, [oc]);
        send = function (m) { worker.postMessage(m); };
      } catch (e) { worker = null; }
    }
    if (!worker) send = field(cv, recv);
    var resize = function () {
      send({ t: "size", w: cv.clientWidth, h: cv.clientHeight, vh: window.innerHeight, dpr: window.devicePixelRatio || 1 });
    };
    resize();
    if ("ResizeObserver" in window) new ResizeObserver(resize).observe(cv);
    else window.addEventListener("resize", resize);
    if (mq("(hover: hover) and (pointer: fine)")) {
      hero.addEventListener("pointermove", function (e) {
        var r = cv.getBoundingClientRect();
        send({ t: "ptr", x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height, m: 1 });
      }, { passive: true });
      hero.addEventListener("pointerleave", function () { send({ t: "ptr", x: 0.5, y: 0.5, m: 0 }); });
    }
    setIdle();
  };

  var go = function () {
    if ("requestIdleCallback" in window) requestIdleCallback(start, { timeout: 1200 });
    else setTimeout(start, 200);
  };
  if (document.readyState === "complete") go();
  else window.addEventListener("load", go, { once: true });
})();
