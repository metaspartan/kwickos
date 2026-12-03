import importlib.machinery
import importlib.util
import json
import os
import subprocess
import sys
import unittest
from unittest import mock

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
MATH = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "math"))
CAS = os.path.join(MATH, "cas.py")
CRATE = os.path.abspath(os.path.join(ROOT, "..", "..", "src", "rust", "kwick-math"))
WRAPPER = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-math"))
DESKTOP = os.path.abspath(os.path.join(ROOT, "usr", "share", "applications", "kwick-math.desktop"))

_loader = importlib.machinery.SourceFileLoader("kwick_math_cas", CAS)
_spec = importlib.util.spec_from_loader("kwick_math_cas", _loader)
km = importlib.util.module_from_spec(_spec)
_loader.exec_module(km)

HAVE_SYMPY = km.have_sympy()
needs_sympy = unittest.skipUnless(HAVE_SYMPY, "python3-sympy is not installed")


def run(lines, **settings):
    eng = km.Engine()
    return eng.evaluate([{"uid": i, "text": t} for i, t in enumerate(lines)], settings)


def one(line, **settings):
    return run([line], **settings)[0]


class Parsing(unittest.TestCase):
    def test_split_top_respects_brackets(self):
        self.assertEqual(km.split_top("f(a, b), g(c)", ","), ["f(a, b)", "g(c)"])
        self.assertEqual(km.split_top("[[1,2],[3,4]]", ","), ["[[1,2],[3,4]]"])

    def test_top_equals_skips_comparisons(self):
        self.assertEqual(km.top_equals("x <= 3"), [])
        self.assertEqual(km.top_equals("a == b"), [])
        self.assertEqual(km.top_equals("x := 3"), [])
        self.assertEqual(km.top_equals("2x + 3 = 11"), [7])
        self.assertEqual(km.top_equals("solve(x = 1)"), [])

    def test_normalize_unicode_and_percent(self):
        self.assertEqual(km.normalize("3 × 4 ÷ 2 − 1"), "3 * 4 / 2 - 1")
        self.assertEqual(km.normalize("x²"), "x^(2)")
        self.assertEqual(km.normalize("20% of 150"), "(20/100)*(150)")
        self.assertEqual(km.normalize("150 + 10%"), "(150)*(1+10/100)")
        self.assertEqual(km.normalize("0xFF + 0b11"), "255 + 3")
        self.assertEqual(km.normalize("1,000,000 + 1"), "1000000 + 1")
        self.assertEqual(km.normalize("max(1,000)"), "max(1,000)")
        self.assertEqual(km.normalize("$20"), "20 USD")
        self.assertEqual(km.normalize("30°"), "(30*pi/180)")
        self.assertIn("degC", km.normalize("20°C"))

    def test_matrix_literals_are_wrapped(self):
        self.assertEqual(km.wrap_matrices("[[1,2],[3,4]]^-1"), "Matrix([[1,2], [3,4]])^-1")
        self.assertEqual(km.wrap_matrices("[1, 2, 3]"), "Matrix([[1, 2, 3]])")
        self.assertEqual(km.wrap_matrices("a[1]"), "a[1]")

    def test_split_comment(self):
        self.assertEqual(km.split_comment("2 + 2 // sum"), ("2 + 2", "sum"))
        self.assertEqual(km.split_comment("2 + 2"), ("2 + 2", ""))

    def test_tex_escape(self):
        self.assertEqual(km.tex_escape("50% & {x}_1"), "50\\% \\& \\{x\\}\\_1")


class LatexInput(unittest.TestCase):
    def test_fractions_and_roots(self):
        self.assertEqual(km.latex_to_text("\\frac{a}{b}"), "((a)/(b))")
        self.assertEqual(km.latex_to_text("\\sqrt{x}"), "sqrt(x)")
        self.assertEqual(km.latex_to_text("\\sqrt[3]{8}"), "root(8, 3)")

    def test_implicit_products_are_explicit(self):
        self.assertEqual(km.latex_to_text("2x"), "2 * x")
        self.assertEqual(km.latex_to_text("x^2 y"), "x**(2) * y")
        self.assertEqual(km.latex_to_text("2\\pi r"), "2 * pi * r")

    def test_functions_and_powers(self):
        self.assertEqual(km.latex_to_text("\\sin x"), "sin((x))")
        self.assertEqual(km.latex_to_text("\\sin^2 x"), "(sin((x)))**(2)")
        self.assertEqual(km.latex_to_text("\\log_2 8"), "log((8), 2)")
        self.assertEqual(km.latex_to_text("\\ln\\left(x\\right)"), "ln((x))")

    def test_integral_with_limits(self):
        self.assertEqual(km.latex_to_text("\\int_0^1 x^2 \\, dx"), "integrate(x**(2), (x, 0, 1))")
        self.assertEqual(km.latex_to_text("\\int \\sin x dx"), "integrate(sin((x)), x)")

    def test_sum_limit_and_matrix(self):
        self.assertEqual(km.latex_to_text("\\sum_{k=1}^{10} k"), "summation(k, (k, 1, 10))")
        self.assertEqual(km.latex_to_text("\\lim_{x \\to 0} \\frac{\\sin x}{x}"), "limit(((sin((x)))/(x)), x, 0, '+-')")
        self.assertEqual(km.latex_to_text("\\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix}"), "Matrix([[1, 2], [3, 4]])")

    def test_derivative_operator(self):
        self.assertEqual(km.latex_to_text("\\frac{d}{dx} x^3"), "diff(x**(3), x, 1)")

    def test_dollar_wrappers(self):
        self.assertEqual(km.latex_to_text("$\\frac{1}{2}$"), "((1)/(2))")


@needs_sympy
class Algebra(unittest.TestCase):
    def test_linear_equation(self):
        r = one("2x + 3 = 11")
        self.assertEqual(r["kind"], "solve")
        self.assertEqual(r["latex"], "x = 4")
        self.assertEqual(r["text"], "x = 4")
        self.assertEqual(r["input"], "2 x + 3 = 11")

    def test_quadratic_has_both_roots(self):
        r = one("x^2 - 5x + 6 = 0")
        self.assertEqual(r["text"], "x = 2; x = 3")

    def test_real_roots_first(self):
        r = one("x^3 = 8")
        self.assertEqual(r["text"], "x = 2")
        self.assertEqual(r["complex"], 2)

    def test_numeric_fallback(self):
        r = one("cos(x) = x")
        self.assertTrue(r["text"].startswith("x ≈ 0.739085"))

    def test_system(self):
        r = one("x + y = 3; x - y = 1")
        self.assertEqual(r["text"], "x = 2, y = 1")
        self.assertIn("\\begin{cases}", r["input"])

    def test_solve_function_and_for(self):
        self.assertEqual(one("solve(x + y = 10, x - y = 2)")["text"], "x = 6, y = 4")
        self.assertEqual(one("solve x^2 + y = 3 for y")["text"], "y = 3 - x^2")

    def test_inequality(self):
        r = one("x^2 < 4")
        self.assertEqual(r["kind"], "solve")
        self.assertIn("-2 < x", r["text"])

    def test_truth_check(self):
        self.assertEqual(one("2 + 2 = 4")["text"], "true")
        self.assertEqual(one("2 + 2 = 5")["text"], "false")
        self.assertEqual(one("3 > 2")["text"], "true")

    def test_no_solution(self):
        self.assertEqual(one("x + 1 = x")["text"], "no solution")


@needs_sympy
class Calculus(unittest.TestCase):
    def test_integrate(self):
        r = one("integrate(sin(x)^2, x)")
        self.assertEqual(r["text"], "x/2 - sin(x)*cos(x)/2")
        self.assertTrue(r["input"].startswith("\\int"))

    def test_definite_integral_shorthand(self):
        self.assertEqual(one("int_0^pi sin(x) dx")["text"], "2")
        self.assertEqual(one("∫ x^2 dx")["text"], "x^3/3")

    def test_latex_integral(self):
        r = one("\\int_0^1 x^2 \\, dx")
        self.assertEqual(r["text"], "1/3")
        self.assertEqual(r["input"], "\\int_0^1 x^2 \\, dx")
        self.assertIn("approx", r)

    def test_derivative_shorthand(self):
        r = one("d/dx x^3")
        self.assertEqual(r["latex"], "3 x^{2}")
        self.assertEqual(r["input"], "\\frac{d}{d x} x^{3}")
        self.assertEqual(one("d^2/dx^2 sin(x)")["text"], "-sin(x)")

    def test_limit(self):
        self.assertEqual(one("lim x->0 sin(x)/x")["text"], "1")
        self.assertEqual(one("limit(1/x, x, 0, '+')")["text"], "oo")

    def test_sum(self):
        self.assertEqual(one("sum(k, (k, 1, 100))")["text"], "5050")
        self.assertEqual(one("\\sum_{k=1}^{10} k^2")["text"], "385")


@needs_sympy
class Notebook(unittest.TestCase):
    def test_variables_carry_down(self):
        r = run(["a = 5", "b = a^2 + 1", "a + b"])
        self.assertEqual([x["text"] for x in r], ["5", "26", "31"])
        self.assertEqual(r[0]["kind"], "assign")
        self.assertEqual(r[0]["name"], "a")

    def test_functions_and_primes(self):
        r = run(["f(x) = x^2 + 1", "f(3)", "f'(x)", "f''(2)"])
        self.assertEqual(r[0]["kind"], "define")
        self.assertEqual([x["text"] for x in r[1:]], ["10", "2*x", "2"])
        self.assertIn("f", r[1]["input"])

    def test_ans(self):
        self.assertEqual(run(["6 * 7", "ans + 1"])[1]["text"], "43")

    def test_labels_comments_and_text(self):
        r = run(["# Budget", "Rent: 1200", "ans * 12 // yearly", "Shopping list for the week", ""])
        self.assertEqual(r[0]["kind"], "text")
        self.assertTrue(r[0]["heading"])
        self.assertEqual(r[1]["label"], "Rent")
        self.assertEqual(r[2]["text"], "14400")
        self.assertEqual(r[2]["comment"], "yearly")
        self.assertEqual(r[3]["kind"], "text")
        self.assertEqual(r[4]["kind"], "empty")

    def test_uids_are_echoed(self):
        eng = km.Engine()
        r = eng.evaluate([{"uid": "a1", "text": "1+1"}, {"uid": "b2", "text": "2+2"}], {})
        self.assertEqual([x["uid"] for x in r], ["a1", "b2"])

    def test_cache_reuses_unchanged_prefix(self):
        eng = km.Engine()
        eng.evaluate([{"uid": 0, "text": "a = 2"}, {"uid": 1, "text": "a + 1"}], {})
        with mock.patch.object(eng, "eval_line", wraps=eng.eval_line) as spy:
            r = eng.evaluate([{"uid": 0, "text": "a = 2"}, {"uid": 1, "text": "a + 2"}], {})
        self.assertEqual(spy.call_count, 1)
        self.assertEqual(r[1]["text"], "4")

    def test_abort(self):
        self.assertIsNone(km.Engine().evaluate([{"uid": 0, "text": "1"}], {}, abort=lambda: True))

    def test_errors_are_reported_per_line(self):
        r = run(["1/0 +", "2 + 2"])
        self.assertEqual(r[0]["kind"], "error")
        self.assertEqual(r[1]["text"], "4")

    def test_unsafe_input_is_refused(self):
        r = one("__import__('os').system('true')")
        self.assertEqual(r["kind"], "error")
        r = one("x.func.__globals__")
        self.assertEqual(r["kind"], "error")

    def test_timeout(self):
        eng = km.Engine()
        with mock.patch.object(eng, "dispatch", side_effect=km.LineTimeout()):
            r = eng.evaluate([{"uid": 0, "text": "1+1"}], {})
        self.assertEqual(r[0]["error"], "took too long")


@needs_sympy
class Numbers(unittest.TestCase):
    def test_exact_with_approximation(self):
        r = one("1/3")
        self.assertEqual(r["latex"], "\\frac{1}{3}")
        self.assertEqual(r["approx"], "0.3333333333")
        self.assertEqual(r["decimal"], "0.3333333333")

    def test_decimal_mode_and_precision(self):
        r = one("1/3", exact=False, digits=4)
        self.assertEqual(r["latex"], "0.3333")
        self.assertEqual(r["exact"], "1/3")
        self.assertEqual(one("pi", exact=False, digits=30)["text"], "3.14159265358979323846264338328")

    def test_decimals_stay_decimal(self):
        r = one("0.1 + 0.2")
        self.assertEqual(r["text"], "0.3")
        self.assertNotIn("approx", r)

    def test_roots_stay_exact(self):
        r = one("sqrt(8)")
        self.assertEqual(r["latex"], "2 \\sqrt{2}")
        self.assertEqual(r["unicode"], "2·√(2)")

    def test_big_integers(self):
        r = one("50!")
        self.assertIn("\\times 10^{64}", r["latex"])
        self.assertTrue(r["exact"].startswith("304140932017133780436126081660647688443776415689605120000"))

    def test_complex(self):
        self.assertEqual(one("e^(i pi)")["text"], "-1")
        self.assertEqual(one("sqrt(-4)")["text"], "2*I")
        self.assertEqual(one("sqrt(-4)")["unicode"], "2·i")

    def test_conversions(self):
        self.assertEqual(one("255 in hex")["text"], "0xFF")
        self.assertEqual(one("10 in binary")["text"], "0b1010")
        self.assertEqual(one("0.25 in %")["text"], "25%")
        self.assertEqual(one("123456 in sci")["text"], "1.23456e+5")
        self.assertEqual(one("0.75 in fraction")["text"], "3/4")

    def test_percentages(self):
        self.assertEqual(one("20% of 150")["text"], "30")
        self.assertEqual(one("150 + 10%")["text"], "165")
        self.assertEqual(one("80 - 25%")["text"], "60")

    def test_degrees(self):
        self.assertEqual(one("sin(30°)")["text"], "1/2")
        self.assertEqual(one("sin(30)", angle="deg")["text"], "1/2")
        self.assertEqual(one("asin(1/2)", angle="deg")["text"], "30")

    def test_matrices(self):
        r = one("[[1,2],[3,4]]^-1")
        self.assertEqual(r["text"], "[[-2, 1], [3/2, -1/2]]")
        self.assertIn("\\begin{matrix}", r["latex"])
        self.assertEqual(one("det([[1,2],[3,4]])")["text"], "-2")
        self.assertEqual(run(["A = [[2,0],[0,3]]", "eigenvals(A)"])[1]["text"], "{2: 1, 3: 1}")
        self.assertEqual(run(["A = [[1,2],[3,4]]", "A^T"])[1]["text"], "[[1, 3], [2, 4]]")

    def test_statistics(self):
        self.assertEqual(one("mean(1, 2, 3, 4)")["text"], "5/2")
        self.assertEqual(one("median(3, 1, 2)")["text"], "2")


@needs_sympy
class Plots(unittest.TestCase):
    def test_functions(self):
        r = one("plot sin(x), x^2")
        self.assertEqual(r["kind"], "plot")
        items = r["plot"]["items"]
        self.assertEqual([i["code"] for i in items], ["Math.sin(x)", "Math.pow(x, 2)"])
        self.assertEqual(items[0]["label"], "\\sin{\\left(x \\right)}")

    def test_range(self):
        r = one("plot x^3, x, -2, 2")
        self.assertEqual(r["plot"]["x"], [-2.0, 2.0])

    def test_implicit(self):
        it = one("plot x^2 + y^2 = 1")["plot"]["items"][0]
        self.assertEqual(it["kind"], "implicit")
        self.assertEqual(it["code"], "Math.pow(x, 2) + Math.pow(y, 2) - 1")

    def test_explicit_y(self):
        it = one("plot y = 2x + 1")["plot"]["items"][0]
        self.assertEqual(it["kind"], "fn")
        self.assertEqual(it["code"], "2*x + 1")

    def test_parametric_and_polar(self):
        it = one("plot (cos(t), sin(t))")["plot"]["items"][0]
        self.assertEqual((it["kind"], it["x"], it["y"]), ("param", "Math.cos(t)", "Math.sin(t)"))
        it = one("plot r = 1 + cos(theta)")["plot"]["items"][0]
        self.assertEqual(it["kind"], "param")
        self.assertIn("Math.cos(t)", it["x"])

    def test_defined_function(self):
        r = run(["g(x) = x^2 - 1", "plot g"])
        self.assertEqual(r[1]["plot"]["items"][0]["code"], "Math.pow(x, 2) - 1")

    def test_unsupported_functions_are_sampled(self):
        it = one("plot gamma(x), x, 1, 4")["plot"]["items"][0]
        self.assertNotIn("code", it)
        self.assertEqual(it["points"][0], [1.0, 1.0])
        self.assertAlmostEqual(it["points"][-1][1], 6.0)

    def test_js_is_sanitized(self):
        eng = km.Engine()
        self.assertIsNone(eng.js(km.sp.Symbol("window"), ["x"], strict=False))
        self.assertEqual(eng.js(km.sp.Symbol("x") + 1, ["x"]), "x + 1")


@needs_sympy
class LatexOutput(unittest.TestCase):
    def test_multi_letter_names_are_italic_words(self):
        r = run(["rate = 3", "rate * t"])
        self.assertEqual(r[1]["input"], "\\mathit{rate} t")

    def test_text_escaping(self):
        self.assertEqual(km.text_latex("a_b"), "\\text{a\\_b}")

    def test_number_latex(self):
        self.assertEqual(km.number_latex("1.5e+20"), "1.5 \\times 10^{20}")
        self.assertEqual(km.number_unicode("1.5e-7"), "1.5×10⁻⁷")

    def test_unicode_copy(self):
        self.assertEqual(km.unicode_of_plain("x^2 + pi*sqrt(2)"), "x² + π·√(2)")

    def test_percent_input_shown_as_typed(self):
        self.assertEqual(one("20% of 150")["input"], "20\\% \\text{ of } 150")


@needs_sympy
class Protocol(unittest.TestCase):
    def test_serve_round_trip(self):
        p = subprocess.Popen([sys.executable, "-I", CAS], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        try:
            ready = json.loads(p.stdout.readline())
            self.assertTrue(ready["ready"])
            p.stdin.write(json.dumps({"id": 7, "op": "eval", "lines": [{"uid": "u", "text": "x^2 = 9"}], "settings": {"exact": True}}) + "\n")
            p.stdin.flush()
            r = json.loads(p.stdout.readline())
            self.assertEqual(r["id"], 7)
            self.assertEqual(r["lines"][0]["uid"], "u")
            self.assertEqual(r["lines"][0]["text"], "x = -3; x = 3")
        finally:
            p.stdin.close()
            p.wait(10)
            p.stdout.close()


class Packaging(unittest.TestCase):
    def test_wrapper_and_desktop(self):
        with open(WRAPPER) as f:
            w = f.read()
        self.assertIn("KWICK_APP_ID=kwick-math", w)
        self.assertIn("kwick-math-engine", w)
        with open(DESKTOP) as f:
            d = f.read()
        self.assertIn("Exec=kwick-math", d)
        self.assertIn("Icon=kwick-math", d)

    def test_files_exist(self):
        for name in ("Main.qml", "MathView.qml", "MathLayout.js", "PlotView.qml", "LeanCell.qml", "Look.qml", "qmldir", "cas.py"):
            self.assertTrue(os.path.exists(os.path.join(MATH, name)), name)
        for name in ("Cargo.toml", "src/main.rs", "src/eval.rs", "src/lean.rs"):
            self.assertTrue(os.path.exists(os.path.join(CRATE, name)), name)
        self.assertFalse(os.path.exists(os.path.join(MATH, "engine.py")))

    def test_python_is_only_the_cas_helper(self):
        with open(CAS) as f:
            text = f.read()
        for gone in ("import pint", "elan", "note_save", "rates.json", "lean_", "class Lsp"):
            self.assertNotIn(gone, text)
        self.assertEqual([l for l in text.splitlines()[1:] if l.strip().startswith("#")], [])


if __name__ == "__main__":
    unittest.main()
