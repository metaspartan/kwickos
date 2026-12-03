.pragma library

var measureFn = null
var measureKey = ""
var gcache = {}
var lcache = {}
var lcount = 0

var SIZES = [1, 1, 0.71, 0.5]
var AXIS = 0.25

var GREEK = {
    alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ϵ", varepsilon: "ε", zeta: "ζ", eta: "η", theta: "θ", vartheta: "ϑ",
    iota: "ι", kappa: "κ", lambda: "λ", mu: "μ", nu: "ν", xi: "ξ", omicron: "ο", pi: "π", varpi: "ϖ", rho: "ρ", varrho: "ϱ",
    sigma: "σ", varsigma: "ς", tau: "τ", upsilon: "υ", phi: "ϕ", varphi: "φ", chi: "χ", psi: "ψ", omega: "ω",
    Gamma: "Γ", Delta: "Δ", Theta: "Θ", Lambda: "Λ", Xi: "Ξ", Pi: "Π", Sigma: "Σ", Upsilon: "Υ", Phi: "Φ", Psi: "Ψ", Omega: "Ω"
}

var GREEK_ITALIC = "αβγδεζηθικλμνξοπρςστυφχψω"

var SYMS = {
    infty: ["∞", "ord"], partial: ["∂", "ord"], nabla: ["∇", "ord"], emptyset: ["∅", "ord"], varnothing: ["∅", "ord"], forall: ["∀", "ord"],
    exists: ["∃", "ord"], neg: ["¬", "ord"], lnot: ["¬", "ord"], ldots: ["…", "inner"], cdots: ["⋯", "inner"], dots: ["…", "inner"],
    vdots: ["⋮", "ord"], ddots: ["⋱", "inner"], hbar: ["ℏ", "ord"], ell: ["ℓ", "ord"], prime: ["′", "ord"], degree: ["°", "ord"],
    angle: ["∠", "ord"], triangle: ["△", "ord"], square: ["□", "ord"], top: ["⊤", "ord"], bot: ["⊥", "ord"], Re: ["ℜ", "ord"],
    Im: ["ℑ", "ord"], aleph: ["ℵ", "ord"], imath: ["ı", "ord"], jmath: ["ȷ", "ord"], wp: ["℘", "ord"], backslash: ["∖", "ord"],
    cdot: ["⋅", "bin"], times: ["×", "bin"], div: ["÷", "bin"], pm: ["±", "bin"], mp: ["∓", "bin"], ast: ["∗", "bin"], star: ["⋆", "bin"],
    circ: ["∘", "bin"], bullet: ["∙", "bin"], cup: ["∪", "bin"], cap: ["∩", "bin"], setminus: ["∖", "bin"], wedge: ["∧", "bin"],
    land: ["∧", "bin"], vee: ["∨", "bin"], lor: ["∨", "bin"], oplus: ["⊕", "bin"], ominus: ["⊖", "bin"], otimes: ["⊗", "bin"],
    odot: ["⊙", "bin"], uplus: ["⊎", "bin"], sqcup: ["⊔", "bin"], sqcap: ["⊓", "bin"], amalg: ["⨿", "bin"], dagger: ["†", "bin"],
    le: ["≤", "rel"], leq: ["≤", "rel"], ge: ["≥", "rel"], geq: ["≥", "rel"], ne: ["≠", "rel"], neq: ["≠", "rel"], lt: ["<", "rel"],
    gt: [">", "rel"], approx: ["≈", "rel"], equiv: ["≡", "rel"], sim: ["∼", "rel"], simeq: ["≃", "rel"], cong: ["≅", "rel"],
    propto: ["∝", "rel"], to: ["→", "rel"], rightarrow: ["→", "rel"], leftarrow: ["←", "rel"], gets: ["←", "rel"],
    Rightarrow: ["⇒", "rel"], Leftarrow: ["⇐", "rel"], leftrightarrow: ["↔", "rel"], Leftrightarrow: ["⇔", "rel"], iff: ["⟺", "rel"],
    implies: ["⟹", "rel"], mapsto: ["↦", "rel"], longrightarrow: ["⟶", "rel"], uparrow: ["↑", "rel"], downarrow: ["↓", "rel"],
    in: ["∈", "rel"], notin: ["∉", "rel"], ni: ["∋", "rel"], subset: ["⊂", "rel"], subseteq: ["⊆", "rel"], supset: ["⊃", "rel"],
    supseteq: ["⊇", "rel"], mid: ["∣", "rel"], parallel: ["∥", "rel"], perp: ["⊥", "rel"], ll: ["≪", "rel"], gg: ["≫", "rel"],
    coloneqq: ["≔", "rel"], vdash: ["⊢", "rel"], models: ["⊨", "rel"], doteq: ["≐", "rel"], prec: ["≺", "rel"], succ: ["≻", "rel"],
    colon: [":", "punct"], vert: ["|", "ord"], Vert: ["‖", "ord"], lvert: ["|", "open"], rvert: ["|", "close"], lbrace: ["{", "open"],
    rbrace: ["}", "close"], langle: ["⟨", "open"], rangle: ["⟩", "close"], lfloor: ["⌊", "open"], rfloor: ["⌋", "close"],
    lceil: ["⌈", "open"], rceil: ["⌉", "close"], "{": ["{", "open"], "}": ["}", "close"], "%": ["%", "ord"], "#": ["#", "ord"],
    "&": ["&", "ord"], "$": ["$", "ord"], "_": ["_", "ord"], "|": ["‖", "ord"]
}

var BIG = { sum: ["∑", true], prod: ["∏", true], coprod: ["∐", true], int: ["∫", false], iint: ["∬", false], iiint: ["∭", false],
            oint: ["∮", false], bigcup: ["⋃", true], bigcap: ["⋂", true], bigoplus: ["⨁", true], bigotimes: ["⨂", true],
            bigvee: ["⋁", true], bigwedge: ["⋀", true] }

var OPNAMES = { sin: 0, cos: 0, tan: 0, sec: 0, csc: 0, cot: 0, sinh: 0, cosh: 0, tanh: 0, coth: 0, sech: 0, csch: 0, arcsin: 0,
                arccos: 0, arctan: 0, ln: 0, log: 0, lg: 0, exp: 0, arg: 0, deg: 0, dim: 0, hom: 0, ker: 0, det: 1, gcd: 1, lim: 1,
                liminf: 1, limsup: 1, max: 1, min: 1, sup: 1, inf: 1, Pr: 1 }

var SPACES = { ",": 3, ":": 4, ">": 4, ";": 5, "!": -3, " ": 6, quad: 18, qquad: 36, enspace: 9, thinspace: 3, medspace: 4,
               thickspace: 5, negthinspace: -3 }

var IGNORE = { displaystyle: 1, textstyle: 1, scriptstyle: 1, nonumber: 1, notag: 1, limits: 1, nolimits: 1, big: 1, Big: 1, bigg: 1, Bigg: 1, bigl: 1, bigr: 1, Bigl: 1, Bigr: 1, middle: 1, mathstrut: 1, strut: 1, label: 1 }

var TEXTCMDS = { "\\text": "rm", "\\textrm": "rm", "\\textup": "rm", "\\textnormal": "rm", "\\mbox": "rm", "\\textit": "it",
                 "\\textbf": "bf", "\\texttt": "tt", "\\operatorname": "op", "\\begin": "env", "\\end": "env", "\\mathrm": "font",
                 "\\mathit": "font", "\\mathbf": "font", "\\mathbb": "font", "\\mathcal": "font", "\\mathtt": "font",
                 "\\mathsf": "font", "\\boldsymbol": "font", "\\mathscr": "font", "\\mathfrak": "font" }

var DELIMS = { "(": "(", ")": ")", "[": "[", "]": "]", "\\{": "{", "\\}": "}", "\\lbrace": "{", "\\rbrace": "}", "|": "|",
               "\\vert": "|", "\\lvert": "|", "\\rvert": "|", "\\|": "‖", "\\Vert": "‖", "\\langle": "⟨", "\\rangle": "⟩",
               "\\lfloor": "⌊", "\\rfloor": "⌋", "\\lceil": "⌈", "\\rceil": "⌉", ".": "", "/": "/", "\\backslash": "∖" }

var SPACING = {
    ord: { op: 1, bin: 2, rel: 3, inner: 1 },
    op: { ord: 1, op: 1, rel: 3, inner: 1 },
    bin: { ord: 2, op: 2, open: 2, inner: 2 },
    rel: { ord: 3, op: 3, open: 3, inner: 3 },
    open: {},
    close: { op: 1, bin: 2, rel: 3, inner: 1 },
    punct: { ord: 1, op: 1, rel: 1, open: 1, close: 1, punct: 1, inner: 1 },
    inner: { ord: 1, op: 1, bin: 2, rel: 3, open: 1, punct: 1, inner: 1 }
}

function setMeasure(fn, key) {
    if (measureFn !== null && measureKey === key)
        return
    measureFn = fn
    measureKey = key
    gcache = {}
    lcache = {}
    lcount = 0
}

function cp(n) {
    return String.fromCodePoint(n)
}

function mapLetter(ch, font) {
    var c = ch.charCodeAt(0)
    var upper = c >= 65 && c <= 90
    var lower = c >= 97 && c <= 122
    var digit = c >= 48 && c <= 57
    if (font === "it" || font === null) {
        if (ch === "h")
            return "ℎ"
        if (upper)
            return cp(0x1D434 + c - 65)
        if (lower)
            return cp(0x1D44E + c - 97)
        var g = GREEK_ITALIC.indexOf(ch)
        if (g >= 0)
            return cp(0x1D6FC + g)
        if (ch === "ϵ")
            return cp(0x1D716)
        if (ch === "ϑ")
            return cp(0x1D717)
        if (ch === "ϕ")
            return cp(0x1D719)
        if (ch === "ϱ")
            return cp(0x1D71A)
        if (ch === "ϖ")
            return cp(0x1D71B)
        return ch
    }
    if (font === "bf") {
        if (upper)
            return cp(0x1D400 + c - 65)
        if (lower)
            return cp(0x1D41A + c - 97)
        if (digit)
            return cp(0x1D7CE + c - 48)
        return ch
    }
    if (font === "bb") {
        var bb = { C: "ℂ", H: "ℍ", N: "ℕ", P: "ℙ", Q: "ℚ", R: "ℝ", Z: "ℤ" }
        if (bb[ch])
            return bb[ch]
        if (upper)
            return cp(0x1D538 + c - 65)
        if (lower)
            return cp(0x1D552 + c - 97)
        if (digit)
            return cp(0x1D7D8 + c - 48)
        return ch
    }
    if (font === "cal") {
        var cal = { B: "ℬ", E: "ℰ", F: "ℱ", H: "ℋ", I: "ℐ", L: "ℒ", M: "ℳ", R: "ℛ" }
        if (cal[ch])
            return cal[ch]
        if (upper)
            return cp(0x1D49C + c - 65)
        return ch
    }
    if (font === "frak") {
        var fr = { C: "ℭ", H: "ℌ", I: "ℑ", R: "ℜ", Z: "ℨ" }
        if (fr[ch])
            return fr[ch]
        if (upper)
            return cp(0x1D504 + c - 65)
        if (lower)
            return cp(0x1D51E + c - 97)
        return ch
    }
    if (font === "sf") {
        if (upper)
            return cp(0x1D5A0 + c - 65)
        if (lower)
            return cp(0x1D5BA + c - 97)
        if (digit)
            return cp(0x1D7E2 + c - 48)
        return ch
    }
    return ch
}

function tokenize(s) {
    var t = []
    var i = 0
    var n = s.length
    while (i < n) {
        var c = s[i]
        if (c === "\\") {
            var j = i + 1
            while (j < n && /[A-Za-z]/.test(s[j]))
                j++
            var cmd
            if (j === i + 1) {
                cmd = j < n ? "\\" + s[j] : "\\"
                i = Math.min(n, j + 1)
            } else {
                cmd = s.slice(i, j)
                i = j
            }
            var kind = TEXTCMDS[cmd]
            if (kind) {
                while (i < n && s[i] === " ")
                    i++
                if (i < n && s[i] === "{") {
                    var depth = 1
                    var k = i + 1
                    while (k < n && depth > 0) {
                        if (s[k] === "\\") {
                            k += 2
                            continue
                        }
                        if (s[k] === "{")
                            depth++
                        else if (s[k] === "}")
                            depth--
                        k++
                    }
                    t.push({ cmd: cmd, raw: s.slice(i + 1, Math.max(i + 1, k - 1)) })
                    i = k
                    continue
                }
                if (kind === "font" && i < n) {
                    t.push({ cmd: cmd, raw: s[i] })
                    i++
                    continue
                }
            }
            t.push(cmd)
            continue
        }
        if (c === " " || c === "\n" || c === "\t" || c === "\r") {
            i++
            continue
        }
        if (c >= "0" && c <= "9" || (c === "." && i + 1 < n && s[i + 1] >= "0" && s[i + 1] <= "9")) {
            var m = i
            while (m < n && ((s[m] >= "0" && s[m] <= "9") || (s[m] === "." && m + 1 < n && s[m + 1] >= "0" && s[m + 1] <= "9")))
                m++
            t.push({ num: s.slice(i, m) })
            i = m
            continue
        }
        var code = s.codePointAt(i)
        var ch = String.fromCodePoint(code)
        t.push(ch)
        i += ch.length
    }
    return t
}

function unescapeText(raw) {
    return raw.replace(/\\backslash\s?/g, "\\").replace(/\\\^\{\}/g, "^").replace(/\\sim\s?/g, "~").replace(/\\([{}_#%&$ ,;:!])/g, function (m, c) {
        return ",;:!".indexOf(c) >= 0 ? " " : c
    }).replace(/~/g, " ")
}

function Parser(src) {
    this.toks = tokenize(src)
    this.i = 0
    this.font = null
}

Parser.prototype.peek = function (k) {
    var j = this.i + (k || 0)
    return j < this.toks.length ? this.toks[j] : null
}

Parser.prototype.take = function () {
    var t = this.peek(0)
    this.i++
    return t
}

Parser.prototype.isStop = function (t, stops) {
    if (t === null)
        return false
    if (typeof t === "object")
        return t.cmd === "\\end" && stops.indexOf("\\end") >= 0
    return stops.indexOf(t) >= 0
}

Parser.prototype.list = function (stops) {
    var out = []
    while (true) {
        var t = this.peek(0)
        if (t === null || this.isStop(t, stops))
            break
        if (t === "^" || t === "_") {
            this.take()
            var arg = this.arg()
            var last = out.length ? out[out.length - 1] : null
            if (!last || last.k === "sp" || (t === "^" && last.sup) || (t === "_" && last.sub)) {
                last = { k: "sym", s: "", f: 0, cls: "ord" }
                out.push(last)
            }
            if (t === "^")
                last.sup = arg
            else
                last.sub = arg
            continue
        }
        if (t === "'") {
            this.take()
            var prev = out.length ? out[out.length - 1] : null
            var primes = "′"
            while (this.peek(0) === "'") {
                this.take()
                primes += "′"
            }
            if (prev && !prev.sup) {
                prev.sup = [{ k: "sym", s: primes, f: 0, cls: "ord" }]
                prev.prime = true
            } else {
                out.push({ k: "sym", s: primes, f: 0, cls: "ord" })
            }
            continue
        }
        if (t === "\\limits" || t === "\\nolimits") {
            this.take()
            if (out.length)
                out[out.length - 1].limits = t === "\\limits"
            continue
        }
        this.take()
        var node = this.one(t)
        if (node !== null)
            out.push(node)
    }
    return out
}

Parser.prototype.arg = function () {
    var t = this.peek(0)
    if (t === null)
        return []
    if (t === "{") {
        this.take()
        var l = this.list(["}"])
        this.take()
        return l
    }
    this.take()
    var n = this.one(t)
    return n === null ? [] : [n]
}

Parser.prototype.delim = function () {
    var t = this.take()
    if (t === null)
        return ""
    if (typeof t !== "string")
        return ""
    if (DELIMS[t] !== undefined)
        return DELIMS[t]
    return t.length === 1 ? t : ""
}

Parser.prototype.sym = function (s, cls) {
    return { k: "sym", s: s, f: 0, cls: cls }
}

Parser.prototype.letter = function (ch) {
    var f = this.font
    if (f === "tt")
        return { k: "sym", s: ch, f: 2, cls: "ord" }
    if (f === "rm" || f === "op")
        return { k: "sym", s: ch, f: 0, cls: "ord" }
    return { k: "sym", s: mapLetter(ch, f), f: 0, cls: "ord" }
}

Parser.prototype.one = function (t) {
    if (typeof t === "object") {
        if (t.num !== undefined) {
            var s = t.num
            if (this.font === "bf" || this.font === "bb" || this.font === "sf") {
                var o = ""
                for (var q = 0; q < s.length; q++)
                    o += mapLetter(s[q], this.font)
                s = o
            }
            return { k: "sym", s: s, f: this.font === "tt" ? 2 : 0, cls: "ord" }
        }
        return this.textcmd(t)
    }
    if (t === "{") {
        var body = this.list(["}"])
        this.take()
        var g = { k: "grp", body: body, cls: "ord" }
        if (body.length === 1 && body[0].k === "left" && !body[0].sup && !body[0].sub) {
            g.cl = "open"
            g.cr = "close"
        }
        return g
    }
    if (t === "}" || t === "&" || t === "\\\\")
        return null
    if (t.length > 1 && t[0] === "\\")
        return this.command(t.slice(1))
    if (/^[A-Za-z]$/.test(t))
        return this.letter(t)
    if (GREEK_ITALIC.indexOf(t) >= 0 && this.font === null)
        return { k: "sym", s: mapLetter(t, null), f: 0, cls: "ord" }
    switch (t) {
    case "+": return this.sym("+", "bin")
    case "-": return this.sym("−", "bin")
    case "*": return this.sym("∗", "bin")
    case "=": return this.sym("=", "rel")
    case "<": return this.sym("<", "rel")
    case ">": return this.sym(">", "rel")
    case ":": return this.sym(":", "rel")
    case ",": return this.sym(",", "punct")
    case ";": return this.sym(";", "punct")
    case "(": return this.sym("(", "open")
    case "[": return this.sym("[", "open")
    case ")": return this.sym(")", "close")
    case "]": return this.sym("]", "close")
    case "!": return this.sym("!", "close")
    case "?": return this.sym("?", "close")
    case "|": return this.sym("|", "ord")
    case "~": return { k: "sp", w: 6 }
    case "≤": case "≥": case "≠": case "≈": case "→": case "←": case "⇒": case "∈": case "≡": case "↦":
        return this.sym(t, "rel")
    case "±": case "×": case "÷": case "⋅": case "·": case "∪": case "∩": case "∧": case "∨":
        return this.sym(t === "·" ? "⋅" : t, "bin")
    }
    return this.sym(t, "ord")
}

Parser.prototype.textcmd = function (t) {
    var kind = TEXTCMDS[t.cmd]
    if (kind === "op")
        return { k: "opn", s: unescapeText(t.raw), limits: false, cls: "op" }
    if (kind === "font") {
        var f = { "\\mathrm": "rm", "\\mathit": "it", "\\mathbf": "bf", "\\boldsymbol": "bf", "\\mathbb": "bb", "\\mathcal": "cal",
                  "\\mathscr": "cal", "\\mathtt": "tt", "\\mathsf": "sf", "\\mathfrak": "frak" }[t.cmd]
        var p = new Parser(t.raw)
        p.font = f
        var body = p.list([])
        return { k: "grp", body: body, cls: "ord" }
    }
    if (kind === "env")
        return t.cmd === "\\begin" ? this.env(t.raw.trim()) : null
    return { k: "txt", s: unescapeText(t.raw), f: kind === "tt" ? 2 : kind === "bf" ? 1 : 0, it: kind === "it", cls: "ord" }
}

Parser.prototype.command = function (name) {
    if (SPACES[name] !== undefined)
        return { k: "sp", w: SPACES[name] }
    if (IGNORE[name])
        return null
    if (name === "frac" || name === "dfrac" || name === "tfrac" || name === "cfrac") {
        var num = this.arg()
        var den = this.arg()
        return { k: "frac", num: num, den: den, bar: true, cls: "ord", style: name === "dfrac" ? 0 : name === "tfrac" ? 1 : -1 }
    }
    if (name === "binom" || name === "dbinom" || name === "tbinom" || name === "choose") {
        var n = this.arg()
        var k = this.arg()
        return { k: "frac", num: n, den: k, bar: false, l: "(", r: ")", cls: "ord", style: -1 }
    }
    if (name === "sqrt") {
        var idx = null
        if (this.peek(0) === "[") {
            this.take()
            idx = this.list(["]"])
            this.take()
        }
        return { k: "sqrt", body: this.arg(), idx: idx, cls: "ord" }
    }
    if (name === "left") {
        var l = this.delim()
        var body = this.list(["\\right"])
        var r = ""
        if (this.peek(0) === "\\right") {
            this.take()
            r = this.delim()
        }
        return { k: "left", l: l, r: r, body: body, cls: "inner", cl: "open", cr: "close" }
    }
    if (name === "right")
        return null
    if (BIG[name])
        return { k: "big", s: BIG[name][0], limits: BIG[name][1], cls: "op", integral: !BIG[name][1] }
    if (OPNAMES[name] !== undefined)
        return { k: "opn", s: name, limits: OPNAMES[name] === 1, cls: "op" }
    if (GREEK[name] !== undefined) {
        var gs = GREEK[name]
        var upper = name[0] >= "A" && name[0] <= "Z"
        return { k: "sym", s: upper || this.font === "rm" ? gs : mapLetter(gs, this.font === "bf" ? null : this.font), f: 0, cls: "ord" }
    }
    if (SYMS[name] !== undefined)
        return { k: "sym", s: SYMS[name][0], f: 0, cls: SYMS[name][1] }
    if (name === "overline" || name === "underline" || name === "bar" || name === "hat" || name === "widehat" || name === "tilde" ||
        name === "widetilde" || name === "vec" || name === "dot" || name === "ddot" || name === "check" || name === "breve" ||
        name === "acute" || name === "grave" || name === "overrightarrow")
        return { k: "acc", a: name, body: this.arg(), cls: "ord" }
    if (name === "pmod") {
        var m = this.arg()
        return { k: "grp", body: [{ k: "sp", w: 18 }, this.sym("(", "open"), { k: "txt", s: "mod", f: 0, cls: "ord" }, { k: "sp", w: 6 }].concat(m, [this.sym(")", "close")]), cls: "ord" }
    }
    if (name === "bmod" || name === "mod")
        return { k: "opn", s: "mod", limits: false, cls: "bin" }
    if (name === "substack") {
        var raw = this.arg()
        return { k: "grp", body: raw, cls: "ord" }
    }
    if (name === "color" || name === "textcolor") {
        this.arg()
        return null
    }
    if (name === "phantom" || name === "hphantom" || name === "vphantom") {
        this.arg()
        return null
    }
    if (name === "not") {
        var nx = this.take()
        var base = nx ? this.one(nx) : null
        if (base && base.s === "=")
            return this.sym("≠", "rel")
        if (base && base.s === "∈")
            return this.sym("∉", "rel")
        return base
    }
    if (name === "\\")
        return null
    if (name.length === 1)
        return this.sym(name, "ord")
    return { k: "txt", s: name, f: 0, cls: "ord" }
}

Parser.prototype.env = function (name) {
    var bare = name.replace(/\*$/, "")
    if (bare === "array" && this.peek(0) === "{") {
        this.take()
        this.list(["}"])
        this.take()
    }
    var rows = [[]]
    var cell = []
    while (this.peek(0) !== null) {
        var t = this.peek(0)
        if (typeof t === "object" && t.cmd === "\\end") {
            this.take()
            break
        }
        if (t === "&") {
            this.take()
            rows[rows.length - 1].push(cell)
            cell = []
            continue
        }
        if (t === "\\\\") {
            this.take()
            rows[rows.length - 1].push(cell)
            cell = []
            rows.push([])
            continue
        }
        var part = this.list(["&", "\\\\", "\\end", "}"])
        cell = cell.concat(part)
        if (this.peek(0) === "}")
            this.take()
    }
    rows[rows.length - 1].push(cell)
    rows = rows.filter(function (r) { return r.some(function (c) { return c.length > 0 }) })
    var delims = { pmatrix: ["(", ")"], bmatrix: ["[", "]"], Bmatrix: ["{", "}"], vmatrix: ["|", "|"], Vmatrix: ["‖", "‖"],
                   cases: ["{", ""], dcases: ["{", ""], rcases: ["", "}"] }[bare]
    var align = bare === "cases" || bare === "dcases" || bare === "rcases" ? "l" : bare === "aligned" || bare === "align" || bare === "split" ? "rl" : "c"
    var mat = { k: "mat", rows: rows, align: align, cls: "ord", small: bare === "smallmatrix", cases: align === "l" }
    if (delims)
        return { k: "left", l: delims[0], r: delims[1], body: [mat], cls: "inner", cl: "open", cr: "close" }
    return mat
}

function px(st, sz) {
    return Math.max(5, Math.round(st.base * SIZES[sz === undefined ? st.sz : sz]))
}

function scriptStyle(sz) {
    return sz <= 1 ? 2 : 3
}

function fracStyle(sz) {
    return sz === 0 ? 1 : sz === 1 ? 2 : 3
}

function rule(st) {
    return Math.max(1, Math.round(st.base * 0.05))
}

function metric(s, f) {
    var key = f + "\u0001" + s
    var m = gcache[key]
    if (m === undefined) {
        m = measureFn ? measureFn(s, f) : { w: s.length * 55, a: 70, d: 20 }
        gcache[key] = m
    }
    return m
}

function Row() {
    this.w = 0
    this.a = -1e9
    this.d = -1e9
    this.items = []
}

Row.prototype.add = function (b, dy) {
    dy = dy || 0
    var dx = this.w
    for (var i = 0; i < b.items.length; i++) {
        var it = b.items[i]
        var c = {}
        for (var key in it)
            c[key] = it[key]
        c.x = it.x + dx
        c.y = it.y + dy
        this.items.push(c)
    }
    this.a = Math.max(this.a, b.a - dy)
    this.d = Math.max(this.d, b.d + dy)
    this.w += b.w
}

Row.prototype.place = function (b, dx, dy) {
    var save = this.w
    this.w = dx
    this.add(b, dy)
    this.w = Math.max(save, dx + b.w)
}

Row.prototype.space = function (w) {
    this.w += w
}

Row.prototype.box = function () {
    return { w: this.w, a: this.a < -1e8 ? 0 : this.a, d: this.d < -1e8 ? 0 : this.d, items: this.items }
}

function empty() {
    return { w: 0, a: 0, d: 0, items: [] }
}

function glyph(s, f, size) {
    if (s === "")
        return empty()
    var m = metric(s, f)
    var k = size / 100
    return { w: m.w * k, a: m.a * k, d: m.d * k, items: [{ t: "g", x: 0, y: 0, s: s, px: size, f: f }] }
}

function hrule(x, y, w, h) {
    return { t: "r", x: x, y: y, w: w, h: h }
}

function pathItem(x, y, w, h, d, fill, sw) {
    return { t: "p", x: x, y: y, w: w, h: h, d: d, fill: fill, sw: sw }
}

function n2(v) {
    return Math.round(v * 100) / 100
}

function delimBox(ch, height, depthBelowAxis, st, size) {
    if (ch === "")
        return { w: size * 0.12, a: 0, d: 0, items: [] }
    var g = glyph(ch, 0, size)
    var axis = AXIS * size
    var need = height
    if (need <= (g.a + g.d) * 1.08 || ch === "/")
        return g
    var t = Math.max(1, size * 0.065)
    var H = need
    var top = -(axis + H / 2)
    var W
    var items = []
    var thin = Math.max(1, size * 0.045)
    if (ch === "(" || ch === ")") {
        W = Math.min(size * 0.62, size * 0.3 + H * 0.05)
        var thick = Math.max(1.6, size * 0.1 + H * 0.006)
        var ex = W * 0.86
        var lo = W * 0.16
        var cxo = 2 * lo - ex
        var cxi = 2 * (lo + thick) - ex
        var endw = thick * 0.3
        var d = "M " + n2(ex) + " 0 Q " + n2(cxo) + " " + n2(H / 2) + " " + n2(ex) + " " + n2(H) + " L " + n2(ex - endw) + " " + n2(H) +
                " Q " + n2(cxi) + " " + n2(H / 2) + " " + n2(ex - endw) + " 0 Z"
        if (ch === ")")
            d = mirror(d, W)
        items.push(pathItem(0, top, W, H, d, true, 0))
    } else if (ch === "[" || ch === "]" || ch === "⌊" || ch === "⌋" || ch === "⌈" || ch === "⌉") {
        W = size * 0.42
        var left = ch === "[" || ch === "⌊" || ch === "⌈"
        var bx = left ? W * 0.3 : W * 0.7 - t
        items.push(hrule(bx, top, t, H))
        var hx = left ? bx : W * 0.12
        var hw = W * 0.58
        if (ch === "[" || ch === "]" || ch === "⌈" || ch === "⌉")
            items.push(hrule(hx, top, hw, t))
        if (ch === "[" || ch === "]" || ch === "⌊" || ch === "⌋")
            items.push(hrule(hx, top + H - t, hw, t))
    } else if (ch === "{" || ch === "}") {
        W = Math.min(size * 0.7, size * 0.42 + H * 0.03)
        var x0 = W * 0.85, x1 = W * 0.5, x2 = W * 0.12
        var bd = "M " + n2(x0) + " 0 Q " + n2(x1) + " 0 " + n2(x1) + " " + n2(H * 0.12) + " L " + n2(x1) + " " + n2(H * 0.38) +
                 " Q " + n2(x1) + " " + n2(H * 0.5) + " " + n2(x2) + " " + n2(H * 0.5) + " Q " + n2(x1) + " " + n2(H * 0.5) + " " +
                 n2(x1) + " " + n2(H * 0.62) + " L " + n2(x1) + " " + n2(H * 0.88) + " Q " + n2(x1) + " " + n2(H) + " " + n2(x0) + " " + n2(H)
        if (ch === "}")
            bd = mirror(bd, W)
        items.push(pathItem(0, top, W, H, bd, false, t * 0.95))
    } else if (ch === "|" || ch === "‖") {
        W = ch === "|" ? size * 0.3 : size * 0.48
        if (ch === "|") {
            items.push(hrule(W / 2 - thin / 2, top, thin, H))
        } else {
            items.push(hrule(W * 0.3 - thin / 2, top, thin, H))
            items.push(hrule(W * 0.7 - thin / 2, top, thin, H))
        }
    } else if (ch === "⟨" || ch === "⟩") {
        W = size * 0.45
        var ad = "M " + n2(W * 0.85) + " 0 L " + n2(W * 0.18) + " " + n2(H / 2) + " L " + n2(W * 0.85) + " " + n2(H)
        if (ch === "⟩")
            ad = mirror(ad, W)
        items.push(pathItem(0, top, W, H, ad, false, thin))
    } else {
        var sc = H / Math.max(1, g.a + g.d)
        var big = Math.round(size * sc)
        var gb = glyph(ch, 0, big)
        var shift = -axis - (gb.a - gb.d) / 2
        var rr = new Row()
        rr.add(gb, -shift)
        return rr.box()
    }
    return { w: W, a: -top, d: top + H, items: items }
}

function mirror(d, W) {
    var parts = d.split(" ")
    var out = []
    var expectX = true
    for (var i = 0; i < parts.length; i++) {
        var p = parts[i]
        if (/^[A-Za-z]$/.test(p)) {
            out.push(p)
            expectX = true
            continue
        }
        var v = parseFloat(p)
        if (expectX) {
            out.push(n2(W - v))
            expectX = false
        } else {
            out.push(p)
            expectX = true
        }
    }
    return out.join(" ")
}

function classOf(n, side) {
    if (n.k === "sp")
        return null
    if (side === "l" && n.cl)
        return n.cl
    if (side === "r" && n.cr)
        return n.cr
    return n.cls || "ord"
}

function layoutList(nodes, st) {
    var row = new Row()
    var classes = []
    var prev = null
    var i
    for (i = 0; i < nodes.length; i++) {
        var c = classOf(nodes[i], "l")
        if (c === "bin" && (prev === null || prev === "bin" || prev === "op" || prev === "rel" || prev === "open" || prev === "punct"))
            c = "ord"
        if ((c === "rel" || c === "close" || c === "punct") && prev === "bin") {
            for (var j = classes.length - 1; j >= 0; j--) {
                if (classes[j] !== null) {
                    classes[j] = "ord"
                    break
                }
            }
        }
        classes.push(c)
        if (c !== null)
            prev = nodes[i].cr || c
    }
    var last = null
    var size = px(st)
    for (i = 0; i < nodes.length; i++) {
        var n = nodes[i]
        if (n.k === "sp") {
            row.space(n.w / 18 * size)
            continue
        }
        var cl = classes[i]
        if (last !== null) {
            var sp = (SPACING[last] || {})[cl] || 0
            if (sp && (sp === 1 || st.sz <= 1))
                row.space([0, 3, 4, 5][sp] / 18 * size)
        }
        var b = layoutNode(n, st)
        b = attachScripts(b, n, st)
        row.add(b, 0)
        last = n.cr || cl
    }
    return row.box()
}

function layoutNode(n, st) {
    var size = px(st)
    switch (n.k) {
    case "sym":
        var g = glyph(n.s, n.f, size)
        g.italic = /[\uD835]/.test(n.s) || n.s === "ℎ"
        return g
    case "txt":
        return glyph(n.s, n.f, size)
    case "grp":
        return layoutList(n.body, st)
    case "opn":
        return glyph(n.s, 0, size)
    case "big":
        return bigop(n, st)
    case "frac":
        return frac(n, st)
    case "sqrt":
        return sqrt(n, st)
    case "left":
        return leftright(n, st)
    case "mat":
        return matrix(n, st)
    case "acc":
        return accent(n, st)
    }
    return empty()
}

function bigop(n, st) {
    var size = px(st)
    var scale = st.sz === 0 ? (n.integral ? 1.9 : 1.45) : (n.integral ? 1.3 : 1.1)
    var gsize = Math.round(size * scale)
    var g = glyph(n.s, 0, gsize)
    var axis = AXIS * size
    var shift = -(g.a - g.d) / 2 - axis
    var r = new Row()
    r.add(g, -shift)
    var b = r.box()
    b.italic = n.integral
    return b
}

function frac(n, st) {
    var size = px(st)
    var sz = n.style === 0 ? 1 : n.style === 1 ? 2 : fracStyle(st.sz)
    var inner = { base: st.base, sz: sz }
    var num = layoutList(n.num, inner)
    var den = layoutList(n.den, inner)
    var t = n.bar ? rule(st) : 0
    var axis = AXIS * size
    var display = st.sz === 0 || n.style === 0
    var gap = n.bar ? (display ? 2.6 * t + size * 0.06 : t + size * 0.08) : (display ? size * 0.35 : size * 0.15)
    var numShift = Math.max(display ? 0.68 * size : 0.4 * size, axis + t / 2 + gap + num.d)
    var denShift = Math.max(display ? 0.69 * size : 0.35 * size, -axis + t / 2 + gap + den.a)
    if (!n.bar) {
        var clear = (numShift - num.d) - (den.a - denShift)
        if (clear < gap) {
            numShift += (gap - clear) / 2
            denShift += (gap - clear) / 2
        }
    }
    var pad = size * 0.1
    var w = Math.max(num.w, den.w) + 2 * pad
    var r = new Row()
    r.place(num, (w - num.w) / 2, -numShift)
    r.place(den, (w - den.w) / 2, denShift)
    r.w = w
    if (n.bar)
        r.items.push(hrule(pad * 0.4, -axis - t / 2, w - pad * 0.8, t))
    var box = r.box()
    box.a = Math.max(box.a, numShift + num.a)
    box.d = Math.max(box.d, denShift + den.d)
    if (n.l || n.r) {
        var total = Math.max(box.a - axis, box.d + axis) * 2
        var out = new Row()
        out.add(delimBox(n.l, total, 0, st, size), 0)
        out.add(box, 0)
        out.add(delimBox(n.r, total, 0, st, size), 0)
        return out.box()
    }
    var wrap = new Row()
    wrap.space(size * 0.06)
    wrap.add(box, 0)
    wrap.space(size * 0.06)
    return wrap.box()
}

function sqrt(n, st) {
    var size = px(st)
    var body = layoutList(n.body, st)
    var t = rule(st)
    var bodyA = Math.max(body.a, size * 0.68)
    var bodyD = Math.max(body.d, size * 0.02)
    var clear = t + size * (st.sz === 0 ? 0.16 : 0.1)
    var H = bodyA + bodyD + clear + t
    var rw = Math.min(size * 0.95, size * 0.58 + H * 0.06)
    var lead = 0
    var idx = null
    if (n.idx && n.idx.length) {
        idx = layoutList(n.idx, { base: st.base, sz: 3 })
        lead = Math.max(0, idx.w - rw * 0.55)
    }
    var top = -(bodyA + clear + t)
    var bottom = bodyD
    var pad = size * 0.08
    var x0 = lead
    var r = new Row()
    r.place(body, x0 + rw + size * 0.04, 0)
    var tw = rw + size * 0.04 + body.w + pad
    var Hh = bottom - top
    var thin = "M 0 " + n2(Hh * 0.6) + " L " + n2(rw * 0.2) + " " + n2(Hh * 0.52) + " L " + n2(rw * 0.48) + " " + n2(Hh - t * 0.5) +
               " L " + n2(rw) + " " + n2(t / 2) + " L " + n2(tw) + " " + n2(t / 2)
    r.items.push(pathItem(x0, top, tw, Hh, thin, false, t))
    var heavy = "M " + n2(rw * 0.2) + " " + n2(Hh * 0.52) + " L " + n2(rw * 0.48) + " " + n2(Hh - t * 0.5)
    r.items.push(pathItem(x0, top, tw, Hh, heavy, false, t * 2.1))
    if (idx) {
        var iy = top + Hh * 0.42 - idx.d
        r.place(idx, x0 + rw * 0.55 - idx.w, iy)
    }
    r.w = x0 + tw + size * 0.04
    var box = r.box()
    box.a = Math.max(box.a, -top + t * 0.5)
    box.d = Math.max(box.d, bottom)
    return box
}

function leftright(n, st) {
    var size = px(st)
    var body = layoutList(n.body, st)
    var axis = AXIS * size
    var ext = Math.max(body.a - axis, body.d + axis)
    var total = Math.max(ext * 2 + size * 0.12, size * 0.9)
    var r = new Row()
    r.add(delimBox(n.l, total, 0, st, size), 0)
    r.space(n.l === "" ? 0 : size * 0.03)
    r.add(body, 0)
    r.space(n.r === "" ? 0 : size * 0.03)
    r.add(delimBox(n.r, total, 0, st, size), 0)
    return r.box()
}

function matrix(n, st) {
    var size = px(st)
    var cst = { base: st.base, sz: n.small ? 2 : st.sz }
    var csize = px(cst)
    var rows = []
    var colW = []
    var i, j
    for (i = 0; i < n.rows.length; i++) {
        var r = []
        var a = csize * 0.7, d = csize * 0.28
        for (j = 0; j < n.rows[i].length; j++) {
            var b = layoutList(n.rows[i][j], cst)
            r.push(b)
            a = Math.max(a, b.a)
            d = Math.max(d, b.d)
            colW[j] = Math.max(colW[j] || 0, b.w)
        }
        rows.push({ cells: r, a: a, d: d })
    }
    var colGap = n.align === "rl" ? 0 : n.cases ? csize * 1.0 : csize * 0.9
    var rowGap = csize * (n.cases ? 0.3 : 0.38)
    var H = 0
    for (i = 0; i < rows.length; i++)
        H += rows[i].a + rows[i].d + (i ? rowGap : 0)
    var axis = AXIS * size
    var top = -(axis + H / 2)
    var out = new Row()
    var y = top
    var totalW = 0
    for (j = 0; j < colW.length; j++)
        totalW += colW[j] + (j ? colGap : 0)
    var pad = n.cases ? 0 : csize * 0.15
    for (i = 0; i < rows.length; i++) {
        var base = y + rows[i].a
        var x = pad
        for (j = 0; j < colW.length; j++) {
            var cell = rows[i].cells[j]
            if (cell) {
                var al = n.align === "rl" ? (j % 2 === 0 ? "r" : "l") : n.align
                var dx = al === "l" ? 0 : al === "r" ? colW[j] - cell.w : (colW[j] - cell.w) / 2
                out.place(cell, x + dx, base)
            }
            x += colW[j] + colGap
        }
        y = base + rows[i].d + rowGap
    }
    out.w = totalW + 2 * pad
    var box = out.box()
    box.a = -top
    box.d = top + H
    return box
}

function accent(n, st) {
    var size = px(st)
    var body = layoutList(n.body, st)
    var t = rule(st)
    var r = new Row()
    r.add(body, 0)
    var bodyA = Math.max(body.a, size * 0.45)
    if (n.a === "overline" || n.a === "bar" && body.w > size * 0.7) {
        r.items.push(hrule(0, -(bodyA + 2 * t), body.w, t))
        var b1 = r.box()
        b1.a = Math.max(b1.a, bodyA + 3 * t)
        return b1
    }
    if (n.a === "underline") {
        r.items.push(hrule(0, body.d + 2 * t, body.w, t))
        var b2 = r.box()
        b2.d = Math.max(b2.d, body.d + 3 * t)
        return b2
    }
    if (n.a === "vec" || n.a === "overrightarrow") {
        var w = Math.max(body.w * 0.9, size * 0.45)
        var x0 = (body.w - w) / 2 + size * 0.06
        var y0 = -(bodyA + size * 0.16)
        var aw = size * 0.12
        var vd = "M 0 " + n2(aw) + " L " + n2(w) + " " + n2(aw) + " M " + n2(w - aw) + " 0 L " + n2(w) + " " + n2(aw) + " L " + n2(w - aw) + " " + n2(2 * aw)
        r.items.push(pathItem(x0, y0 - aw, w, 2 * aw, vd, false, Math.max(1, t * 0.9)))
        var b3 = r.box()
        b3.a = Math.max(b3.a, -y0 + aw + t)
        return b3
    }
    var ch = { bar: "¯", hat: "ˆ", widehat: "ˆ", tilde: "˜", widetilde: "˜", dot: "˙", ddot: "¨", check: "ˇ", breve: "˘", acute: "´", grave: "`" }[n.a] || "ˆ"
    var g = glyph(ch, 0, size)
    var gy = -(bodyA + size * 0.08) + g.d
    var skew = body.italic ? size * 0.08 : 0
    r.place(g, (body.w - g.w) / 2 + skew, gy)
    r.w = body.w
    var b4 = r.box()
    return b4
}

function attachScripts(base, n, st) {
    if (!n.sup && !n.sub)
        return base
    var size = px(st)
    var ss = scriptStyle(st.sz)
    var sst = { base: st.base, sz: ss }
    var ssize = px(sst)
    var sup = n.sup ? layoutList(n.sup, sst) : null
    var sub = n.sub ? layoutList(n.sub, sst) : null
    var limits = (n.k === "big" || n.k === "opn") && (n.limits === true) && st.sz === 0
    if (n.k === "big" && n.limits === false)
        limits = false
    if (limits) {
        var w = Math.max(base.w, sup ? sup.w : 0, sub ? sub.w : 0)
        var r = new Row()
        r.place(base, (w - base.w) / 2, 0)
        var gap = size * 0.14
        if (sup)
            r.place(sup, (w - sup.w) / 2, -(base.a + gap + sup.d))
        if (sub)
            r.place(sub, (w - sub.w) / 2, base.d + gap + sub.a)
        r.w = w
        var box = r.box()
        box.a = Math.max(box.a, base.a + (sup ? gap + sup.d + sup.a : 0))
        box.d = Math.max(box.d, base.d + (sub ? gap + sub.a + sub.d : 0))
        return box
    }
    var single = n.k === "sym" || n.k === "txt" || n.k === "opn"
    var u = 0, v = 0
    if (sup) {
        if (n.prime)
            u = Math.max(single ? size * 0.12 : base.a - size * 0.42, size * 0.1)
        else
            u = Math.max(single ? 0 : base.a - size * 0.25, st.sz === 0 ? size * 0.41 : size * 0.36, sup.d + size * 0.11)
    }
    if (sub) {
        v = Math.max(single ? 0 : base.d + size * 0.05, size * 0.15, sub.a - size * 0.35)
        if (sup) {
            var t = rule(st)
            v = Math.max(v, size * 0.25)
            var gapNow = (u - sup.d) - (sub.a - v)
            if (gapNow < 4 * t)
                v += 4 * t - gapNow
        }
    }
    if (n.k === "big" && n.integral) {
        u = Math.max(u, base.a - ssize * 0.6)
        v = Math.max(v, base.d - ssize * 0.3)
    }
    var row = new Row()
    row.add(base, 0)
    var x = base.w
    var italic = base.italic ? size * (n.k === "big" ? 0.18 : 0.05) : 0
    var end = x
    if (sup) {
        row.place(sup, x + italic, -u)
        end = Math.max(end, x + italic + sup.w)
    }
    if (sub) {
        var subX = n.k === "big" && n.integral ? x - size * (st.sz === 0 ? 0.3 : 0.15) : x
        row.place(sub, subX, v)
        end = Math.max(end, subX + sub.w)
    }
    row.w = end + size * 0.04
    return row.box()
}

function layout(src, base, display) {
    var key = base + "|" + (display ? 1 : 0) + "|" + src
    var hit = lcache[key]
    if (hit !== undefined)
        return hit
    var box
    try {
        var p = new Parser(String(src))
        var nodes = p.list([])
        box = layoutList(nodes, { base: base, sz: display ? 0 : 1 })
    } catch (e) {
        box = glyph(String(src), 0, base)
    }
    var out = { w: box.w, a: box.a, d: box.d, glyphs: [], rules: [], paths: [] }
    for (var i = 0; i < box.items.length; i++) {
        var it = box.items[i]
        if (it.t === "g")
            out.glyphs.push(it)
        else if (it.t === "r")
            out.rules.push(it)
        else
            out.paths.push(it)
    }
    if (lcount > 3000) {
        lcache = {}
        lcount = 0
    }
    lcache[key] = out
    lcount++
    return out
}
