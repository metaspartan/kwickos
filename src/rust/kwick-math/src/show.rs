use crate::expr::sym_latex;
use crate::parse::A;
use crate::units::Units;

const TEX: &[&str] = &["sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "log", "ln", "exp", "det", "gcd", "max", "min"];

fn strip(a: &A) -> &A {
    a
}

fn is_atomic(a: &A) -> bool {
    matches!(a, A::Num(_) | A::Id(_) | A::Call(..) | A::Abs(_) | A::List(_) | A::Fact(_))
}

pub fn show(a: &A, known: &dyn Fn(&str) -> bool, units_mode: bool, units: &Units) -> String {
    let s = |x: &A| show(x, known, units_mode, units);
    let paren = |x: &A| -> String {
        if matches!(x, A::Bin('+', ..) | A::Bin('-', ..) | A::Neg(_)) {
            format!("\\left({}\\right)", s(x))
        } else {
            s(x)
        }
    };
    match a {
        A::Num(n) => n.replace('e', " \\times 10^{").to_string() + if n.contains('e') { "}" } else { "" },
        A::Str(t) => format!("\\text{{{}}}", t),
        A::Id(name) => match name.as_str() {
            "pi" => "\\pi".into(),
            "oo" | "inf" | "infinity" => "\\infty".into(),
            n if units_mode && !known(n) && units.get(n).is_some() => {
                let shown = units.get(n).map(|u| u.show.clone()).unwrap_or_else(|| n.to_string());
                format!("\\mathrm{{{}}}", shown.replace('_', "\\_"))
            }
            n => sym_latex(n),
        },
        A::Neg(x) => format!("-{}", paren(x)),
        A::Bin('+', x, y) => {
            if let A::Neg(inner) = &**y {
                return format!("{} - {}", s(x), paren(inner));
            }
            format!("{} + {}", s(x), s(y))
        }
        A::Bin('-', x, y) => format!("{} - {}", s(x), paren(y)),
        A::Bin('/', x, y) => {
            if units_mode && matches!(**y, A::Id(_) | A::Pow(..)) && matches!(**x, A::Id(_) | A::Bin(..)) {
                return format!("{}/{}", s(x), s(y));
            }
            format!("\\frac{{{}}}{{{}}}", s(strip(x)), s(strip(y)))
        }
        A::Bin(_, x, y) => {
            let l = paren(x);
            let r = paren(y);
            let num_left = matches!(**x, A::Num(_)) || matches!(&**x, A::Bin(_, _, b) if matches!(**b, A::Num(_)));
            let num_right = matches!(**y, A::Num(_) | A::Neg(_)) || matches!(&**y, A::Pow(b, _) if matches!(**b, A::Num(_)));
            if units_mode {
                let unit_right = matches!(&**y, A::Id(n) if !known(n) && units.get(n).is_some()) || matches!(&**y, A::Pow(b, _) if matches!(&**b, A::Id(n) if units.get(n).is_some()));
                if num_left && unit_right && matches!(**x, A::Num(_)) {
                    return format!("{}\\,{}", l, r);
                }
                return format!("{} \\cdot {}", l, r);
            }
            if num_right || (matches!(**x, A::Id(_)) && matches!(**y, A::Num(_))) || (!is_atomic(x) && !matches!(**x, A::Bin('*', ..) | A::Pow(..)) && !matches!(**y, A::Id(_))) {
                format!("{} \\cdot {}", l, r)
            } else {
                format!("{} {}", l, r)
            }
        }
        A::Pow(b, e) => {
            let base = match &**b {
                A::Call(name, args, 0) if TEX.contains(&name.as_str()) && args.len() == 1 => {
                    return format!("\\{}^{{{}}}{{\\left({} \\right)}}", if name == "ln" { "log" } else { name }, s(e), s(&args[0]));
                }
                A::Num(_) | A::Id(_) | A::Abs(_) | A::List(_) => s(b),
                _ => format!("\\left({}\\right)", s(b)),
            };
            format!("{}^{{{}}}", base, s(e))
        }
        A::Fact(x) => format!("{}!", if is_atomic(x) { s(x) } else { format!("\\left({}\\right)", s(x)) }),
        A::Abs(x) => format!("\\left|{}\\right|", s(x)),
        A::Dot(x, n) if n == "T" => format!("{}^{{T}}", if is_atomic(x) { s(x) } else { format!("\\left({}\\right)", s(x)) }),
        A::Dot(x, n) => format!("{}.{}", s(x), n),
        A::Tuple(xs) => format!("\\left({}\\right)", xs.iter().map(s).collect::<Vec<_>>().join(",\\ ")),
        A::List(items) => {
            let rows: Vec<Vec<String>> = if items.iter().all(|i| matches!(i, A::List(_))) && !items.is_empty() {
                items.iter().map(|r| if let A::List(c) = r { c.iter().map(s).collect() } else { vec![] }).collect()
            } else {
                vec![items.iter().map(s).collect()]
            };
            format!("\\left[\\begin{{matrix}}{}\\end{{matrix}}\\right]", rows.iter().map(|r| r.join(" & ")).collect::<Vec<_>>().join("\\\\"))
        }
        A::Rel(op, x, y) => {
            let o = match op.as_str() {
                "<=" => "\\leq",
                ">=" => "\\geq",
                "!=" => "\\neq",
                "==" => "=",
                other => other,
            };
            format!("{} {} {}", s(x), o, s(y))
        }
        A::Call(name, args, primes) => {
            let arg = |i: usize| args.get(i).map(s).unwrap_or_default();
            let all = args.iter().map(s).collect::<Vec<_>>().join(", ");
            let range = |a: Option<&A>| -> Option<(String, String, String)> {
                if let Some(A::Tuple(t)) = a {
                    if t.len() == 3 {
                        return Some((s(&t[0]), s(&t[1]), s(&t[2])));
                    }
                }
                None
            };
            match name.as_str() {
                "sqrt" if args.len() == 1 => format!("\\sqrt{{{}}}", arg(0)),
                "cbrt" if args.len() == 1 => format!("\\sqrt[3]{{{}}}", arg(0)),
                "root" if args.len() == 2 => format!("\\sqrt[{}]{{{}}}", arg(1), arg(0)),
                "abs" if args.len() == 1 => format!("\\left|{}\\right|", arg(0)),
                "exp" if args.len() == 1 => format!("e^{{{}}}", arg(0)),
                "factorial" if args.len() == 1 => format!("{}!", arg(0)),
                "floor" => format!("\\left\\lfloor{{{}}}\\right\\rfloor", all),
                "ceil" | "ceiling" => format!("\\left\\lceil{{{}}}\\right\\rceil", all),
                "log" if args.len() == 2 => format!("\\log_{{{}}}{{\\left({} \\right)}}", arg(1), arg(0)),
                "log10" => format!("\\log_{{10}}{{\\left({} \\right)}}", all),
                "log2" => format!("\\log_{{2}}{{\\left({} \\right)}}", all),
                "integrate" | "integral" | "int" if !args.is_empty() => {
                    if let Some((v, lo, hi)) = range(args.get(1)) {
                        return format!("\\int_{{{}}}^{{{}}} {}\\, d{}", lo, hi, arg(0), v);
                    }
                    if args.len() == 4 {
                        return format!("\\int_{{{}}}^{{{}}} {}\\, d{}", arg(2), arg(3), arg(0), arg(1));
                    }
                    format!("\\int {}\\, d{}", arg(0), if args.len() > 1 { arg(1) } else { "x".into() })
                }
                "sum" | "summation" | "product" if args.len() >= 2 => {
                    let op = if name == "product" { "\\prod" } else { "\\sum" };
                    if let Some((v, lo, hi)) = range(args.get(1)) {
                        return format!("{}_{{{}={}}}^{{{}}} {}", op, v, lo, hi, arg(0));
                    }
                    format!("\\operatorname{{{}}}{{\\left({} \\right)}}", name, all)
                }
                "diff" | "derivative" if !args.is_empty() => {
                    let v = if args.len() > 1 && matches!(args[1], A::Id(_)) { arg(1) } else { "x".into() };
                    let order = args.iter().skip(1).find_map(|a| if let A::Num(k) = a { Some(k.clone()) } else { None });
                    match order {
                        Some(k) if k != "1" => format!("\\frac{{d^{{{}}}}}{{d {}^{{{}}}}} {}", k, v, k, paren(&args[0])),
                        _ => format!("\\frac{{d}}{{d {}}} {}", v, paren(&args[0])),
                    }
                }
                "limit" | "lim" if args.len() >= 3 => format!("\\lim_{{{} \\to {}}} {}", arg(1), arg(2), paren(&args[0])),
                n if TEX.contains(&n) => format!("\\{}{{\\left({} \\right)}}", if n == "ln" { "log" } else { n }, all),
                n => {
                    let primes = "'".repeat(*primes as usize);
                    if n.chars().count() == 1 {
                        format!("{}{}{{\\left({} \\right)}}", n, primes, all)
                    } else {
                        format!("\\operatorname{{{}}}{}{{\\left({} \\right)}}", n, primes, all)
                    }
                }
            }
        }
    }
}
