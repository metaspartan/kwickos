#!/usr/bin/python3 -I
import hashlib
import json
import os
import queue
import re
import signal
import sys
import threading
import time

try:
    import sympy as sp
    from sympy.parsing.sympy_parser import (
        convert_xor,
        function_exponentiation,
        implicit_application,
        implicit_multiplication,
        parse_expr,
        rationalize,
        standard_transformations,
    )
    from sympy.printing.jscode import jscode
    from sympy.matrices import MatrixBase
    import mpmath
except ImportError:
    sp = None


LINE_TIMEOUT = 4.0
MAX_LATEX = 6000

GREEK = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu", "nu",
         "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon", "phi", "chi", "psi", "omega"]
UNI_GREEK = dict(zip("αβγδεζηθικλμνξοπρστυφχψω", GREEK))
UNI_GREEK.update({"ϕ": "phi", "ϑ": "theta", "ϵ": "epsilon", "Δ": "Delta", "Σ": "Sigma", "Ω": "Omega", "Φ": "Phi", "Γ": "Gamma", "Λ": "Lambda", "Θ": "Theta", "Ψ": "Psi"})
UNICODE = [("×", "*"), ("·", "*"), ("⋅", "*"), ("∙", "*"), ("÷", "/"), ("−", "-"), ("–", "-"), ("√", "sqrt "), ("∛", "cbrt "),
           ("∞", "oo"), ("≤", "<="), ("≥", ">="), ("≠", "!="), ("→", "->"), ("⇒", "->"), ("≔", ":="), ("∫", "int "), ("∑", "sum "),
           ("½", "(1/2)"), ("¼", "(1/4)"), ("¾", "(3/4)"), ("⅓", "(1/3)"), ("⅔", "(2/3)"), (" ", " ")]
SUPERS = "⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺"
SUPER_MAP = dict(zip(SUPERS, "0123456789-+"))
TO_SUPER = str.maketrans("0123456789-+", "⁰¹²³⁴⁵⁶⁷⁸⁹⁻⁺")
CURRENCY_SIGNS = {"$": "USD", "€": "EUR", "£": "GBP", "¥": "JPY", "₹": "INR", "₩": "KRW", "₽": "RUB", "₺": "TRY"}
SPECIAL_TARGETS = {"hex", "hexadecimal", "bin", "binary", "oct", "octal", "sci", "scientific", "%", "percent", "frac", "fraction", "dec", "decimal"}
IDENT = re.compile(r"(?<![\w.])[A-Za-z_][A-Za-z_0-9]*")
ASSIGN = re.compile(r"^([A-Za-z_][A-Za-z_0-9]*)\s*(:=|=)(?![=])\s*(.+)$")
FUNCDEF = re.compile(r"^([A-Za-z][A-Za-z_0-9]*)\s*\(\s*([A-Za-z][A-Za-z_0-9]*(?:\s*,\s*[A-Za-z][A-Za-z_0-9]*)*)\s*\)\s*:?=(?!=)\s*(.+)$")
DERIV = re.compile(r"^d(?:\^\s*(\d+))?\s*/\s*d\s*([A-Za-z][A-Za-z_0-9]*)(?:\s*\^\s*\d+)?\s*(.+)$")
INTEGRAL = re.compile(r"^(?:int|integral|integrate)(?![A-Za-z(])\s*(?:_\s*(\{[^}]*\}|\(?[^\s^(]+\)?)\s*\^\s*(\{[^}]*\}|\(?[^\s(]+\)?))?\s*(.+?)\s*(?:\bd|\s+d)\s*([A-Za-z])\s*$")
LIMIT = re.compile(r"^lim(?:it)?\s*_?\s*\{?\s*([A-Za-z]\w*)\s*->\s*([^}\s]+?)\s*\}?\s+(.+)$")
SOLVE_FOR = re.compile(r"^solve\s+(.+?)\s+for\s+([A-Za-z]\w*(?:\s*,\s*[A-Za-z]\w*)*)\s*$")
CONVERT = re.compile(r"^(.+?)\s+(?:in|to|as|into)\s+(.+)$|^(.+?)\s*->\s*(.+)$")
LABEL = re.compile(r"^([A-Za-z][A-Za-z0-9 '’&/-]*[A-Za-z0-9])\s*:\s+(.+)$")
PERCENT_OF = re.compile(r"(\d+(?:\.\d+)?)\s*%\s*of\s+(.+)$")
PERCENT_ADD = re.compile(r"^(.+?)\s*([+-])\s*(\d+(?:\.\d+)?)\s*%\s*$")
PERCENT = re.compile(r"(\d+(?:\.\d+)?)\s*%")
THOUSANDS = re.compile(r"(?<![\d.,])\d{1,3}(?:,\d{3})+(?:\.\d+)?(?![\d,])")
WORDS = re.compile(r"[A-Za-z]{3,}")
JS_OK = re.compile(r"^[0-9A-Za-z_.\s+\-*/(),<>=!&|?:%]*$")
JS_NAMES = {"Math", "abs", "acos", "acosh", "asin", "asinh", "atan", "atanh", "atan2", "cbrt", "ceil", "cos", "cosh", "exp",
            "expm1", "floor", "hypot", "log", "log10", "log1p", "log2", "max", "min", "pow", "round", "sign", "sin", "sinh",
            "sqrt", "tan", "tanh", "trunc", "PI", "E", "LN2", "LN10", "SQRT2", "SQRT1_2", "LOG2E", "LOG10E", "NaN", "Infinity"}
class LineTimeout(Exception):
    pass


class MathError(Exception):
    pass


class Solutions:
    def __init__(self, symbols, rows, note="", inequality=None):
        self.symbols = symbols
        self.rows = rows
        self.note = note
        self.inequality = inequality
        self.complex = 0


class PlotSpec:
    def __init__(self, items, xrange=None, yrange=None):
        self.items = items
        self.xrange = xrange
        self.yrange = yrange


def have_sympy():
    return sp is not None


def tex_escape(s):
    out = []
    for c in str(s):
        if c in "{}_#%&$":
            out.append("\\" + c)
        elif c == "\\":
            out.append("\\backslash ")
        elif c == "^":
            out.append("\\^{}")
        elif c == "~":
            out.append("\\sim ")
        else:
            out.append(c)
    return "".join(out)


def text_latex(s):
    return "\\text{" + tex_escape(s) + "}"


def split_top(s, seps):
    parts = []
    depth = 0
    cur = []
    for c in s:
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        if depth == 0 and c in seps:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(c)
    parts.append("".join(cur))
    return [p.strip() for p in parts]


def top_equals(s):
    depth = 0
    hits = []
    for i, c in enumerate(s):
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c == "=" and depth == 0:
            prev = s[i - 1] if i else ""
            nxt = s[i + 1] if i + 1 < len(s) else ""
            if prev in "<>!=:" or nxt == "=":
                continue
            hits.append(i)
    return hits


def top_relation(s):
    depth = 0
    i = 0
    while i < len(s):
        c = s[i]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif depth == 0 and c in "<>" and not (c == ">" and i and s[i - 1] == "-"):
            op = s[i:i + 2] if s[i + 1:i + 2] == "=" else c
            return i, op
        i += 1
    return None


def superscripts(s):
    out = []
    i = 0
    while i < len(s):
        if s[i] in SUPER_MAP:
            j = i
            while j < len(s) and s[j] in SUPER_MAP:
                j += 1
            out.append("^(" + "".join(SUPER_MAP[c] for c in s[i:j]) + ")")
            i = j
        else:
            out.append(s[i])
            i += 1
    return "".join(out)


def wrap_matrices(s):
    out = []
    i = 0
    while i < len(s):
        c = s[i]
        if c == "[":
            j = i - 1
            while j >= 0 and s[j] == " ":
                j -= 1
            prev = s[j] if j >= 0 else ""
            if prev and (prev.isalnum() or prev in "_)]"):
                out.append(c)
                i += 1
                continue
            depth = 0
            k = i
            while k < len(s):
                if s[k] == "[":
                    depth += 1
                elif s[k] == "]":
                    depth -= 1
                    if depth == 0:
                        break
                k += 1
            if k >= len(s):
                out.append(c)
                i += 1
                continue
            inner = s[i:k + 1]
            if inner.startswith("[["):
                rows = split_top(inner[1:-1], ",")
                inner = "[" + ", ".join(rows) + "]"
            else:
                inner = "[[" + ", ".join(split_top(inner[1:-1], ",")) + "]]"
            out.append("Matrix(" + inner + ")")
            i = k + 1
            continue
        out.append(c)
        i += 1
    return "".join(out)


def eq_args(s):
    out = []
    i = 0
    for m in re.finditer(r"\bsolve\s*\(", s):
        start = m.end()
        if start < i:
            continue
        depth = 1
        k = start
        while k < len(s) and depth:
            if s[k] == "(":
                depth += 1
            elif s[k] == ")":
                depth -= 1
            k += 1
        if depth:
            break
        args = []
        for a in split_top(s[start:k - 1], ","):
            hits = top_equals(a)
            args.append("Eq(" + a[:hits[0]] + ", " + a[hits[0] + 1:] + ")" if hits else a)
        out.append(s[i:start] + ", ".join(args) + ")")
        i = k
    out.append(s[i:])
    return "".join(out)


def normalize(s):
    for a, b in UNICODE:
        s = s.replace(a, b)
    for a, b in UNI_GREEK.items():
        s = s.replace(a, " " + b + " " if a not in "π" else " pi ")
    s = superscripts(s)
    s = s.replace("°C", " degC").replace("°F", " degF").replace("℃", " degC").replace("℉", " degF")
    s = re.sub(r"(\d+(?:\.\d+)?)\s*°", r"(\1*pi/180)", s)
    s = re.sub(r"\b0[xX]([0-9a-fA-F]+)\b", lambda m: str(int(m.group(1), 16)), s)
    s = re.sub(r"\b0[bB]([01]+)\b", lambda m: str(int(m.group(1), 2)), s)
    s = re.sub(r"\b0[oO]([0-7]+)\b", lambda m: str(int(m.group(1), 8)), s)
    for sign, code in CURRENCY_SIGNS.items():
        s = re.sub(re.escape(sign) + r"\s*(\d[\d,]*(?:\.\d+)?)", r"\1 " + code, s)
    if not re.search(r"[(\[]", s):
        s = THOUSANDS.sub(lambda m: m.group(0).replace(",", ""), s)
    m = PERCENT_OF.search(s)
    if m:
        s = s[:m.start()] + "(" + m.group(1) + "/100)*(" + m.group(2) + ")"
    m = PERCENT_ADD.match(s)
    if m and "%" not in m.group(1):
        s = "(" + m.group(1) + ")*(1" + m.group(2) + m.group(3) + "/100)"
    s = PERCENT.sub(r"(\1/100)", s)
    s = re.sub(r"\^\s*T\b", ".T", s)
    s = wrap_matrices(s)
    s = eq_args(s)
    s = re.sub(r"\s+", " ", s).strip()
    return s


class TexReader:
    FUNCS = {"sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "coth", "arcsin", "arccos", "arctan",
             "ln", "log", "exp", "det", "gcd", "max", "min", "arg", "deg"}
    SYMBOLS = {"pi": "pi", "infty": "oo", "infinity": "oo", "cdot": "*", "times": "*", "ast": "*", "div": "/", "le": "<=",
               "leq": "<=", "ge": ">=", "geq": ">=", "ne": "!=", "neq": "!=", "to": "->", "rightarrow": "->", "pm": "+",
               "lt": "<", "gt": ">", "%": "%", "colon": ":", "coloneqq": ":=", "approx": "=", "equiv": "=", "mid": "|"}
    SPACES = {",", ";", "!", ":", " ", "quad", "qquad", "left", "right", "big", "Big", "bigg", "Bigg", "displaystyle",
              "textstyle", "limits", "nolimits", "middle", "bigl", "bigr", "Bigl", "Bigr"}
    OPS = set("+-*/=<>!,;:")

    def __init__(self, s):
        self.toks = self.tokenize(s)
        self.i = 0

    @staticmethod
    def tokenize(s):
        toks = []
        i = 0
        while i < len(s):
            c = s[i]
            if c == "\\":
                m = re.match(r"\\([A-Za-z]+)|\\(.)", s[i:])
                if m and m.group(1):
                    toks.append("\\" + m.group(1))
                    i += len(m.group(0))
                    while i < len(s) and s[i] == " ":
                        i += 1
                    continue
                if m:
                    toks.append("\\" + m.group(2))
                    i += 2
                    continue
                i += 1
                continue
            if c.isspace():
                i += 1
                continue
            if c.isdigit() or (c == "." and i + 1 < len(s) and s[i + 1].isdigit()):
                m = re.match(r"\d*\.?\d+", s[i:])
                toks.append(m.group(0))
                i += len(m.group(0))
                continue
            toks.append(c)
            i += 1
        return toks

    def peek(self, k=0):
        j = self.i + k
        return self.toks[j] if j < len(self.toks) else None

    def take(self):
        t = self.peek()
        self.i += 1
        return t

    def group(self):
        t = self.peek()
        if t == "{":
            self.take()
            inner = self.seq(("}",))
            self.take()
            return inner
        if t is None:
            return ""
        return self.join([self.atom()])

    def raw_group(self):
        if self.peek() != "{":
            t = self.take()
            return t or ""
        self.take()
        depth = 1
        out = []
        while self.peek() is not None:
            t = self.take()
            if t == "{":
                depth += 1
            elif t == "}":
                depth -= 1
                if depth == 0:
                    break
            out.append(t[1:] if t.startswith("\\") and len(t) == 2 else t)
        return "".join(out)

    def script_arg(self):
        t = self.peek()
        if t == "{":
            return self.group()
        t = self.take()
        if t is None:
            return ""
        if t.startswith("\\"):
            name = t[1:]
            if name in self.SYMBOLS:
                return self.SYMBOLS[name]
            return name
        return t

    def join(self, pieces):
        out = []
        prev_atom = False
        for kind, text in pieces:
            if kind == "atom" and prev_atom:
                out.append("*")
            out.append(text)
            prev_atom = kind == "atom"
        return " ".join(out)

    CLOSERS = ("}", ")", "]", "\\right", "&", "\\\\", "\\end", "\\}", "\\rfloor", "\\rceil")

    def seq(self, stops=(), term=False):
        pieces = []
        if term:
            stops = tuple(stops) + self.CLOSERS
        while True:
            t = self.peek()
            if t is None or t in stops:
                break
            if term and pieces and t in ("+", "-", "=", "<", ">", "\\le", "\\ge", "\\leq", "\\geq", "\\ne", ",", ";"):
                break
            if term and t == "d" and self.peek(1) is not None and len(self.peek(1)) == 1 and self.peek(1).isalpha() and (self.peek(2) is None or self.peek(2) in ("+", "-", "=", "}", ")", "\\right", ",")):
                break
            p = self.item(pieces)
            if p is not None:
                pieces.append(p)
        return self.join(pieces)

    def scripts(self, base):
        while self.peek() in ("^", "_", "'"):
            t = self.take()
            if t == "'":
                base = ("atom", base[1] + "'")
            elif t == "^":
                if self.peek() == "\\circ" or (self.peek() == "{" and self.peek(1) == "\\circ"):
                    self.raw_group() if self.peek() == "{" else self.take()
                    base = ("atom", "(" + base[1] + "*pi/180)")
                else:
                    base = ("atom", base[1] + "**(" + self.script_arg() + ")")
            else:
                sub = self.raw_group()
                base = ("atom", base[1] + "_" + re.sub(r"\W", "", sub))
        return base

    def func_arg(self):
        if self.peek() in ("(", "\\left"):
            return self.atom()[1]
        if self.peek() == "{":
            return "(" + self.group() + ")"
        return "(" + self.seq((), term=True) + ")"

    def atom(self):
        t = self.take()
        if t is None:
            return ("atom", "")
        if t == "\\left":
            return self.atom()
        if t in ("(", "[", "\\{", "\\lbrace", "\\langle"):
            close = {"(": ")", "[": "]", "\\{": "\\}", "\\lbrace": "\\rbrace", "\\langle": "\\rangle"}[t]
            inner = self.seq((close, "\\right"))
            if self.peek() == "\\right":
                self.take()
            if self.peek() is not None and self.peek() in (")", "]", "\\}", "\\rbrace", "\\rangle", "."):
                self.take()
            return self.scripts(("atom", "(" + inner + ")"))
        if t in ("|", "\\vert", "\\lvert"):
            inner = self.seq(("|", "\\vert", "\\rvert", "\\right"))
            if self.peek() == "\\right":
                self.take()
            self.take()
            return self.scripts(("atom", "Abs(" + inner + ")"))
        if t == "{":
            inner = self.seq(("}",))
            self.take()
            return self.scripts(("atom", "(" + inner + ")"))
        if re.match(r"^\d*\.?\d+$", t):
            return self.scripts(("atom", t))
        if len(t) == 1 and t.isalpha():
            return self.scripts(("atom", t))
        if t.startswith("\\"):
            name = t[1:]
            if name in ("frac", "dfrac", "tfrac", "cfrac"):
                num = self.group()
                den = self.group()
                dm = re.match(r"^d\s*(?:\*\*\s*\((\d+)\))?$", num.replace(" ", "")) if num else None
                vm = re.match(r"^d\s*\*?\s*([A-Za-z])(?:\s*\*\*\s*\(\d+\))?$", den.replace(" ", ""))
                if dm and vm:
                    order = dm.group(1) or "1"
                    body = self.seq((), term=True)
                    return ("atom", "diff(" + (body or "0") + ", " + vm.group(1) + ", " + order + ")")
                return self.scripts(("atom", "((" + num + ")/(" + den + "))"))
            if name == "binom":
                n = self.group()
                k = self.group()
                return ("atom", "binomial(" + n + ", " + k + ")")
            if name == "sqrt":
                idx = None
                if self.peek() == "[":
                    self.take()
                    idx = self.seq(("]",))
                    self.take()
                body = self.group()
                return self.scripts(("atom", "root(" + body + ", " + idx + ")" if idx else "sqrt(" + body + ")"))
            if name in ("mathrm", "text", "textrm", "mathit", "operatorname", "mathbf", "textit", "mathsf", "mbox"):
                word = re.sub(r"[^\w]", "", self.raw_group())
                if word in self.FUNCS or word in ("asin", "acos", "atan", "sinh", "cosh", "tanh", "sign", "erf", "re", "im"):
                    return self.call(word)
                return self.scripts(("atom", word or "1"))
            if name in self.FUNCS:
                return self.call(name)
            if name in ("int", "iint", "oint"):
                return self.integral()
            if name in ("sum", "prod"):
                return self.bigop("summation" if name == "sum" else "product")
            if name == "lim":
                return self.limit()
            if name in ("lfloor", "lceil"):
                close = "\\rfloor" if name == "lfloor" else "\\rceil"
                inner = self.seq((close, "\\right"))
                if self.peek() == "\\right":
                    self.take()
                self.take()
                return self.scripts(("atom", ("floor(" if name == "lfloor" else "ceiling(") + inner + ")"))
            if name == "begin":
                return self.environment()
            if name in GREEK or name in ("Gamma", "Delta", "Theta", "Lambda", "Xi", "Pi", "Sigma", "Phi", "Psi", "Omega", "varphi", "vartheta", "varepsilon"):
                word = {"varphi": "phi", "vartheta": "theta", "varepsilon": "epsilon"}.get(name, name)
                return self.scripts(("atom", word))
            if name in ("infty", "pi", "e"):
                return self.scripts(("atom", self.SYMBOLS.get(name, name)))
            if name in self.SYMBOLS:
                return ("op", self.SYMBOLS[name])
            if name in self.SPACES or name in ("right",):
                return None
            if name in ("{", "}"):
                return ("op", "(" if name == "{" else ")")
            if name == "circ":
                return ("op", "*pi/180")
            return ("atom", name)
        if t in self.OPS or t in ")]":
            return ("op", t)
        if t == "&" or t == "\\\\":
            return None
        return ("atom", t) if t.isalnum() else None

    def item(self, pieces):
        t = self.peek()
        if t in ("\\right",):
            self.take()
            if self.peek() is not None:
                self.take()
            return None
        if t in self.OPS or t in (")", "]"):
            self.take()
            if t == "!" and pieces:
                kind, text = pieces.pop()
                return (kind, text + "!")
            return ("op", t)
        if t == "^" or t == "_":
            if pieces:
                kind, text = pieces.pop()
                return self.scripts((kind, text))
            self.take()
            self.group()
            return None
        return self.atom()

    def call(self, name):
        power = None
        base = None
        while self.peek() in ("^", "_"):
            t = self.take()
            if t == "^":
                power = self.script_arg()
            else:
                base = self.script_arg()
        arg = self.func_arg()
        name = {"arcsin": "asin", "arccos": "acos", "arctan": "atan"}.get(name, name)
        if name == "log" and base:
            text = "log(" + arg + ", " + base + ")"
        else:
            text = name + "(" + arg + ")"
        if power:
            text = "(" + text + ")**(" + power + ")"
        return ("atom", text)

    def limits(self):
        lo = hi = None
        while self.peek() in ("_", "^", "\\limits", "\\nolimits"):
            t = self.take()
            if t == "_":
                lo = self.script_arg()
            elif t == "^":
                hi = self.script_arg()
        return lo, hi

    def integral(self):
        lo, hi = self.limits()
        start = self.i
        pieces = []
        var = None
        while self.peek() is not None and self.peek() not in ("}", "&", "\\\\", "=", "\\right"):
            if self.peek() == "d" and self.peek(1) is not None and len(self.peek(1)) == 1 and self.peek(1).isalpha():
                after = self.peek(2)
                if after is None or after in ("+", "-", "=", "}", ")", "\\right", ",", "\\,", "\\;"):
                    self.take()
                    var = self.take()
                    break
            p = self.item(pieces)
            if p is not None:
                pieces.append(p)
        if var is None:
            self.i = start
            return ("atom", "integrate(" + self.join(pieces) + ")")
        body = self.join(pieces) or "1"
        if lo is not None and hi is not None:
            return ("atom", "integrate(" + body + ", (" + var + ", " + lo + ", " + hi + "))")
        return ("atom", "integrate(" + body + ", " + var + ")")

    def bigop(self, fn):
        lo, hi = self.limits()
        body = self.seq((), term=True)
        if lo and "=" in lo and hi:
            var, start = lo.split("=", 1)
            return ("atom", fn + "(" + body + ", (" + var.strip() + ", " + start.strip() + ", " + hi + "))")
        return ("atom", fn + "(" + body + ")")

    def limit(self):
        lo, _ = self.limits()
        body = self.seq((), term=True)
        if lo and "->" in lo:
            var, to = lo.split("->", 1)
            to = to.strip()
            direction = "+-"
            if to.endswith("+") or to.endswith("**(+)"):
                direction = "+"
                to = to.rstrip("+").replace("**(", "").rstrip(")") if "**(" in to else to.rstrip("+")
            elif to.endswith("-") or to.endswith("**(-)"):
                direction = "-"
                to = to.rstrip("-").replace("**(", "").rstrip(")") if "**(" in to else to.rstrip("-")
            return ("atom", "limit(" + body + ", " + var.strip() + ", " + (to or "0") + ", '" + direction + "')")
        return ("atom", "limit(" + body + ")")

    def environment(self):
        env = self.raw_group()
        rows = [[]]
        cell = []
        while self.peek() is not None:
            if self.peek() == "\\end":
                self.take()
                self.raw_group()
                break
            if self.peek() == "&":
                self.take()
                rows[-1].append(self.join(cell))
                cell = []
                continue
            if self.peek() == "\\\\":
                self.take()
                rows[-1].append(self.join(cell))
                cell = []
                rows.append([])
                continue
            p = self.item(cell)
            if p is not None:
                cell.append(p)
        rows[-1].append(self.join(cell))
        rows = [r for r in rows if any(x.strip() for x in r)]
        body = "Matrix([" + ", ".join("[" + ", ".join(x or "0" for x in r) + "]" for r in rows) + "])"
        if env.startswith("vmatrix"):
            body = "det(" + body + ")"
        return ("atom", body)


def latex_to_text(s):
    s = s.strip()
    if s.startswith("$$") and s.endswith("$$") and len(s) > 4:
        s = s[2:-2]
    elif s.startswith("$") and s.endswith("$") and len(s) > 2:
        s = s[1:-1]
    if s.startswith("\\[") and s.endswith("\\]"):
        s = s[2:-2]
    r = TexReader(s)
    out = r.seq(())
    out = out.replace("* *", "**").replace("- >", "->").replace("< =", "<=").replace("> =", ">=").replace("! =", "!=").replace(": =", ":=")
    return re.sub(r"\s+", " ", out).strip()


def split_comment(s):
    m = re.search(r"\s(//|#)\s?(.*)$", s)
    if m:
        return s[:m.start()].rstrip(), m.group(2).strip()
    return s, ""


def fmt_mpf(x, digits):
    s = mpmath.nstr(x, digits, min_fixed=-5, max_fixed=15, strip_zeros=True)
    if s.endswith(".0"):
        s = s[:-2]
    return s


def fmt_number(v, digits):
    v = sp.N(v, max(digits, 2) + 5)
    re_part, im_part = v.as_real_imag()
    def one(x):
        with mpmath.workdps(digits + 10):
            return fmt_mpf(mpmath.mpf(sp.Float(x, digits + 8)._to_mpmath(mpmath.mp.prec)), digits)
    r = one(re_part) if re_part != 0 or im_part == 0 else ""
    if im_part == 0:
        return r
    i = one(abs(im_part))
    sign = "-" if im_part < 0 else "+"
    if not r:
        return ("-" if im_part < 0 else "") + ("" if i == "1" else i) + "i"
    return r + " " + sign + " " + ("" if i == "1" else i) + "i"


def sci_string(v, digits):
    v = sp.N(v, digits + 10)
    if v == 0:
        return "0"
    if not v.is_real:
        raise MathError("scientific notation needs a real number")
    with mpmath.workdps(digits + 10):
        x = mpmath.mpf(str(v))
        e = int(mpmath.floor(mpmath.log10(abs(x))))
        m = x / mpmath.mpf(10) ** e
        if abs(m) >= 10:
            m /= 10
            e += 1
        mant = mpmath.nstr(m, digits, min_fixed=-1, max_fixed=3, strip_zeros=True)
    if mant.endswith(".0"):
        mant = mant[:-2]
    return mant + "e" + ("+" if e >= 0 else "-") + str(abs(e))


def number_latex(text):
    def sci(m):
        e = int(m.group(2))
        return m.group(1) + " \\times 10^{" + str(e) + "}"
    t = re.sub(r"(-?[\d.]+)e([+-]?\d+)", sci, text)
    t = re.sub(r"(\d)i\b", r"\1\\,i", t)
    return t.replace("i", "i").replace("-", "-")


def number_unicode(text):
    return re.sub(r"(-?[\d.]+)e([+-]?\d+)", lambda m: m.group(1) + "×10" + str(int(m.group(2))).translate(TO_SUPER), text)


def plain_of(v):
    if isinstance(v, MatrixBase):
        return sp.sstr(v.tolist()).replace("**", "^")
    return sp.sstr(v).replace("**", "^")


def unicode_of_plain(s):
    s = re.sub(r"\^\((-?\d+)\)", lambda m: m.group(1).translate(TO_SUPER), s)
    s = re.sub(r"\^(-?\d+)", lambda m: m.group(1).translate(TO_SUPER), s)
    s = re.sub(r"\bsqrt\(", "√(", s)
    s = re.sub(r"\bpi\b", "π", s)
    s = re.sub(r"\boo\b", "∞", s)
    s = re.sub(r"\bI\b", "i", s)
    s = re.sub(r"\bE\b", "e", s)
    for name, ch in (("alpha", "α"), ("beta", "β"), ("theta", "θ"), ("lambda", "λ"), ("mu", "μ"), ("sigma", "σ"), ("omega", "ω"), ("phi", "φ"), ("delta", "δ"), ("epsilon", "ε"), ("tau", "τ"), ("rho", "ρ")):
        s = re.sub(r"\b" + name + r"\b", ch, s)
    s = s.replace("*", "·").replace(" - ", " − ")
    return s


class Settings:
    def __init__(self, d=None):
        d = d or {}
        self.exact = bool(d.get("exact", True))
        digits = d.get("digits", 10)
        try:
            digits = int(digits)
        except (TypeError, ValueError):
            digits = 10
        self.digits = max(2, min(digits, 60))
        self.angle = "deg" if d.get("angle") == "deg" else "rad"

    def key(self):
        return (self.exact, self.digits, self.angle)


class Engine:
    def __init__(self):
        self.cache = {}
        self.last = None
        self.angle = "rad"
        self.g = self.make_globals() if sp is not None else {}
        self.g_shown = self.make_shown() if sp is not None else {}

    def make_shown(self):
        import inspect
        g = dict(self.g)
        for k, v in self.g.items():
            if k.startswith("__"):
                continue
            if inspect.isfunction(v) or inspect.ismethod(v):
                g[k] = sp.Function(k)

        def ranged(cls):
            def f(body, *args, **kw):
                body = sp.sympify(body)
                if len(args) == 3 and isinstance(args[0], sp.Symbol):
                    return cls(body, (args[0], args[1], args[2]))
                if not args:
                    return cls(body, self.pick_var(body))
                return cls(body, *args)
            return f

        def derivative(f, *args, **kw):
            f = sp.sympify(f)
            if not args:
                return sp.Derivative(f, self.pick_var(f))
            if len(args) == 1 and isinstance(args[0], (int, sp.Integer)):
                return sp.Derivative(f, (self.pick_var(f), int(args[0])))
            return sp.Derivative(f, *args)

        def limit(f, x=None, a=0, d="+-", **kw):
            f = sp.sympify(f)
            d = str(d) if str(d) in ("+", "-", "+-") else "+-"
            return sp.Limit(f, x if x is not None else self.pick_var(f), a, d)

        for k in ("integrate", "integral", "int"):
            g[k] = ranged(sp.Integral)
        for k in ("sum", "summation"):
            g[k] = ranged(sp.Sum)
        g["product"] = ranged(sp.Product)
        g["sqrt"] = lambda x, **kw: sp.Pow(x, sp.Rational(1, 2), evaluate=False)
        g["factorial"] = lambda n, **kw: sp.factorial(n, evaluate=False)
        g["diff"] = g["derivative"] = derivative
        g["limit"] = g["lim"] = limit
        return g

    def make_globals(self):
        g = {}
        exec("from sympy import *", g)
        for k in ("N", "S", "E", "I", "O", "Q", "C", "beta", "plot", "pprint", "init_printing", "var", "test", "symbols",
                  "pprint_use_unicode", "preview", "print_latex", "latex", "lambdify", "evaluate", "srepr", "sympify",
                  "parse_expr", "exec", "eval", "open", "Lambda", "interactive_traversal", "rv", "lerchphi"):
            g.pop(k, None)
        g["__builtins__"] = {}
        g["Lambda"] = sp.Lambda
        g["e"] = sp.E
        g["i"] = sp.I
        g["oo"] = sp.oo
        g["inf"] = sp.oo
        g["infinity"] = sp.oo
        g["ln"] = sp.log
        g["arcsin"] = sp.asin
        g["arccos"] = sp.acos
        g["arctan"] = sp.atan
        g["arcsinh"] = sp.asinh
        g["arccosh"] = sp.acosh
        g["arctanh"] = sp.atanh
        g["abs"] = sp.Abs
        g["max"] = sp.Max
        g["min"] = sp.Min
        g["mod"] = sp.Mod
        g["ceil"] = sp.ceiling
        g["conj"] = sp.conjugate
        g["choose"] = sp.binomial
        g["nCr"] = sp.binomial
        g["nPr"] = lambda n, k: sp.factorial(n) / sp.factorial(n - k)
        g["log10"] = lambda x: sp.log(x, 10)
        g["log2"] = lambda x: sp.log(x, 2)
        g["root"] = lambda x, n=2: sp.root(x, n)
        g["cbrt"] = sp.cbrt
        g["round"] = self.f_round
        g["sum"] = self.f_sum
        g["summation"] = self.f_sum
        g["product"] = self.f_product
        g["integrate"] = self.f_integrate
        g["integral"] = self.f_integrate
        g["int"] = self.f_integrate
        g["diff"] = self.f_diff
        g["derivative"] = self.f_diff
        g["limit"] = self.f_limit
        g["lim"] = self.f_limit
        g["solve"] = self.f_solve
        g["det"] = lambda m: sp.Matrix(m).det()
        g["inv"] = lambda m: sp.Matrix(m).inv()
        g["inverse"] = lambda m: sp.Matrix(m).inv()
        g["transpose"] = lambda m: sp.Matrix(m).T
        g["rank"] = lambda m: sp.Matrix(m).rank()
        g["trace"] = lambda m: sp.Matrix(m).trace()
        g["rref"] = lambda m: sp.Matrix(m).rref()[0]
        g["eigenvals"] = lambda m: sp.Matrix(m).eigenvals()
        g["eigenvalues"] = g["eigenvals"]
        g["eigenvects"] = lambda m: sp.Matrix(m).eigenvects()
        g["eigenvectors"] = g["eigenvects"]
        g["nullspace"] = lambda m: sp.Matrix(m).nullspace()
        g["dot"] = lambda a, b: sp.Matrix(a).dot(sp.Matrix(b))
        g["cross"] = lambda a, b: sp.Matrix(a).cross(sp.Matrix(b))
        g["norm"] = lambda a: sp.Matrix(a).norm()
        g["identity"] = sp.eye
        g["matrix"] = sp.Matrix
        g["mean"] = lambda *a: sp.Add(*self.flat(a)) / len(self.flat(a))
        g["median"] = self.f_median
        g["stdev"] = self.f_stdev
        g["deg"] = lambda x: x * 180 / sp.pi
        g["rad"] = lambda x: x * sp.pi / 180
        return g

    @staticmethod
    def flat(args):
        out = []
        for a in args:
            if isinstance(a, (list, tuple)):
                out.extend(Engine.flat(a))
            elif isinstance(a, MatrixBase):
                out.extend(list(a))
            else:
                out.append(sp.sympify(a))
        return out

    def f_median(self, *a):
        v = sorted(self.flat(a), key=lambda x: float(x))
        n = len(v)
        return v[n // 2] if n % 2 else (v[n // 2 - 1] + v[n // 2]) / 2

    def f_stdev(self, *a):
        v = self.flat(a)
        m = sp.Add(*v) / len(v)
        return sp.sqrt(sp.Add(*[(x - m) ** 2 for x in v]) / (len(v) - 1))

    def f_round(self, x, n=0):
        x = sp.N(x, 30)
        q = sp.Integer(10) ** int(n)
        r = sp.floor(x * q + sp.Rational(1, 2)) / q
        return r if n > 0 else sp.Integer(r)

    @staticmethod
    def pick_var(expr, prefer=None):
        syms = sorted(getattr(expr, "free_symbols", set()), key=lambda s: s.name)
        if prefer is not None:
            return prefer
        for name in ("x", "y", "z", "t", "n", "k", "theta"):
            for s in syms:
                if s.name == name:
                    return s
        if syms:
            return syms[0]
        return sp.Symbol("x")

    def ranged(self, fn, f, args):
        if len(args) == 3 and isinstance(args[0], sp.Symbol):
            return fn(f, (args[0], args[1], args[2]))
        if not args:
            return fn(f, self.pick_var(sp.sympify(f)))
        return fn(f, *args)

    def f_integrate(self, f, *args):
        return self.ranged(sp.integrate, f, args)

    def f_sum(self, *args):
        if len(args) >= 2 and (isinstance(args[1], tuple) or isinstance(args[1], sp.Symbol)):
            return self.ranged(sp.summation, args[0], args[1:])
        return sp.Add(*self.flat(args))

    def f_product(self, *args):
        if len(args) >= 2 and (isinstance(args[1], tuple) or isinstance(args[1], sp.Symbol)):
            return self.ranged(sp.product, args[0], args[1:])
        return sp.Mul(*self.flat(args))

    def f_diff(self, f, *args):
        f = sp.sympify(f)
        if not args:
            return sp.diff(f, self.pick_var(f))
        if len(args) == 1 and isinstance(args[0], (int, sp.Integer)):
            return sp.diff(f, self.pick_var(f), int(args[0]))
        return sp.diff(f, *args)

    def f_limit(self, f, *args):
        f = sp.sympify(f)
        if not args:
            return sp.limit(f, self.pick_var(f), 0)
        if len(args) == 1:
            return sp.limit(f, self.pick_var(f), args[0])
        if len(args) == 2:
            return self.limit_both(f, args[0], args[1])
        return sp.limit(f, args[0], args[1], str(args[2]))

    @staticmethod
    def limit_both(f, x, a):
        try:
            return sp.limit(f, x, a, "+-")
        except ValueError:
            return sp.nan

    def f_solve(self, *args):
        eqs = []
        syms = []
        for a in args:
            if isinstance(a, (list, tuple)):
                for b in a:
                    (syms if isinstance(b, sp.Symbol) and eqs else eqs).append(b)
            elif isinstance(a, sp.Symbol) and eqs:
                syms.append(a)
            else:
                eqs.append(a)
        return self.solve_eqs(eqs, syms or None)

    def solve_eqs(self, eqs, syms=None):
        eqs = [e if isinstance(e, (sp.Equality, sp.core.relational.Relational)) or e is sp.true or e is sp.false else sp.Eq(e, 0) for e in eqs]
        if any(isinstance(e, sp.core.relational.Relational) and not isinstance(e, sp.Equality) for e in eqs):
            free = set().union(*[e.free_symbols for e in eqs])
            var = syms[0] if syms else self.pick_var(sp.Add(*[sp.Symbol(s.name) for s in free]) if free else sp.Symbol("x"))
            try:
                red = sp.reduce_inequalities(eqs, [var])
            except (NotImplementedError, TypeError, ValueError) as e:
                raise MathError("can't solve this inequality") from e
            return Solutions([var], [], inequality=red)
        free = set()
        for e in eqs:
            if e is sp.true or e is sp.false:
                continue
            free |= e.free_symbols
        if not free:
            ok = all(e is sp.true or (e is not sp.false and isinstance(e, sp.Equality) and sp.simplify(e.lhs - e.rhs) == 0) for e in eqs)
            return Solutions([], [], note="true" if ok else "false")
        if syms is None:
            if len(eqs) == 1:
                syms = [self.pick_var(sp.Add(*free))]
            else:
                syms = sorted(free, key=lambda s: s.name)[:max(len(eqs), 1)]
        try:
            rows = sp.solve(eqs, syms, dict=True)
        except NotImplementedError:
            rows = None
        if rows is None or (not rows and len(eqs) == 1 and len(syms) == 1):
            numeric = self.numeric_roots(eqs[0], syms[0])
            if numeric:
                return Solutions(syms, [{syms[0]: r} for r in numeric], note="numeric")
            if rows is None:
                raise MathError("no closed-form solution found")
        if not rows:
            if len(eqs) == 1 and sp.simplify(eqs[0].lhs - eqs[0].rhs) == 0:
                return Solutions(syms, [], note="identity")
            return Solutions(syms, [], note="none")
        real = [r for r in rows if not any(sp.sympify(v).has(sp.I) for v in r.values())]
        sol = Solutions(syms, real if real else rows)
        sol.complex = len(rows) - len(real) if real else 0
        return sol

    @staticmethod
    def numeric_roots(eq, x):
        f = eq.lhs - eq.rhs
        if f.free_symbols - {x}:
            return []
        found = []
        for start in (0, 1, -1, 2, -2, 5, -5, 10, -10, 0.5):
            try:
                r = sp.nsolve(f, x, start, prec=20)
            except (ValueError, ZeroDivisionError, TypeError, NotImplementedError):
                continue
            if r.is_real is False or abs(sp.im(r)) > 1e-12:
                continue
            r = sp.re(r)
            if all(abs(r - q) > 1e-9 for q in found):
                found.append(r)
        return sorted(found, key=lambda v: float(v))

    def is_quantity(self, v):
        return False

    def unit_names(self, s, env):
        return None

    def present(self, v, st, prefer_decimal=False):
        if isinstance(v, Solutions):
            return self.present_solutions(v, st)
        if isinstance(v, bool) or v is sp.true or v is sp.false:
            word = "true" if v in (True, sp.true) else "false"
            return {"latex": text_latex(word), "text": word, "unicode": word}
        if isinstance(v, dict):
            v = sp.Dict(v)
        out = {}
        numeric = isinstance(v, sp.Basic) and not isinstance(v, MatrixBase) and getattr(v, "is_number", False) and not v.has(sp.oo, -sp.oo, sp.zoo, sp.nan)
        if numeric:
            try:
                decimal = fmt_number(v, st.digits)
            except (TypeError, ValueError, AttributeError):
                decimal = None
                numeric = False
        exact_latex = self.safe_latex(v)
        plain = plain_of(v) if isinstance(v, (sp.Basic, MatrixBase)) else str(v)
        if numeric:
            is_int = v.is_Integer
            long_int = is_int and len(str(abs(int(v)))) > 30
            show_decimal = (not st.exact) or prefer_decimal or long_int
            same = (is_int and not long_int) or v.is_Float
            if not same and v.is_Rational and re.match(r"^-?\d+(\.\d+)?$", decimal):
                same = sp.Rational(decimal) == v
            if show_decimal:
                out["latex"] = number_latex(decimal)
                out["text"] = decimal
                out["unicode"] = number_unicode(decimal)
                if not same and not prefer_decimal:
                    if not long_int:
                        out["alt"] = exact_latex
                    out["exact"] = plain
            else:
                out["latex"] = exact_latex
                out["text"] = plain
                out["unicode"] = unicode_of_plain(plain)
                if not same:
                    out["approx"] = number_latex(decimal)
            out["decimal"] = decimal
            return out
        if not st.exact and isinstance(v, (sp.Basic, MatrixBase)):
            try:
                w = v.evalf(st.digits)
                out["latex"] = self.safe_latex(w)
                out["text"] = plain_of(w)
                out["unicode"] = unicode_of_plain(out["text"])
                out["alt"] = exact_latex
                out["exact"] = plain
                return out
            except (TypeError, ValueError, AttributeError):
                pass
        out["latex"] = exact_latex
        out["text"] = plain
        out["unicode"] = unicode_of_plain(plain)
        return out

    def present_solutions(self, s, st):
        if s.inequality is not None:
            lt = self.safe_latex(s.inequality)
            pl = plain_of(s.inequality)
            return {"latex": lt, "text": pl, "unicode": unicode_of_plain(pl).replace("<=", "≤").replace(">=", "≥")}
        if s.note in ("true", "false"):
            return {"latex": text_latex(s.note), "text": s.note, "unicode": s.note}
        if s.note == "none":
            return {"latex": text_latex("no solution"), "text": "no solution", "unicode": "no solution"}
        if s.note == "identity":
            return {"latex": text_latex("true for every ") + self.safe_latex(s.symbols[0]), "text": "always true", "unicode": "always true"}
        parts = []
        texts = []
        approx = []
        for row in s.rows:
            items = []
            titems = []
            aitems = []
            for k in sorted(row, key=lambda q: q.name):
                val = row[k]
                if not st.exact and getattr(val, "is_number", False):
                    val = val.evalf(st.digits)
                shown = val
                if s.note == "numeric":
                    num = fmt_number(val, st.digits)
                    items.append(self.safe_latex(k) + " \\approx " + number_latex(num))
                    titems.append(k.name + " ≈ " + num)
                    continue
                items.append(self.safe_latex(k) + " = " + self.safe_latex(shown))
                titems.append(k.name + " = " + plain_of(shown))
                if st.exact and getattr(val, "is_number", False) and not val.is_Integer and not val.has(sp.I):
                    try:
                        aitems.append(self.safe_latex(k) + " \\approx " + number_latex(fmt_number(val, st.digits)))
                    except (TypeError, ValueError):
                        pass
            parts.append(",\\ ".join(items))
            texts.append(", ".join(titems))
            if aitems:
                approx.append(",\\ ".join(aitems))
        out = {"latex": ",\\quad ".join(parts), "text": "; ".join(texts), "unicode": unicode_of_plain("; ".join(texts))}
        if s.complex:
            out["latex"] += "\\quad " + text_latex("(+%d complex)" % s.complex)
            out["complex"] = s.complex
        if approx:
            out["approx"] = ",\\quad ".join(approx)
        return out

    @staticmethod
    def safe_latex(v):
        try:
            names = {}
            for sym in getattr(v, "free_symbols", ()) or ():
                n = getattr(sym, "name", "")
                if len(n) > 1 and n.isalpha() and n not in GREEK and n.lower() not in GREEK:
                    names[sym] = "\\mathit{" + n + "}"
            s = sp.latex(v, symbol_names=names) if names else sp.latex(v)
        except Exception:
            s = text_latex(str(v))
        if len(s) > MAX_LATEX:
            return text_latex("result too long to typeset, copy it to see it")
        return re.sub(r"\\operatorname\{([A-Za-z])('+)\}", r"\1\2", s)

    def transformations(self, exact):
        t = standard_transformations + (convert_xor, implicit_multiplication, implicit_application, function_exponentiation)
        if exact:
            t = t + (rationalize,)
        return t

    def check_safe(self, s):
        if "__" in s or "lambda" in s.split() or re.search(r"\.\s*(?!T\b)[A-Za-z_]", re.sub(r"\d\.\d|\.\d", "", s)):
            raise MathError("that isn't something Math can evaluate")

    def local_dict(self, env, plain_names=()):
        loc = {}
        for k, v in env.items():
            if k.startswith("_fn_"):
                continue
            loc[k] = v
        for name in plain_names:
            loc[name] = sp.Symbol(name)
        return loc

    def parse(self, s, env, exact=True, evaluate=True, plain_names=()):
        self.check_safe(s)
        s = self.primes(s, env)
        loc = self.local_dict(env, plain_names)
        if evaluate and self.angle == "deg":
            for k, f in self.degree_functions().items():
                if k not in env:
                    loc[k] = f
        if not evaluate:
            for k in list(loc):
                m = re.match(r"^_d(\d+)_(\w+)$", k)
                if m:
                    loc[k] = sp.Function(m.group(2) + "'" * int(m.group(1)))
                elif isinstance(loc[k], sp.Lambda):
                    loc[k] = sp.Function(k)
                elif not callable(loc[k]) or isinstance(loc[k], sp.Basic):
                    loc[k] = sp.Symbol(k)
        try:
            return parse_expr(s, local_dict=loc, global_dict=self.g if evaluate else self.g_shown, transformations=self.transformations(exact), evaluate=evaluate)
        except LineTimeout:
            raise
        except MathError:
            raise
        except (SyntaxError, TokenError_types()) as e:
            raise MathError("couldn't read this line") from e

    def primes(self, s, env):
        def rep(m):
            name, ticks = m.group(1), m.group(2)
            fn = env.get(name)
            if not isinstance(fn, sp.Lambda):
                return m.group(0)
            key = "_d%d_%s" % (len(ticks), name)
            var = fn.variables[0]
            env[key] = sp.Lambda(fn.variables, sp.diff(fn.expr, var, len(ticks)))
            return key + "("
        return re.sub(r"\b([A-Za-z]\w*)('+)\s*\(", rep, s)

    def to_value(self, s, env, st, prefer_decimal=False):
        v = self.parse(s, env, exact=st.exact)
        return self.finish(v, st)

    def finish(self, v, st):
        if isinstance(v, (list, tuple)) and v and all(isinstance(r, (list, tuple)) for r in v):
            v = sp.Matrix(v)
        if isinstance(v, (sp.Basic, MatrixBase)) and hasattr(v, "doit"):
            try:
                v = v.doit()
            except (TypeError, ValueError, NotImplementedError, AttributeError):
                pass
        return v

    @staticmethod
    def degree_functions():
        k = sp.pi / 180
        out = {}
        for name, f in (("sin", sp.sin), ("cos", sp.cos), ("tan", sp.tan), ("sec", sp.sec), ("csc", sp.csc), ("cot", sp.cot)):
            out[name] = lambda a, f=f: f(a * k)
        for name, f in (("asin", sp.asin), ("acos", sp.acos), ("atan", sp.atan), ("acot", sp.acot), ("asec", sp.asec), ("acsc", sp.acsc),
                        ("arcsin", sp.asin), ("arccos", sp.acos), ("arctan", sp.atan)):
            out[name] = lambda a, f=f: f(a) / k
        return out

    def input_latex(self, s, env):
        try:
            v = self.parse(s, env, exact=False, evaluate=False)
            if isinstance(v, (list, tuple)):
                v = sp.Matrix(v)
            out = self.safe_latex(v)
        except Exception:
            return text_latex(s)
        out = re.sub(r"(?<![\w}.])1 \\cdot ", "", out).replace("\\to \\cdot ", "\\to ")
        out = re.sub(r"([A-Za-z}])\s+(\d)", r"\1 \\cdot \2", out)
        return out

    @staticmethod
    def raw_input_latex(raw):
        t = tex_escape(raw.strip())
        t = t.replace("*", " \\cdot ").replace("×", " \\times ").replace("÷", " \\div ")
        t = re.sub(r"\bof\b", "\\\\text{ of }", t)
        t = re.sub(r"\b(in|to|as|into)\b", "\\\\rightarrow", t)
        return t

    def eval_line(self, raw, env, st):
        s = raw.strip()
        if not s:
            return {"kind": "empty"}
        if s.startswith("#") or s.startswith("//"):
            body = s.lstrip("#/ ").strip()
            return {"kind": "text", "text": body, "heading": s.startswith("#")}
        s, comment = split_comment(s)
        out = {"comment": comment} if comment else {}
        label = None
        m = LABEL.match(s)
        if m and not re.search(r"[=(]", m.group(1)) and m.group(1).split()[0] not in self.g:
            label = m.group(1).strip()
            s = m.group(2).strip()
            out["label"] = label
        tex = None
        if "\\" in s or (s.startswith("$") and s.endswith("$") and len(s) > 2):
            tex = s.strip("$ ")
            s = latex_to_text(s)
        if "__" in s:
            raise MathError("that isn't something Math can evaluate")
        if self.prose(s, env):
            return {"kind": "text", "text": raw.strip()}
        orig = s
        s = normalize(s)
        res = self.dispatch(s, env, st, tex)
        res.update(out)
        if tex and "input" in res:
            res["input"] = tex
        elif not tex and res.get("kind") in ("value", "assign") and re.search(r"[%°$€£¥₹₩₽₺]", orig):
            res["input"] = self.raw_input_latex(orig)
        return res

    def prose(self, s, env):
        words = WORDS.findall(s)
        if len(words) < 2 or re.search(r"\d|[=+*/^()]", s):
            if len(words) >= 3 and not re.search(r"[=+*/^]", s) and not s.lower().startswith(("plot", "solve", "int", "lim", "d/")):
                known = [w for w in words if w in self.g or w in env or w.lower() in ("in", "to", "as", "of", "into", "for")]
                if len(known) < len(words) / 2 and not self.unit_names(re.sub(r"\b(in|to|as|into|of)\b", "", s), env):
                    return True
            return False
        if s.lower().startswith(("plot", "solve", "int", "lim")):
            return False
        known = [w for w in words if w in self.g or w in env or w.lower() in ("in", "to", "as", "of", "into", "for")]
        if len(known) == len(words):
            return False
        try:
            if self.unit_names(re.sub(r"\b(in|to|as|into|of)\b", "", s), env):
                return False
        except Exception:
            pass
        return True

    def dispatch(self, s, env, st, tex):
        low = s.lower()
        if low.startswith("plot ") or low.startswith("plot(") or low == "plot":
            spec = self.plot_spec(s[4:].strip().strip("()") if s[4:].strip().startswith("(") and s.rstrip().endswith(")") and s[4:].strip().count("(") == 1 else s[4:].strip(), env, st)
            return {"kind": "plot", "plot": spec, "input": "\\text{plot}\\ " + ",\\ ".join(i["label"] for i in spec["items"])}
        m = SOLVE_FOR.match(s)
        if m:
            syms = [sp.Symbol(n.strip()) for n in m.group(2).split(",")]
            eqs = [self.equation(p, env, st) for p in split_top(m.group(1), ",;")]
            sol = self.solve_eqs(eqs, syms)
            return self.result(sol, st, input_latex=",\\ ".join(self.eq_latex(p, env) for p in split_top(m.group(1), ",;")), kind="solve")
        m = DERIV.match(s)
        if m:
            order = int(m.group(1) or 1)
            var = sp.Symbol(m.group(2))
            body = m.group(3).strip()
            f = self.to_value(body, self.shadow(env, [var.name]), st)
            res = sp.diff(f, var, order)
            try:
                shown = sp.Derivative(self.parse(body, env, evaluate=False, plain_names=[var.name]), (var, order))
                il = self.safe_latex(shown)
            except Exception:
                il = text_latex(s)
            return self.result(res, st, input_latex=il)
        m = INTEGRAL.match(s)
        if m:
            var = sp.Symbol(m.group(4))
            body = m.group(3).strip()
            f = self.to_value(body, self.shadow(env, [var.name]), st)
            if m.group(1):
                lo = self.to_value(m.group(1).strip("{}"), env, st)
                hi = self.to_value(m.group(2).strip("{}"), env, st)
                res = sp.integrate(f, (var, lo, hi))
                shown_args = (var, lo, hi)
            else:
                res = sp.integrate(f, var)
                shown_args = (var,)
            try:
                il = self.safe_latex(sp.Integral(self.parse(body, env, evaluate=False, plain_names=[var.name]), shown_args))
            except Exception:
                il = text_latex(s)
            return self.result(res, st, input_latex=il)
        m = LIMIT.match(s)
        if m:
            var = sp.Symbol(m.group(1))
            to = m.group(2)
            direction = "+-"
            if to.endswith("+") or to.endswith("-"):
                direction = to[-1]
                to = to[:-1]
            point = self.to_value(to, env, st)
            f = self.to_value(m.group(3), self.shadow(env, [var.name]), st)
            res = sp.limit(f, var, point, direction) if direction != "+-" else self.limit_both(f, var, point)
            try:
                il = self.safe_latex(sp.Limit(self.parse(m.group(3), env, evaluate=False, plain_names=[var.name]), var, point, direction if direction != "+-" else "+"))
                if direction == "+-":
                    il = il.replace("^+", "")
            except Exception:
                il = text_latex(s)
            return self.result(res, st, input_latex=il)
        m = FUNCDEF.match(s)
        if m and m.group(1) not in self.g:
            name = m.group(1)
            args = [a.strip() for a in m.group(2).split(",")]
            body = self.parse(m.group(3), env, exact=st.exact, plain_names=args)
            body = self.finish(body, st)
            fn = sp.Lambda(tuple(sp.Symbol(a) for a in args), body)
            env[name] = fn
            head = sp.Function(name)(*[sp.Symbol(a) for a in args])
            il = self.safe_latex(head) + " = " + self.input_latex(m.group(3), self.shadow(env, args))
            pres = self.present(body, st)
            pres["latex"] = self.safe_latex(head) + " = " + pres["latex"]
            return {"kind": "define", "name": name, "input": il, **pres}
        eqs = top_equals(s)
        if len(split_top(s, ";")) > 1 and all(top_equals(p) for p in split_top(s, ";") if p):
            parts = [p for p in split_top(s, ";") if p]
            sol = self.solve_eqs([self.equation(p, env, st) for p in parts])
            il = "\\begin{cases}" + "\\\\".join(self.eq_latex(p, env) for p in parts) + "\\end{cases}"
            return self.result(sol, st, input_latex=il, kind="solve")
        m = ASSIGN.match(s)
        if m and len(eqs) <= 1 and m.group(1) not in self.g and not (m.group(1) in ("e", "i")):
            name = m.group(1)
            rhs = m.group(3)
            if name not in IDENT.findall(rhs) and not top_equals(rhs):
                val = self.to_value(rhs, env, st, prefer_decimal=self.has_decimal(rhs))
                env[name] = val
                il = self.safe_latex(sp.Symbol(name)) + " = " + self.input_latex(rhs, env)
                res = self.result(val, st, input_latex=il, prefer_decimal=self.has_decimal(rhs), kind="assign")
                res["name"] = name
                return res
        if eqs:
            sol = self.solve_eqs([self.equation(p, env, st) for p in split_top(s, ";,") if p] if len(split_top(s, ";")) > 1 else [self.equation(s, env, st)])
            return self.result(sol, st, input_latex=self.eq_latex(s, env), kind="solve")
        rel = top_relation(s)
        if rel and "->" not in s:
            i, op = rel
            lhs = self.to_value(s[:i], env, st)
            rhs = self.to_value(s[i + len(op):], env, st)
            r = {"<": sp.Lt, "<=": sp.Le, ">": sp.Gt, ">=": sp.Ge}[op](lhs, rhs)
            if r in (sp.true, sp.false):
                return self.result(bool(r), st, input_latex=self.input_latex(s, env))
            sol = self.solve_eqs([r])
            return self.result(sol, st, input_latex=self.input_latex(s, env), kind="solve")
        m = CONVERT.match(s)
        if m:
            src = (m.group(1) or m.group(3)).strip()
            target = (m.group(2) or m.group(4)).strip()
            conv = self.convert(src, target, env, st)
            if conv is not None:
                return conv
        val = self.to_value(s, env, st)
        il = self.input_latex(s, env)
        return self.result(val, st, input_latex=il, prefer_decimal=self.has_decimal(s))

    @staticmethod
    def has_decimal(s):
        return bool(re.search(r"(?<![\w])\d*\.\d+", s))

    @staticmethod
    def shadow(env, names):
        e = dict(env)
        for n in names:
            e[n] = sp.Symbol(n)
        return e

    def equation(self, s, env, st):
        hits = top_equals(s)
        if not hits:
            v = self.to_value(s, env, st)
            return v if isinstance(v, sp.core.relational.Relational) else sp.Eq(v, 0)
        i = hits[0]
        lhs = self.to_value(s[:i], env, st)
        rhs = self.to_value(s[i + 1:], env, st)
        if isinstance(lhs, MatrixBase) or isinstance(rhs, MatrixBase):
            raise MathError("matrix equations aren't supported yet")
        return sp.Eq(sp.sympify(lhs), sp.sympify(rhs), evaluate=False)

    def eq_latex(self, s, env):
        hits = top_equals(s)
        if not hits:
            return self.input_latex(s, env)
        i = hits[0]
        return self.input_latex(s[:i], env) + " = " + self.input_latex(s[i + 1:], env)

    def convert(self, src, target, env, st):
        t = target.lower()
        if t in SPECIAL_TARGETS:
            v = self.to_value(src, env, st)
            if v is None or not getattr(v, "is_number", False):
                return None
            il = self.input_latex(src, env) + " \\rightarrow " + text_latex(target)
            if t in ("hex", "hexadecimal", "bin", "binary", "oct", "octal"):
                n = int(sp.Integer(sp.floor(v)))
                if v != n:
                    raise MathError("only whole numbers can be shown in another base")
                base = {"h": 16, "b": 2, "o": 8}[t[0]]
                digits = format(abs(n), {16: "X", 2: "b", 8: "o"}[base])
                prefix = {16: "0x", 2: "0b", 8: "0o"}[base]
                txt = ("-" if n < 0 else "") + prefix + digits
                return {"kind": "value", "input": il, "latex": "\\mathtt{" + txt + "}", "text": txt, "unicode": txt}
            if t in ("%", "percent"):
                num = fmt_number(v * 100, st.digits)
                return {"kind": "value", "input": il, "latex": number_latex(num) + "\\%", "text": num + "%", "unicode": number_unicode(num) + "%"}
            if t in ("sci", "scientific"):
                num = sci_string(v, st.digits)
                return {"kind": "value", "input": il, "latex": number_latex(num), "text": num, "unicode": number_unicode(num)}
            if t in ("frac", "fraction"):
                r = sp.nsimplify(v, rational=True, tolerance=10 ** (-st.digits))
                return self.result(r, Settings({"exact": True, "digits": st.digits}), input_latex=il)
            if t in ("dec", "decimal"):
                return self.result(v, Settings({"exact": False, "digits": st.digits}), input_latex=il)
        return None

    def result(self, v, st, input_latex="", prefer_decimal=False, kind=None):
        if not isinstance(v, (Solutions, bool, dict)):
            self.last = v
        pres = self.present(v, st, prefer_decimal)
        if kind is None:
            kind = "solve" if isinstance(v, Solutions) else "value"
        pres["kind"] = kind
        pres["input"] = input_latex
        return pres

    def plot_spec(self, body, env, st):
        rng = None
        parts = split_top(body, ",")
        m = re.match(r"^(.*?)\s+(?:for|from)\s+([A-Za-z])\s*(?:in|=|from)?\s*\[?\s*([^,\]]+?)\s*(?:,|to|\.\.)\s*([^\]]+?)\s*\]?$", body)
        if m:
            parts = split_top(m.group(1), ",")
            rng = (m.group(2), m.group(3), m.group(4))
        elif len(parts) >= 4 and re.match(r"^[A-Za-z]$", parts[-3]):
            rng = (parts[-3], parts[-2], parts[-1])
            parts = parts[:-3]
        lo = hi = None
        if rng:
            lo = float(sp.N(self.to_value(rng[1], env, st)))
            hi = float(sp.N(self.to_value(rng[2], env, st)))
        items = []
        for p in parts:
            if not p:
                continue
            items.append(self.plot_item(p, env, st, rng[0] if rng else None, lo, hi))
        if not items:
            raise MathError("type something to plot, like plot sin(x)")
        spec = {"items": items}
        if lo is not None and hi is not None and not any(it["kind"] == "param" for it in items):
            spec["x"] = [lo, hi]
        return spec

    def plot_item(self, p, env, st, var_name, lo, hi):
        x, y, t = sp.Symbol("x"), sp.Symbol("y"), sp.Symbol("t")
        p = p.strip()
        if p.startswith("(") and p.endswith(")") and len(split_top(p[1:-1], ",")) == 2:
            a, b = split_top(p[1:-1], ",")
            ex = self.to_value(a, self.shadow(env, ["t"]), st)
            ey = self.to_value(b, self.shadow(env, ["t"]), st)
            free = (sp.sympify(ex).free_symbols | sp.sympify(ey).free_symbols)
            v = sp.Symbol(var_name) if var_name else (list(free)[0] if len(free) == 1 else t)
            ex, ey = sp.sympify(ex).subs(v, t), sp.sympify(ey).subs(v, t)
            rng = [lo if lo is not None else 0.0, hi if hi is not None else float(2 * sp.pi)]
            return {"kind": "param", "x": self.js(ex, ["t"]), "y": self.js(ey, ["t"]), "t": rng,
                    "label": "\\left(" + self.safe_latex(ex) + ",\\ " + self.safe_latex(ey) + "\\right)"}
        hits = top_equals(p)
        if hits:
            i = hits[0]
            lhs_s, rhs_s = p[:i].strip(), p[i + 1:].strip()
            if lhs_s == "r":
                th = sp.Symbol("theta")
                r = sp.sympify(self.to_value(rhs_s, self.shadow(env, ["theta", "t"]), st)).subs(t, th)
                rng = [lo if lo is not None else 0.0, hi if hi is not None else float(2 * sp.pi)]
                return {"kind": "param", "x": self.js((r * sp.cos(th)).subs(th, t), ["t"]), "y": self.js((r * sp.sin(th)).subs(th, t), ["t"]),
                        "t": rng, "label": "r = " + self.safe_latex(r)}
            lhs = sp.sympify(self.to_value(lhs_s, self.shadow(env, ["x", "y"]), st))
            rhs = sp.sympify(self.to_value(rhs_s, self.shadow(env, ["x", "y"]), st))
            if lhs == y and y not in rhs.free_symbols:
                return self.fn_item(rhs, "y = " + self.safe_latex(rhs), var_name, lo, hi)
            f = lhs - rhs
            extra = f.free_symbols - {x, y}
            if extra:
                raise MathError("implicit plots use x and y only")
            return {"kind": "implicit", "code": self.js(f, ["x", "y"]), "label": self.safe_latex(lhs) + " = " + self.safe_latex(rhs)}
        name = p.strip()
        if name in env and isinstance(env[name], sp.Lambda):
            fn = env[name]
            body = fn.expr.subs(fn.variables[0], x)
            return self.fn_item(body, self.safe_latex(sp.Function(name)(x)), var_name, lo, hi)
        v = self.to_value(p, self.shadow(env, [var_name] if var_name else ["x"]), st)
        return self.fn_item(sp.sympify(v), self.input_latex(p, self.shadow(env, ["x"])), var_name, lo, hi)

    def fn_item(self, expr, label, var_name, lo, hi):
        x = sp.Symbol("x")
        free = expr.free_symbols
        if var_name:
            v = sp.Symbol(var_name)
        elif len(free) <= 1:
            v = list(free)[0] if free else x
        elif x in free:
            v = x
        else:
            raise MathError("too many variables to plot")
        if free - {v}:
            raise MathError("too many variables to plot: " + ", ".join(sorted(s.name for s in free - {v})))
        expr = expr.subs(v, x)
        item = {"kind": "fn", "label": label}
        code = self.js(expr, ["x"], strict=False)
        if code:
            item["code"] = code
        else:
            item["points"] = self.sample(expr, x, lo if lo is not None else -10.0, hi if hi is not None else 10.0)
        return item

    def js(self, expr, names, strict=True):
        try:
            code = jscode(sp.sympify(expr))
        except Exception:
            code = None
        if code is not None and ("Not supported" in code or "//" in code):
            code = None
        if code is not None:
            code = code.replace("\n", " ")
            if not JS_OK.match(code):
                code = None
        if code is not None:
            for tok in IDENT.findall(code):
                if tok not in JS_NAMES and tok not in names:
                    code = None
                    break
        if code is None and strict:
            raise MathError("this can't be plotted yet")
        return code

    @staticmethod
    def sample(expr, x, lo, hi, n=600):
        f = sp.lambdify(x, expr, modules=["mpmath"])
        pts = []
        for k in range(n + 1):
            xv = lo + (hi - lo) * k / n
            try:
                yv = complex(f(xv))
                yv = yv.real if abs(yv.imag) < 1e-12 else float("nan")
            except Exception:
                yv = float("nan")
            pts.append([round(xv, 9), None if (yv != yv or abs(yv) == float("inf")) else round(yv, 12)])
        return pts

    def evaluate(self, lines, settings, abort=None, timeout=LINE_TIMEOUT):
        st = Settings(settings)
        self.angle = st.angle
        env = {}
        key = hashlib.sha1(repr(st.key()).encode()).hexdigest()
        out = []
        last = None
        for idx, item in enumerate(lines):
            if abort is not None and abort():
                return None
            uid = item.get("uid", idx) if isinstance(item, dict) else idx
            text = item.get("text", "") if isinstance(item, dict) else str(item)
            key = hashlib.sha1((key + "\x00" + text).encode()).hexdigest()
            hit = self.cache.get(key)
            if hit is not None:
                res, env_after, last = hit
                env = dict(env_after)
                r = dict(res)
                r["uid"] = uid
                out.append(r)
                continue
            if last is not None:
                env["ans"] = last
            t0 = time.monotonic()
            self.last = None
            try:
                with deadline(timeout):
                    res = self.eval_line(text, env, st)
            except LineTimeout:
                res = {"kind": "error", "error": "took too long"}
            except MathError as e:
                res = {"kind": "error", "error": str(e)}
            except RecursionError:
                res = {"kind": "error", "error": "too deeply nested"}
            except ZeroDivisionError:
                res = {"kind": "error", "error": "division by zero"}
            except Exception as e:
                res = {"kind": "error", "error": self.explain(e)}
            res["ms"] = round((time.monotonic() - t0) * 1000, 1)
            if res.get("kind") in ("value", "assign") and self.last is not None:
                last = self.last
            self.cache[key] = (dict(res), dict(env), last)
            r = dict(res)
            r["uid"] = uid
            out.append(r)
        if len(self.cache) > 4000:
            self.cache.clear()
        return out

    @staticmethod
    def explain(e):
        msg = str(e).strip().splitlines()[0] if str(e).strip() else e.__class__.__name__
        if isinstance(e, TypeError) and "not callable" in msg:
            return "something here isn't a function"
        if isinstance(e, (NameError, KeyError)):
            return "unknown name " + msg
        if len(msg) > 120:
            msg = msg[:117] + "…"
        return msg


def TokenError_types():
    import tokenize
    return tokenize.TokenError


class deadline:
    def __init__(self, seconds):
        self.seconds = seconds
        self.armed = False

    def __enter__(self):
        if self.seconds and threading.current_thread() is threading.main_thread() and hasattr(signal, "setitimer"):
            self.old = signal.signal(signal.SIGALRM, self.fire)
            signal.setitimer(signal.ITIMER_REAL, self.seconds)
            self.armed = True
        return self

    @staticmethod
    def fire(signum, frame):
        raise LineTimeout()

    def __exit__(self, *exc):
        if self.armed:
            signal.setitimer(signal.ITIMER_REAL, 0)
            signal.signal(signal.SIGALRM, self.old)
        return False


def serve(stream=None, out=None):
    stream = stream or sys.stdin
    out = out or sys.stdout

    def emit(obj):
        out.write(json.dumps(obj, ensure_ascii=False, default=str) + "\n")
        out.flush()

    if sp is None:
        emit({"ready": False, "error": "python3-sympy is not installed"})
        return 1
    eng = Engine()
    try:
        eng.evaluate([{"uid": 0, "text": "1+1"}], {})
    except Exception:
        pass
    emit({"ready": True, "sympy": sp.__version__})
    for line in stream:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            continue
        if not isinstance(req, dict) or req.get("op") != "eval":
            continue
        lines = eng.evaluate(req.get("lines") or [], req.get("settings") or {})
        emit({"id": req.get("id"), "lines": lines})
    return 0


if __name__ == "__main__":
    signal.signal(signal.SIGPIPE, signal.SIG_DFL) if hasattr(signal, "SIGPIPE") else None
    sys.setrecursionlimit(max(sys.getrecursionlimit(), 4000))
    if len(sys.argv) > 1 and sys.argv[1] == "eval":
        e = Engine()
        texts = [a for a in sys.argv[2:] if not a.startswith("--")] or sys.stdin.read().splitlines()
        for r in e.evaluate([{"uid": i, "text": t} for i, t in enumerate(texts)], {"exact": "--decimal" not in sys.argv}):
            print(json.dumps(r, ensure_ascii=False, default=str))
        sys.exit(0)
    sys.exit(serve())
