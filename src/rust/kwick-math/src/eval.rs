use crate::expr::*;
use crate::num::*;
use crate::parse::{self, latex_to_text, normalize, split_top, top_equals, A};
use crate::units::*;
use num_bigint::BigInt;
use num_traits::{Signed, Zero};
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug)]
pub enum Val {
    E(E),
    Q(Qty),
    Func(Vec<String>, E),
    Opaque,
}

#[derive(Clone, Debug)]
pub enum Fail {
    Cas(String),
    Err(String),
}

type R<T> = Result<T, Fail>;

#[derive(Clone)]
pub struct Settings {
    pub exact: bool,
    pub digits: usize,
    pub deg: bool,
}

impl Settings {
    pub fn from(v: &Value) -> Settings {
        Settings {
            exact: v.get("exact").and_then(|x| x.as_bool()).unwrap_or(true),
            digits: v.get("digits").and_then(|x| x.as_u64()).unwrap_or(10).clamp(2, 60) as usize,
            deg: v.get("angle").and_then(|x| x.as_str()) == Some("deg"),
        }
    }

    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.exact, self.digits, self.deg)
    }
}

pub const BUILTINS: &[&str] = &[
    "sqrt", "cbrt", "root", "exp", "ln", "log", "log10", "log2", "sin", "cos", "tan", "sec", "csc", "cot", "asin", "acos", "atan",
    "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "abs", "floor", "ceil", "ceiling", "round",
    "sign", "factorial", "gamma", "erf", "binomial", "nCr", "choose", "nPr", "gcd", "lcm", "mod", "max", "min", "mean", "median",
    "stdev", "sum", "summation", "product", "det", "inv", "inverse", "transpose", "trace", "identity", "eye", "dot", "cross",
    "norm", "diff", "derivative", "integrate", "integral", "int", "expand", "deg", "rad", "Matrix", "matrix", "solve",
];

pub const CAS_ONLY: &[&str] = &[
    "limit", "lim", "simplify", "factor", "series", "eigenvals", "eigenvalues", "eigenvects", "eigenvectors", "rref", "rank",
    "nullspace", "apart", "together", "cancel", "trigsimp", "nsolve", "dsolve", "isprime", "factorint", "primefactors", "prime",
    "fibonacci", "zeta", "beta", "Ei", "Si", "Ci", "besselj", "nsimplify", "re", "im", "arg", "conjugate", "conj",
];

pub struct Ctx<'a> {
    pub env: HashMap<String, Val>,
    pub st: Settings,
    pub units: &'a Units,
    pub unit_mode: bool,
    pub decimal_input: bool,
    pub last: Option<Val>,
}

fn err<T>(m: impl Into<String>) -> R<T> {
    Err(Fail::Err(m.into()))
}

fn cas<T>(m: impl Into<String>) -> R<T> {
    Err(Fail::Cas(m.into()))
}

fn check(e: E) -> R<E> {
    if let Some(m) = find_err(&e) {
        if m.starts_with("complex") {
            return cas(m);
        }
        if m.starts_with("needs symbolic") {
            return cas(m);
        }
        return err(m);
    }
    Ok(e)
}

fn find_err(e: &E) -> Option<String> {
    match e {
        E::Err(m) => Some(m.clone()),
        E::Add(xs) | E::Mul(xs) | E::Fun(_, xs) => xs.iter().find_map(find_err),
        E::Pow(a, b) => find_err(a).or_else(|| find_err(b)),
        E::Mat(rows) => rows.iter().flat_map(|r| r.iter()).find_map(find_err),
        _ => None,
    }
}

pub fn idents(a: &A, out: &mut Vec<String>) {
    match a {
        A::Id(s) => out.push(s.clone()),
        A::Call(name, args, primes) => {
            if *primes > 0 {
                out.push(name.clone());
            }
            args.iter().for_each(|x| idents(x, out));
        }
        A::Neg(x) | A::Fact(x) | A::Abs(x) | A::Dot(x, _) => idents(x, out),
        A::Bin(_, x, y) | A::Pow(x, y) | A::Rel(_, x, y) => {
            idents(x, out);
            idents(y, out);
        }
        A::Tuple(xs) | A::List(xs) => xs.iter().for_each(|x| idents(x, out)),
        _ => {}
    }
}

fn calls(a: &A, out: &mut Vec<String>) {
    match a {
        A::Call(name, args, _) => {
            out.push(name.clone());
            args.iter().for_each(|x| calls(x, out));
        }
        A::Neg(x) | A::Fact(x) | A::Abs(x) | A::Dot(x, _) => calls(x, out),
        A::Bin(_, x, y) | A::Pow(x, y) | A::Rel(_, x, y) => {
            calls(x, out);
            calls(y, out);
        }
        A::Tuple(xs) | A::List(xs) => xs.iter().for_each(|x| calls(x, out)),
        _ => {}
    }
}

fn pick_var(free: &BTreeSet<String>) -> String {
    for v in ["x", "y", "z", "t", "n", "k", "theta"] {
        if free.contains(v) {
            return v.into();
        }
    }
    free.iter().next().cloned().unwrap_or_else(|| "x".into())
}

fn tex_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '{' | '}' | '_' | '#' | '%' | '&' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '\\' => out.push_str("\\backslash "),
            '^' => out.push_str("\\^{}"),
            '~' => out.push_str("\\sim "),
            _ => out.push(c),
        }
    }
    out
}

pub fn text_latex(s: &str) -> String {
    format!("\\text{{{}}}", tex_escape(s))
}

impl<'a> Ctx<'a> {
    pub fn new(units: &'a Units, st: Settings) -> Ctx<'a> {
        Ctx { env: HashMap::new(), st, units, unit_mode: false, decimal_input: false, last: None }
    }

    pub fn is_func(&self, name: &str) -> bool {
        BUILTINS.contains(&name) || CAS_ONLY.contains(&name) || matches!(self.env.get(name), Some(Val::Func(..)))
    }

    pub fn parse(&self, s: &str) -> R<A> {
        let f = |n: &str| self.is_func(n);
        parse::parse(s, &f).map_err(Fail::Err)
    }

    fn unit_mode_for(&self, a: &A) -> bool {
        let mut ids = Vec::new();
        idents(a, &mut ids);
        let mut any_unit = false;
        for id in &ids {
            match self.env.get(id) {
                Some(Val::Q(_)) => any_unit = true,
                Some(_) => {}
                None => {
                    if ["pi", "e"].contains(&id.as_str()) {
                        continue;
                    }
                    if self.units.is_unit(id) {
                        any_unit = true;
                    } else {
                        return false;
                    }
                }
            }
        }
        let mut cs = Vec::new();
        calls(a, &mut cs);
        any_unit && cs.iter().all(|c| ["sqrt", "abs", "round", "floor", "ceil", "max", "min"].contains(&c.as_str()))
    }

    pub fn ev(&self, a: &A) -> R<E> {
        let e = match a {
            A::Num(s) => E::N(parse_decimal(s).ok_or_else(|| Fail::Err(format!("bad number {}", s)))?),
            A::Str(s) => return err(format!("unexpected text “{}”", s)),
            A::Id(name) => match self.env.get(name) {
                Some(Val::E(e)) => e.clone(),
                Some(Val::Q(_)) => return err(format!("{} has units here", name)),
                Some(Val::Func(..)) => return err(format!("{} is a function, call it like {}(x)", name, name)),
                Some(Val::Opaque) => return cas(format!("{} needs symbolic math", name)),
                None => match name.as_str() {
                    "pi" => E::Pi,
                    "e" => E::Eu,
                    "oo" | "inf" | "infinity" => return cas("infinity"),
                    "i" | "I" => return cas("complex numbers"),
                    _ => sym(name),
                },
            },
            A::Neg(x) => neg(self.ev(x)?),
            A::Bin(op, x, y) => {
                let (l, r) = (self.ev(x)?, self.ev(y)?);
                match op {
                    '+' => add(vec![l, r]),
                    '-' => sub(l, r),
                    '*' => mul(vec![l, r]),
                    _ => div(l, r),
                }
            }
            A::Pow(b, x) => pow(self.ev(b)?, self.ev(x)?),
            A::Fact(x) => fun("factorial", vec![self.ev(x)?]),
            A::Abs(x) => fun("abs", vec![self.ev(x)?]),
            A::Dot(x, name) if name == "T" => transpose(&self.ev(x)?),
            A::Dot(_, name) => return err(format!("unknown .{}", name)),
            A::List(items) => {
                if items.iter().all(|i| matches!(i, A::List(_))) && !items.is_empty() {
                    let mut rows = Vec::new();
                    for it in items {
                        if let A::List(cells) = it {
                            rows.push(cells.iter().map(|c| self.ev(c)).collect::<R<Vec<_>>>()?);
                        }
                    }
                    let w = rows[0].len();
                    if rows.iter().any(|r| r.len() != w) {
                        return err("matrix rows have different lengths");
                    }
                    E::Mat(rows)
                } else {
                    E::Mat(vec![items.iter().map(|c| self.ev(c)).collect::<R<Vec<_>>>()?])
                }
            }
            A::Tuple(_) => return err("a list in parentheses only works inside a function call"),
            A::Rel(..) => return err("there's a comparison inside an expression"),
            A::Call(name, args, primes) => self.call(name, args, *primes)?,
        };
        check(e)
    }

    fn user_call(&self, name: &str, params: &[String], body: &E, args: &[A], primes: u32) -> R<E> {
        let mut body = body.clone();
        for _ in 0..primes {
            let v = params.first().cloned().unwrap_or_else(|| "x".into());
            body = diff(&body, &v).map_err(Fail::Cas)?;
        }
        if args.is_empty() {
            return Ok(body);
        }
        if args.len() != params.len() {
            return err(format!("{} takes {} argument{}", name, params.len(), if params.len() == 1 { "" } else { "s" }));
        }
        let vals = args.iter().map(|a| self.ev(a)).collect::<R<Vec<_>>>()?;
        let mut tmp: Vec<(String, E)> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let t = format!("__arg{}", i);
            body = subst(&body, p, &sym(&t));
            tmp.push((t, vals[i].clone()));
        }
        for (t, v) in tmp {
            body = subst(&body, &t, &v);
        }
        Ok(body)
    }

    fn range_arg(&self, a: &A) -> R<Option<(String, E, E)>> {
        if let A::Tuple(items) = a {
            if items.len() == 3 {
                if let A::Id(v) = &items[0] {
                    return Ok(Some((v.clone(), self.ev(&items[1])?, self.ev(&items[2])?)));
                }
            }
        }
        Ok(None)
    }

    fn shadowed(&self, var: &str) -> Ctx<'a> {
        let mut env = self.env.clone();
        env.remove(var);
        Ctx { env, st: self.st.clone(), units: self.units, unit_mode: false, decimal_input: false, last: None }
    }

    fn integral(&self, args: &[A]) -> R<E> {
        if args.is_empty() {
            return err("integrate needs something to integrate");
        }
        let (var, bounds) = match args.len() {
            1 => {
                let f = self.ev(&args[0])?;
                (pick_var(&f.free()), None)
            }
            2 => match &args[1] {
                A::Id(v) => (v.clone(), None),
                t => match self.range_arg(t)? {
                    Some((v, lo, hi)) => (v, Some((lo, hi))),
                    None => return err("integrate(f, x) or integrate(f, (x, a, b))"),
                },
            },
            4 => match &args[1] {
                A::Id(v) => (v.clone(), Some((self.ev(&args[2])?, self.ev(&args[3])?))),
                _ => return err("integrate(f, x, a, b)"),
            },
            _ => return err("integrate(f, x) or integrate(f, (x, a, b))"),
        };
        let f = self.shadowed(&var).ev(&args[0])?;
        let anti = match integrate(&f, &var) {
            Some(a) => check(a)?,
            None => return cas("needs symbolic integration"),
        };
        match bounds {
            None => Ok(anti),
            Some((lo, hi)) => {
                if anti.has_err() {
                    return cas("integral");
                }
                if let E::Fun(name, a) = &anti {
                    if name == "log" && a.len() == 1 && a[0] == sym(&var) && (fval(&lo) <= 0.0) {
                        return cas("improper integral");
                    }
                }
                check(sub(subst(&anti, &var, &hi), subst(&anti, &var, &lo)))
            }
        }
    }

    fn sum_like(&self, args: &[A], product: bool) -> R<E> {
        if args.len() >= 2 {
            let range = match (&args[1], args.len()) {
                (t @ A::Tuple(_), 2) => self.range_arg(t)?,
                (A::Id(v), 4) => Some((v.clone(), self.ev(&args[2])?, self.ev(&args[3])?)),
                _ => None,
            };
            if let Some((v, lo, hi)) = range {
                let (a, b) = match (lo.int(), hi.int()) {
                    (Some(a), Some(b)) if b - a <= 100_000 => (a, b),
                    _ => return cas("symbolic sum"),
                };
                let f = self.shadowed(&v).ev(&args[0])?;
                let mut terms = Vec::new();
                for k in a..=b {
                    terms.push(subst(&f, &v, &n(k)));
                }
                return check(if product { mul(terms) } else { add(terms) });
            }
        }
        let vals = self.flat_args(args)?;
        check(if product { mul(vals) } else { add(vals) })
    }

    fn flat_args(&self, args: &[A]) -> R<Vec<E>> {
        let mut out = Vec::new();
        for a in args {
            match self.ev(a)? {
                E::Mat(rows) => rows.into_iter().for_each(|r| out.extend(r)),
                e => out.push(e),
            }
        }
        Ok(out)
    }

    fn call(&self, name: &str, args: &[A], primes: u32) -> R<E> {
        if let Some(Val::Func(params, body)) = self.env.get(name) {
            return self.user_call(name, params, body, args, primes);
        }
        if primes > 0 {
            return err(format!("{} isn't a function defined on this page", name));
        }
        if CAS_ONLY.contains(&name) {
            return cas(name.to_string());
        }
        let one = |s: &Self| -> R<E> {
            if args.len() != 1 {
                return err(format!("{} takes one argument", name));
            }
            s.ev(&args[0])
        };
        let deg = |e: E| if self.st.deg { mul(vec![e, E::Pi, nq(1, 180)]) } else { e };
        let undeg = |e: E| if self.st.deg { mul(vec![e, n(180), pow(E::Pi, n(-1))]) } else { e };
        let r = match name {
            "sin" | "cos" | "tan" | "sec" | "csc" | "cot" => fun(name, vec![deg(one(self)?)]),
            "asin" | "acos" | "atan" | "arcsin" | "arccos" | "arctan" => {
                let f = match name {
                    "arcsin" => "asin",
                    "arccos" => "acos",
                    "arctan" => "atan",
                    x => x,
                };
                undeg(fun(f, vec![one(self)?]))
            }
            "sinh" | "cosh" | "tanh" | "asinh" | "acosh" | "atanh" | "exp" | "sqrt" | "cbrt" | "abs" | "floor" | "sign" | "factorial" | "gamma" | "erf" => {
                fun(name, vec![one(self)?])
            }
            "ceil" | "ceiling" => fun("ceiling", vec![one(self)?]),
            "round" => {
                if args.len() == 2 {
                    let x = self.ev(&args[0])?;
                    let k = self.ev(&args[1])?.int().unwrap_or(0);
                    let s = pow(n(10), n(k));
                    div(fun("round", vec![mul(vec![x, s.clone()])]), s)
                } else {
                    fun("round", vec![one(self)?])
                }
            }
            "root" => {
                if args.len() != 2 {
                    return err("root(x, n)");
                }
                pow(self.ev(&args[0])?, pow(self.ev(&args[1])?, n(-1)))
            }
            "ln" => fun("log", vec![one(self)?]),
            "log" => {
                if args.len() == 2 {
                    let x = self.ev(&args[0])?;
                    let b = self.ev(&args[1])?;
                    log_base(x, b)
                } else {
                    fun("log", vec![one(self)?])
                }
            }
            "log10" => log_base(one(self)?, n(10)),
            "log2" => log_base(one(self)?, n(2)),
            "binomial" | "nCr" | "choose" | "nPr" => {
                if args.len() != 2 {
                    return err(format!("{}(n, k)", name));
                }
                let (a, b) = (self.ev(&args[0])?, self.ev(&args[1])?);
                match (a.int(), b.int()) {
                    (Some(nn), Some(k)) if nn >= 0 && k >= 0 && k <= nn && nn <= 20000 => {
                        let top = factorial(nn as u64);
                        let r = if name == "nPr" { E::N(Q::new(top, factorial((nn - k) as u64))) } else { E::N(Q::new(top, factorial(k as u64) * factorial((nn - k) as u64))) };
                        r
                    }
                    _ => return cas(name.to_string()),
                }
            }
            "gcd" | "lcm" => {
                let vals = self.flat_args(args)?;
                let mut acc: Option<BigInt> = None;
                for v in vals {
                    let q = v.as_q().filter(|q| q.is_integer()).ok_or_else(|| Fail::Err(format!("{} needs whole numbers", name)))?.to_integer();
                    acc = Some(match acc {
                        None => q.abs(),
                        Some(a) => if name == "gcd" { gcd(&a, &q) } else { lcm(&a, &q) },
                    });
                }
                E::N(Q::from_integer(acc.unwrap_or_default()))
            }
            "mod" => {
                if args.len() != 2 {
                    return err("mod(a, b)");
                }
                let (a, b) = (self.ev(&args[0])?, self.ev(&args[1])?);
                match (a.as_q(), b.as_q()) {
                    (Some(x), Some(y)) if !y.is_zero() => E::N(x - y * (x / y).floor()),
                    _ => return cas("mod"),
                }
            }
            "max" | "min" => {
                let vals = self.flat_args(args)?;
                if vals.is_empty() || !vals.iter().all(|v| v.is_const()) {
                    return cas(name.to_string());
                }
                let mut best = vals[0].clone();
                for v in vals.into_iter().skip(1) {
                    let better = if name == "max" { eval_f(&v) > eval_f(&best) } else { eval_f(&v) < eval_f(&best) };
                    if better {
                        best = v;
                    }
                }
                best
            }
            "mean" => {
                let vals = self.flat_args(args)?;
                let k = vals.len() as i64;
                if k == 0 {
                    return err("mean of nothing");
                }
                div(add(vals), n(k))
            }
            "median" => {
                let mut vals = self.flat_args(args)?;
                if vals.is_empty() || !vals.iter().all(|v| v.is_const()) {
                    return err("median needs numbers");
                }
                vals.sort_by(|a, b| eval_f(a).partial_cmp(&eval_f(b)).unwrap_or(std::cmp::Ordering::Equal));
                let k = vals.len();
                if k % 2 == 1 {
                    vals[k / 2].clone()
                } else {
                    div(add(vec![vals[k / 2 - 1].clone(), vals[k / 2].clone()]), n(2))
                }
            }
            "stdev" => {
                let vals = self.flat_args(args)?;
                let k = vals.len() as i64;
                if k < 2 {
                    return err("stdev needs at least two numbers");
                }
                let m = div(add(vals.clone()), n(k));
                pow(div(add(vals.into_iter().map(|v| pow(sub(v, m.clone()), n(2))).collect()), n(k - 1)), half())
            }
            "sum" | "summation" => self.sum_like(args, false)?,
            "product" => self.sum_like(args, true)?,
            "det" => det(&one(self)?),
            "inv" | "inverse" => mat_inv(&one(self)?),
            "transpose" => transpose(&one(self)?),
            "trace" => match one(self)? {
                E::Mat(rows) => add(rows.iter().enumerate().map(|(i, r)| r.get(i).cloned().unwrap_or(n(0))).collect()),
                _ => return err("trace needs a matrix"),
            },
            "identity" | "eye" => {
                let k = one(self)?.int().filter(|k| (1..=50).contains(k)).ok_or_else(|| Fail::Err("identity(n) needs a size".into()))?;
                identity(k as usize)
            }
            "dot" | "cross" | "norm" => {
                let vs: Vec<Vec<E>> = args
                    .iter()
                    .map(|a| match self.ev(a)? {
                        E::Mat(rows) => Ok(rows.into_iter().flatten().collect()),
                        _ => err(format!("{} needs vectors", name)),
                    })
                    .collect::<R<Vec<_>>>()?;
                match (name, vs.len()) {
                    ("norm", 1) => pow(add(vs[0].iter().map(|x| pow(x.clone(), n(2))).collect()), half()),
                    ("dot", 2) if vs[0].len() == vs[1].len() => add(vs[0].iter().zip(&vs[1]).map(|(a, b)| mul(vec![a.clone(), b.clone()])).collect()),
                    ("cross", 2) if vs[0].len() == 3 && vs[1].len() == 3 => {
                        let (a, b) = (&vs[0], &vs[1]);
                        let c = |i: usize, j: usize| sub(mul(vec![a[i].clone(), b[j].clone()]), mul(vec![a[j].clone(), b[i].clone()]));
                        E::Mat(vec![vec![c(1, 2), c(2, 0), c(0, 1)]])
                    }
                    _ => return err(format!("{} needs matching vectors", name)),
                }
            }
            "diff" | "derivative" => {
                if args.is_empty() {
                    return err("diff needs something to differentiate");
                }
                let f0 = self.ev(&args[0])?;
                let mut var = pick_var(&f0.free());
                let mut order = 1;
                if let Some(a1) = args.get(1) {
                    match a1 {
                        A::Id(v) => var = v.clone(),
                        A::Num(k) => order = k.parse::<usize>().unwrap_or(1),
                        _ => return err("diff(f, x, n)"),
                    }
                }
                if let Some(A::Num(k)) = args.get(2) {
                    order = k.parse::<usize>().unwrap_or(1);
                }
                let mut f = self.shadowed(&var).ev(&args[0])?;
                for _ in 0..order.min(20) {
                    f = diff(&f, &var).map_err(Fail::Cas)?;
                }
                f
            }
            "integrate" | "integral" | "int" => self.integral(args)?,
            "expand" => expand(&one(self)?),
            "deg" => mul(vec![one(self)?, n(180), pow(E::Pi, n(-1))]),
            "rad" => mul(vec![one(self)?, E::Pi, nq(1, 180)]),
            "Matrix" | "matrix" => one(self)?,
            "solve" => return err("solve works on its own line"),
            _ => {
                let vals = args.iter().map(|a| self.ev(a)).collect::<R<Vec<_>>>()?;
                E::Fun(name.to_string(), vals)
            }
        };
        check(r)
    }

    pub fn qv(&self, a: &A) -> R<Qty> {
        let scalar = |e: E| Qty { si: e, dim: [0; DIMS], show: vec![] };
        Ok(match a {
            A::Num(_) => scalar(self.ev(a)?),
            A::Id(name) => match self.env.get(name) {
                Some(Val::Q(q)) => q.clone(),
                Some(Val::E(e)) => scalar(e.clone()),
                Some(_) => return cas(name.clone()),
                None => {
                    if name == "pi" {
                        scalar(E::Pi)
                    } else if name == "e" {
                        scalar(E::Eu)
                    } else {
                        self.units.qty(n(1), name).ok_or_else(|| Fail::Err(format!("unknown unit {}", name)))?
                    }
                }
            },
            A::Neg(x) => {
                let q = self.qv(x)?;
                Qty { si: neg(q.si), ..q }
            }
            A::Bin(op, x, y) => {
                if *op == '*' {
                    if let (A::Num(_), A::Id(u)) = (&**x, &**y) {
                        if self.env.get(u).is_none() && self.units.get(u).map(|un| un.offset.is_some()).unwrap_or(false) {
                            return self.units.qty(self.ev(x)?, u).ok_or_else(|| Fail::Err("unit".into()));
                        }
                    }
                }
                let (l, r) = (self.qv(x)?, self.qv(y)?);
                match op {
                    '*' => Qty { si: mul(vec![l.si, r.si]), dim: dim_add(l.dim, r.dim, 1), show: merge_show(&l.show, &r.show, 1) },
                    '/' => Qty { si: div(l.si, r.si), dim: dim_add(l.dim, r.dim, -1), show: merge_show(&l.show, &r.show, -1) },
                    _ => {
                        if l.dim != r.dim {
                            return err("can't add quantities that measure different things");
                        }
                        let si = if *op == '+' { add(vec![l.si, r.si]) } else { sub(l.si, r.si) };
                        Qty { si, dim: l.dim, show: if l.show.is_empty() { r.show } else { l.show } }
                    }
                }
            }
            A::Pow(b, x) => {
                let q = self.qv(b)?;
                let k = self.ev(x)?;
                if let Some(p) = k.int() {
                    let mut dim = q.dim;
                    for v in dim.iter_mut() {
                        *v = (*v as i64 * p) as i8;
                    }
                    Qty { si: pow(q.si, k), dim, show: q.show.iter().map(|(s, e)| (s.clone(), e * p as i32)).collect() }
                } else if dimensionless(&q.dim) {
                    scalar(pow(q.si, k))
                } else {
                    return err("units can only have whole-number powers");
                }
            }
            A::Call(name, args, 0) if name == "sqrt" && args.len() == 1 => {
                let q = self.qv(&args[0])?;
                if q.dim.iter().any(|v| v % 2 != 0) || q.show.iter().any(|x| x.1 % 2 != 0) {
                    return err("square root of those units isn't defined");
                }
                Qty { si: pow(q.si, half()), dim: q.dim.map(|v| v / 2), show: q.show.iter().map(|(s, e)| (s.clone(), e / 2)).collect() }
            }
            A::Call(name, args, 0) if args.len() == 1 && ["abs", "round", "floor", "ceil"].contains(&name.as_str()) => {
                let q = self.qv(&args[0])?;
                let mag = self.units.magnitude(&q);
                let f = if name == "ceil" { "ceiling" } else { name.as_str() };
                let m2 = fun(f, vec![mag]);
                Qty { si: mul(vec![m2, self.units.factor_of(&q.show)]), ..q }
            }
            _ => scalar(self.ev(a)?),
        })
    }

    fn present(&self, e: &E) -> Map<String, Value> {
        present(e, &self.st, self.decimal_input)
    }

    fn present_qty(&self, q: &Qty) -> Map<String, Value> {
        let mag = self.units.magnitude(q);
        let num = match &mag {
            E::N(x) => fmt_q(x, self.st.digits),
            other => fmt_f(eval_f(other), self.st.digits),
        };
        let mut m = Map::new();
        if q.show.is_empty() {
            m.insert("latex".into(), json!(sci_latex(&num)));
            m.insert("text".into(), json!(num));
            m.insert("unicode".into(), json!(sci_unicode(&num)));
            return m;
        }
        let ut = self.units.tex(&q.show);
        m.insert("latex".into(), json!(format!("{}\\ {}", sci_latex(&num), ut)));
        m.insert("text".into(), json!(format!("{} {}", num, self.units.text(&q.show, false))));
        m.insert("unicode".into(), json!(format!("{} {}", sci_unicode(&num), self.units.text(&q.show, true))));
        m.insert("decimal".into(), json!(num));
        m
    }
}

fn log_base(x: E, b: E) -> E {
    if let (Some(xq), Some(bq)) = (x.as_q(), b.as_q()) {
        if xq.is_integer() && bq.is_integer() && xq.is_positive() && bq > &qi(1) {
            let (mut v, bb) = (xq.to_integer(), bq.to_integer());
            let mut k = 0i64;
            while (&v % &bb).is_zero() && v > BigInt::from(1) {
                v /= &bb;
                k += 1;
            }
            if v == BigInt::from(1) {
                return n(k);
            }
        }
    }
    div(fun("log", vec![x]), fun("log", vec![b]))
}

pub fn present(e: &E, st: &Settings, prefer_decimal: bool) -> Map<String, Value> {
    let mut out = Map::new();
    let plain = print(e, Mode::Plain);
    let exact_latex = latex(e);
    let put = |m: &mut Map<String, Value>, k: &str, v: String| {
        m.insert(k.into(), Value::String(v));
    };
    if e.is_const() {
        let decimal = match e {
            E::N(x) => fmt_q(x, st.digits),
            other => fmt_f(eval_f(other), st.digits),
        };
        let is_int = matches!(e, E::N(x) if x.is_integer());
        let long_int = matches!(e, E::N(x) if x.is_integer() && digit_count(x.numer()) > 30);
        let same = (is_int && !long_int) || matches!(e, E::F(_)) || matches!(e, E::N(x) if parse_decimal(&decimal).as_ref() == Some(x));
        if !st.exact || prefer_decimal || long_int || matches!(e, E::F(_)) {
            put(&mut out, "latex", sci_latex(&decimal));
            put(&mut out, "text", decimal.clone());
            put(&mut out, "unicode", sci_unicode(&decimal));
            if !same && !prefer_decimal {
                if !long_int {
                    put(&mut out, "alt", exact_latex);
                }
                put(&mut out, "exact", plain);
            }
        } else {
            put(&mut out, "latex", exact_latex);
            put(&mut out, "text", plain.clone());
            put(&mut out, "unicode", print(e, Mode::Uni));
            if !same {
                put(&mut out, "approx", sci_latex(&decimal));
            }
        }
        put(&mut out, "decimal", decimal);
        return out;
    }
    if !st.exact && !matches!(e, E::Mat(_)) || (!st.exact && e.has_mat()) {
        let f = to_float(e);
        put(&mut out, "latex", latex(&f));
        put(&mut out, "text", print(&f, Mode::Plain));
        put(&mut out, "unicode", print(&f, Mode::Uni));
        if f != *e {
            put(&mut out, "alt", exact_latex);
            put(&mut out, "exact", plain);
        }
        return out;
    }
    put(&mut out, "latex", exact_latex);
    put(&mut out, "text", plain);
    put(&mut out, "unicode", print(e, Mode::Uni));
    out
}

pub struct Sol {
    pub vars: Vec<String>,
    pub rows: Vec<Vec<(String, E)>>,
    pub note: &'static str,
    pub complex: usize,
}

fn present_sol(s: &Sol, st: &Settings) -> Map<String, Value> {
    let mut m = Map::new();
    let set = |m: &mut Map<String, Value>, l: String, t: String| {
        m.insert("latex".into(), json!(l));
        m.insert("unicode".into(), json!(t.clone()));
        m.insert("text".into(), json!(t));
    };
    match s.note {
        "true" | "false" => {
            set(&mut m, text_latex(s.note), s.note.into());
            return m;
        }
        "none" => {
            let w = if s.complex > 0 { "no real solution" } else { "no solution" };
            set(&mut m, text_latex(w), w.into());
            if s.complex > 0 {
                m.insert("complex".into(), json!(s.complex));
            }
            return m;
        }
        "identity" => {
            set(&mut m, format!("{}{}", text_latex("true for every "), sym_latex(s.vars.first().map(|x| x.as_str()).unwrap_or("x"))), "always true".into());
            return m;
        }
        _ => {}
    }
    let mut parts = Vec::new();
    let mut texts = Vec::new();
    let mut unis = Vec::new();
    let mut approx = Vec::new();
    for row in &s.rows {
        let mut items = Vec::new();
        let mut t = Vec::new();
        let mut u = Vec::new();
        let mut a = Vec::new();
        for (k, v) in row {
            let v = if !st.exact && v.is_const() { E::F(eval_f(v)) } else { v.clone() };
            items.push(format!("{} = {}", sym_latex(k), latex(&v)));
            t.push(format!("{} = {}", k, print(&v, Mode::Plain)));
            u.push(format!("{} = {}", k, print(&v, Mode::Uni)));
            if st.exact && v.is_const() && !matches!(&v, E::N(x) if x.is_integer()) {
                a.push(format!("{} \\approx {}", sym_latex(k), sci_latex(&fmt_f(eval_f(&v), st.digits))));
            }
        }
        parts.push(items.join(",\\ "));
        texts.push(t.join(", "));
        unis.push(u.join(", "));
        if !a.is_empty() {
            approx.push(a.join(",\\ "));
        }
    }
    let mut l = parts.join(",\\quad ");
    if s.complex > 0 {
        l += &format!("\\quad {}", text_latex(&format!("(+{} complex)", s.complex)));
        m.insert("complex".into(), json!(s.complex));
    }
    m.insert("latex".into(), json!(l));
    m.insert("text".into(), json!(texts.join("; ")));
    m.insert("unicode".into(), json!(unis.join("; ")));
    if !approx.is_empty() {
        m.insert("approx".into(), json!(approx.join(",\\quad ")));
    }
    m
}

pub fn solve_one(f: &E, var: &str) -> R<Sol> {
    let p = match poly(f, var) {
        Some(p) => p,
        None => return cas("needs symbolic solving"),
    };
    let x = var.to_string();
    let sol = |rows: Vec<E>| Sol { vars: vec![x.clone()], rows: rows.into_iter().map(|v| vec![(x.clone(), v)]).collect(), note: "", complex: 0 };
    match p.len() {
        1 => {
            let z = check(p[0].clone())?;
            if z.is_zero() {
                Ok(Sol { vars: vec![x], rows: vec![], note: "identity", complex: 0 })
            } else if z.is_const() {
                Ok(Sol { vars: vec![x], rows: vec![], note: "none", complex: 0 })
            } else {
                cas("needs symbolic solving")
            }
        }
        2 => Ok(sol(vec![check(neg(div(p[0].clone(), p[1].clone())))?])),
        3 => {
            let (c, b, a) = (p[0].clone(), p[1].clone(), p[2].clone());
            let disc = sub(pow(b.clone(), n(2)), mul(vec![n(4), a.clone(), c.clone()]));
            if disc.is_const() {
                let dv = eval_f(&disc);
                if disc.is_zero() || dv.abs() < 1e-300 && disc.is_zero() {
                    return Ok(sol(vec![check(div(neg(b), mul(vec![n(2), a])))?]));
                }
                if dv < 0.0 {
                    return Ok(Sol { vars: vec![x], rows: vec![], note: "none", complex: 2 });
                }
            }
            let r = pow(disc, half());
            let r = check(r)?;
            let two_a = mul(vec![n(2), a.clone()]);
            let x1 = check(div(sub(neg(b.clone()), r.clone()), two_a.clone()))?;
            let x2 = check(div(add(vec![neg(b), r]), two_a))?;
            let mut rows = vec![x1, x2];
            if rows.iter().all(|v| v.is_const()) {
                rows.sort_by(|p, q| eval_f(p).partial_cmp(&eval_f(q)).unwrap_or(std::cmp::Ordering::Equal));
            }
            Ok(sol(rows))
        }
        _ => cas("needs symbolic solving"),
    }
}

pub fn solve_linear(eqs: &[E], vars: &[String]) -> R<Sol> {
    let k = vars.len();
    let mut a: Vec<Vec<Q>> = Vec::new();
    for f in eqs {
        let ex = expand(f);
        let terms = match ex {
            E::Add(ts) => ts,
            t => vec![t],
        };
        let mut row = vec![Q::zero(); k + 1];
        for t in terms {
            let present: Vec<usize> = (0..k).filter(|i| t.has(&vars[*i])).collect();
            match present.len() {
                0 => {
                    let c = t.as_q().ok_or_else(|| Fail::Cas("symbolic system".into()))?;
                    row[k] -= c;
                }
                1 => {
                    let i = present[0];
                    let c = check(div(t.clone(), sym(&vars[i])))?;
                    let cq = c.as_q().ok_or_else(|| Fail::Cas("nonlinear system".into()))?;
                    row[i] += cq;
                }
                _ => return cas("nonlinear system"),
            }
        }
        a.push(row);
    }
    let rows = a.len();
    let mut r = 0;
    let mut pivots = Vec::new();
    for c in 0..k {
        let p = (r..rows).find(|i| !a[*i][c].is_zero());
        let p = match p {
            Some(p) => p,
            None => continue,
        };
        a.swap(r, p);
        let pv = a[r][c].clone();
        for j in 0..=k {
            a[r][j] = &a[r][j] / &pv;
        }
        for i in 0..rows {
            if i != r && !a[i][c].is_zero() {
                let f = a[i][c].clone();
                for j in 0..=k {
                    let v = &a[r][j] * &f;
                    a[i][j] -= v;
                }
            }
        }
        pivots.push(c);
        r += 1;
        if r == rows {
            break;
        }
    }
    for row in a.iter().skip(r) {
        if !row[k].is_zero() {
            return Ok(Sol { vars: vars.to_vec(), rows: vec![], note: "none", complex: 0 });
        }
    }
    if pivots.len() < k {
        return cas("underdetermined system");
    }
    let row: Vec<(String, E)> = (0..k).map(|i| (vars[i].clone(), E::N(a[i][k].clone()))).collect();
    Ok(Sol { vars: vars.to_vec(), rows: vec![row], note: "", complex: 0 })
}

pub struct Line {
    pub out: Map<String, Value>,
    pub delegate: Option<String>,
    pub assigns: Option<String>,
}

fn line_out(kind: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("kind".into(), json!(kind));
    m
}

fn label_split(s: &str, ctx: &Ctx) -> Option<(String, String)> {
    let (l, r) = s.split_once(": ")?;
    let l = l.trim();
    if l.is_empty() || !l.chars().next()?.is_alphabetic() || !l.chars().all(|c| c.is_alphanumeric() || " '’&/-".contains(c)) {
        return None;
    }
    let first = l.split_whitespace().next()?;
    if ctx.is_func(first) {
        return None;
    }
    Some((l.to_string(), r.trim().to_string()))
}

fn split_comment(s: &str) -> (String, String) {
    for pat in [" //", " #"] {
        if let Some(i) = s.find(pat) {
            return (s[..i].trim_end().to_string(), s[i + pat.len()..].trim().to_string());
        }
    }
    (s.to_string(), String::new())
}

fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_alphabetic() {
            cur.push(c);
        } else {
            if cur.len() >= 3 {
                out.push(cur.clone());
            }
            cur.clear();
        }
    }
    if cur.len() >= 3 {
        out.push(cur);
    }
    out
}

const KEYWORDS: &[&str] = &["in", "to", "as", "of", "into", "for", "plot", "solve", "and"];

fn conversion_split(s: &str) -> Option<(String, String)> {
    for kw in [" into ", " in ", " to ", " as ", "->"] {
        let mut depth = 0i32;
        let b = s.as_bytes();
        let mut found = None;
        for i in 0..b.len() {
            match b[i] {
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                _ => {}
            }
            if depth == 0 && s[i..].starts_with(kw) {
                found = Some(i);
            }
        }
        if let Some(i) = found {
            let (l, r) = (s[..i].trim(), s[i + kw.len()..].trim());
            if !l.is_empty() && !r.is_empty() {
                return Some((l.to_string(), r.to_string()));
            }
        }
    }
    None
}

impl<'a> Ctx<'a> {
    fn prose(&self, s: &str) -> bool {
        let ws = words(s);
        let low = s.to_lowercase();
        if ["plot", "solve", "int", "lim", "d/"].iter().any(|p| low.starts_with(p)) {
            return false;
        }
        let known = |w: &String| self.is_func(w) || self.env.contains_key(w) || KEYWORDS.contains(&w.to_lowercase().as_str()) || self.units.is_unit(w) || GREEK.contains(&w.as_str());
        let has_ops = s.chars().any(|c| "=+*/^()[]".contains(c));
        let has_digits = s.chars().any(|c| c.is_ascii_digit());
        if ws.len() >= 2 && !has_ops && !has_digits {
            return ws.iter().filter(|w| known(w)).count() < ws.len();
        }
        if ws.len() >= 3 && !has_ops {
            return (ws.iter().filter(|w| known(w)).count() as f64) < ws.len() as f64 / 2.0;
        }
        false
    }

    pub fn shown(&self, a: &A) -> String {
        crate::show::show(a, &|id: &str| self.env.contains_key(id), self.unit_mode, self.units)
    }

    fn shown_text(&self, s: &str) -> String {
        match self.parse(s) {
            Ok(a) => {
                let mut c = Ctx { env: self.env.clone(), st: self.st.clone(), units: self.units, unit_mode: false, decimal_input: false, last: None };
                c.unit_mode = self.unit_mode_for(&a);
                c.shown(&a)
            }
            Err(_) => text_latex(s),
        }
    }

    pub fn line(&mut self, raw: &str) -> Line {
        self.last = None;
        let mut assigns = None;
        let s0 = raw.trim();
        if let Some((name, _)) = s0.split_once('=') {
            let nm = name.trim().trim_end_matches(':');
            if !nm.is_empty() && nm.chars().all(|c| c.is_alphanumeric() || c == '_') && nm.chars().next().map(|c| c.is_alphabetic()).unwrap_or(false) {
                assigns = Some(nm.to_string());
            }
        }
        match self.line_inner(raw) {
            Ok(out) => Line { out, delegate: None, assigns },
            Err(Fail::Err(m)) => {
                let mut o = line_out("error");
                o.insert("error".into(), json!(m));
                Line { out: o, delegate: None, assigns }
            }
            Err(Fail::Cas(why)) => {
                let mut o = line_out("pending");
                let s = raw.trim();
                let s = split_comment(s).0;
                let ns = normalize(&s);
                let input = if s.contains('\\') {
                    s.trim_matches('$').to_string()
                } else if let Some((v, to, body)) = limit_parts(&ns) {
                    format!("\\lim_{{{} \\to {}}} {}", sym_latex(&v), self.shown_text(&to), self.shown_text(&body))
                } else {
                    self.shown_text(&ns)
                };
                o.insert("input".into(), json!(input));
                o.insert("cas".into(), json!(true));
                o.insert("reason".into(), json!(why));
                Line { out: o, delegate: Some(why), assigns }
            }
        }
    }

    fn line_inner(&mut self, raw: &str) -> R<Map<String, Value>> {
        self.unit_mode = false;
        self.decimal_input = false;
        let s = raw.trim();
        if s.is_empty() {
            return Ok(line_out("empty"));
        }
        if s.starts_with('#') || s.starts_with("//") {
            let mut o = line_out("text");
            o.insert("text".into(), json!(s.trim_start_matches(['#', '/', ' '])));
            o.insert("heading".into(), json!(s.starts_with('#')));
            return Ok(o);
        }
        let (s, comment) = split_comment(s);
        let mut extra = Map::new();
        if !comment.is_empty() {
            extra.insert("comment".into(), json!(comment));
        }
        let mut s = s;
        if let Some((l, r)) = label_split(&s, self) {
            extra.insert("label".into(), json!(l));
            s = r;
        }
        let mut tex = None;
        if s.contains('\\') || (s.starts_with('$') && s.ends_with('$') && s.len() > 2) {
            tex = Some(s.trim_matches(|c| c == '$' || c == ' ').to_string());
            s = latex_to_text(&s);
        }
        if s.contains("__") {
            return err("that isn't something Math can evaluate");
        }
        if self.prose(&s) {
            let mut o = line_out("text");
            o.insert("text".into(), json!(raw.trim()));
            return Ok(o);
        }
        let orig = s.clone();
        let s = normalize(&s);
        self.decimal_input = has_decimal(&s);
        let mut out = self.dispatch(&s)?;
        if let Some(t) = tex {
            if out.contains_key("input") {
                out.insert("input".into(), json!(t));
            }
        } else if orig.chars().any(|c| "%°$€£¥₹₩₽₺".contains(c)) && matches!(out.get("kind").and_then(|k| k.as_str()), Some("value") | Some("assign")) {
            out.insert("input".into(), json!(raw_input_latex(&orig)));
        }
        for (k, v) in extra {
            out.insert(k, v);
        }
        Ok(out)
    }

    fn value(&mut self, s: &str) -> R<(Val, String)> {
        let a = self.parse(s)?;
        if self.unit_mode_for(&a) {
            self.unit_mode = true;
            let q = self.qv(&a)?;
            let q = Qty { si: check(q.si)?, ..q };
            let shown = self.shown(&a);
            self.unit_mode = false;
            let mut ids = Vec::new();
            idents(&a, &mut ids);
            let had_qty_var = ids.iter().any(|i| matches!(self.env.get(i), Some(Val::Q(_))));
            let v = if dimensionless(&q.dim) && !had_qty_var {
                Val::E(check(self.units.magnitude(&Qty { show: vec![], ..q.clone() }))?)
            } else {
                Val::Q(self.units.nicer(q))
            };
            self.last = Some(v.clone());
            return Ok((v, shown));
        }
        let e = self.ev(&a)?;
        self.last = Some(Val::E(e.clone()));
        Ok((Val::E(e), self.shown(&a)))
    }

    fn result(&self, v: &Val, input: String, kind: &str) -> Map<String, Value> {
        let mut m = match v {
            Val::E(e) => self.present(e),
            Val::Q(q) => self.present_qty(q),
            _ => Map::new(),
        };
        m.insert("kind".into(), json!(kind));
        m.insert("input".into(), json!(input));
        m
    }

    fn equation(&self, s: &str, free: &mut BTreeSet<String>) -> R<E> {
        let a = self.parse(s)?;
        match a {
            A::Rel(op, l, r) if op == "=" || op == "==" => {
                let (l, r) = (self.ev(&l)?, self.ev(&r)?);
                if l.has_mat() || r.has_mat() {
                    return cas("matrix equation");
                }
                l.syms(free);
                r.syms(free);
                Ok(sub(l, r))
            }
            A::Rel(..) => cas("inequality"),
            other => {
                let e = self.ev(&other)?;
                e.syms(free);
                Ok(e)
            }
        }
    }

    fn solve_system(&self, parts: &[String], vars: Option<Vec<String>>) -> R<Sol> {
        let mut free = BTreeSet::new();
        let eqs = parts.iter().map(|p| self.equation(p, &mut free)).collect::<R<Vec<_>>>()?;
        let mut left = BTreeSet::new();
        for e in &eqs {
            e.syms(&mut left);
        }
        if left.is_empty() && !free.is_empty() {
            let var = vars.as_ref().and_then(|v| v.first().cloned()).unwrap_or_else(|| pick_var(&free));
            let all_zero = eqs.iter().all(|e| e.is_zero());
            return Ok(Sol { vars: vec![var], rows: vec![], note: if all_zero { "identity" } else { "none" }, complex: 0 });
        }
        if free.is_empty() {
            let ok = eqs.iter().all(|e| e.is_zero() || (e.is_const() && eval_f(e).abs() < 1e-12 && !matches!(e, E::N(_))));
            return Ok(Sol { vars: vec![], rows: vec![], note: if ok { "true" } else { "false" }, complex: 0 });
        }
        let vars = match vars {
            Some(v) => v,
            None => {
                if eqs.len() == 1 {
                    vec![pick_var(&free)]
                } else {
                    free.iter().take(eqs.len()).cloned().collect()
                }
            }
        };
        if eqs.len() == 1 && vars.len() == 1 {
            return solve_one(&eqs[0], &vars[0]);
        }
        solve_linear(&eqs, &vars)
    }

    fn dispatch(&mut self, s: &str) -> R<Map<String, Value>> {
        let low = s.to_lowercase();
        if low == "plot" || low.starts_with("plot ") || low.starts_with("plot(") {
            let body = s[4..].trim();
            let body = if body.starts_with('(') && body.ends_with(')') && body.matches('(').count() == 1 { &body[1..body.len() - 1] } else { body };
            let spec = self.plot_spec(body)?;
            let labels: Vec<String> = spec["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap_or("").to_string()).collect();
            let mut o = line_out("plot");
            o.insert("plot".into(), spec);
            o.insert("input".into(), json!(format!("\\text{{plot}}\\ {}", labels.join(",\\ "))));
            return Ok(o);
        }
        if let Some(rest) = s.strip_prefix("solve ") {
            if let Some(i) = rest.rfind(" for ") {
                let vars: Vec<String> = rest[i + 5..].split(',').map(|v| v.trim().to_string()).collect();
                let parts = split_top(&rest[..i], &[',', ';']);
                let sol = self.solve_system(&parts, Some(vars))?;
                let input = parts.iter().map(|p| self.eq_latex(p)).collect::<Vec<_>>().join(",\\ ");
                return Ok(self.sol_out(&sol, input));
            }
        }
        if let Some((order, var, body)) = deriv_prefix(s) {
            let c = self.shadowed(&var);
            let a = c.parse(&body)?;
            let mut f = c.ev(&a)?;
            for _ in 0..order {
                f = diff(&f, &var).map_err(Fail::Cas)?;
            }
            let f = check(f)?;
            let inner = c.shown(&a);
            let input = if order == 1 { format!("\\frac{{d}}{{d {}}} {}", var, inner) } else { format!("\\frac{{d^{{{}}}}}{{d {}^{{{}}}}} {}", order, var, order, inner) };
            return Ok(self.result(&Val::E(f), input, "value"));
        }
        if let Some((lo, hi, body, var)) = integral_prefix(s) {
            let c = self.shadowed(&var);
            let a = c.parse(&body)?;
            let f = c.ev(&a)?;
            let inner = c.shown(&a);
            let input = match (&lo, &hi) {
                (Some(l), Some(h)) => format!("\\int_{{{}}}^{{{}}} {}\\, d{}", self.shown_text(l), self.shown_text(h), inner, var),
                _ => format!("\\int {}\\, d{}", inner, var),
            };
            let anti = integrate(&f, &var).ok_or_else(|| Fail::Cas("needs symbolic integration".into()))?;
            let anti = check(anti)?;
            let r = match (lo, hi) {
                (Some(l), Some(h)) => {
                    let (lv, hv) = (self.ev(&self.parse(&l)?)?, self.ev(&self.parse(&h)?)?);
                    check(sub(subst(&anti, &var, &hv), subst(&anti, &var, &lv)))?
                }
                _ => anti,
            };
            return Ok(self.result(&Val::E(r), input, "value"));
        }
        if low.starts_with("lim ") || low.starts_with("lim_") || low.starts_with("limit ") {
            return cas("limit");
        }
        if let Some((name, params, body)) = funcdef(s) {
            if !BUILTINS.contains(&name.as_str()) && !CAS_ONLY.contains(&name.as_str()) {
                let mut c = self.shadowed("");
                for p in &params {
                    c.env.remove(p);
                }
                let a = c.parse(&body)?;
                let e = c.ev(&a)?;
                let head = format!("{}{{\\left({} \\right)}}", name, params.iter().map(|p| sym_latex(p)).collect::<Vec<_>>().join(", "));
                let input = format!("{} = {}", head, c.shown(&a));
                let mut o = present(&e, &self.st, false);
                let shown = o.get("latex").and_then(|v| v.as_str()).unwrap_or("").to_string();
                o.insert("latex".into(), json!(format!("{} = {}", head, shown)));
                o.insert("kind".into(), json!("define"));
                o.insert("name".into(), json!(name));
                o.insert("input".into(), json!(input));
                self.env.insert(name, Val::Func(params, e));
                return Ok(o);
            }
        }
        let eqs = top_equals(s);
        let semis = split_top(s, &[';']);
        if semis.len() > 1 && semis.iter().filter(|p| !p.is_empty()).all(|p| !top_equals(p).is_empty()) {
            let parts: Vec<String> = semis.into_iter().filter(|p| !p.is_empty()).collect();
            let sol = self.solve_system(&parts, None)?;
            let input = format!("\\begin{{cases}}{}\\end{{cases}}", parts.iter().map(|p| self.eq_latex(p)).collect::<Vec<_>>().join("\\\\"));
            return Ok(self.sol_out(&sol, input));
        }
        if let Some((name, rhs)) = assignment(s) {
            if eqs.len() <= 1 && !self.is_func(&name) && name != "e" && name != "i" && !rhs_mentions(&rhs, &name) && top_equals(&rhs).is_empty() {
                let (v, shown) = self.value(&rhs)?;
                let input = format!("{} = {}", sym_latex(&name), shown);
                let mut o = self.result(&v, input, "assign");
                o.insert("name".into(), json!(name));
                self.env.insert(name, v);
                return Ok(o);
            }
        }
        if !eqs.is_empty() {
            let sol = self.solve_system(&[s.to_string()], None)?;
            return Ok(self.sol_out(&sol, self.eq_latex(s)));
        }
        if s.starts_with("solve(") || s.starts_with("solve (") {
            let a = self.parse(s)?;
            if let A::Call(_, args, _) = a {
                let mut parts = Vec::new();
                let mut vars = Vec::new();
                for x in &args {
                    match x {
                        A::Id(v) if !parts.is_empty() => vars.push(v.clone()),
                        other => parts.push(other.clone()),
                    }
                }
                let eqs = parts
                    .iter()
                    .map(|p| match p {
                        A::Rel(op, l, r) if op == "=" || op == "==" => Ok(sub(self.ev(l)?, self.ev(r)?)),
                        A::Rel(..) => cas("inequality"),
                        other => self.ev(other),
                    })
                    .collect::<R<Vec<_>>>()?;
                let mut free = BTreeSet::new();
                eqs.iter().for_each(|e| e.syms(&mut free));
                let vars = if vars.is_empty() { if eqs.len() == 1 { vec![pick_var(&free)] } else { free.into_iter().take(eqs.len()).collect() } } else { vars };
                let sol = if eqs.len() == 1 && vars.len() == 1 { solve_one(&eqs[0], &vars[0])? } else { solve_linear(&eqs, &vars)? };
                let input = format!("\\operatorname{{solve}}\\left({}\\right)", parts.iter().map(|p| self.shown(p)).collect::<Vec<_>>().join(",\\ "));
                return Ok(self.sol_out(&sol, input));
            }
        }
        if parse::has_top_relation(s) && !s.contains("->") {
            let a = self.parse(s)?;
            if let A::Rel(op, l, r) = &a {
                let (lv, rv) = (self.ev(l)?, self.ev(r)?);
                let d = sub(lv, rv);
                if d.is_const() {
                    let x = eval_f(&d);
                    let t = match op.as_str() {
                        "<" => x < 0.0,
                        "<=" => x <= 0.0,
                        ">" => x > 0.0,
                        ">=" => x >= 0.0,
                        "!=" => x != 0.0,
                        _ => x == 0.0,
                    };
                    let w = if t { "true" } else { "false" };
                    let mut o = line_out("value");
                    o.insert("latex".into(), json!(text_latex(w)));
                    o.insert("text".into(), json!(w));
                    o.insert("unicode".into(), json!(w));
                    o.insert("input".into(), json!(self.shown(&a)));
                    return Ok(o);
                }
                return cas("inequality");
            }
        }
        if let Some((src, target)) = conversion_split(s) {
            if let Some(o) = self.convert(&src, &target)? {
                return Ok(o);
            }
        }
        let (v, shown) = self.value(s)?;
        Ok(self.result(&v, shown, "value"))
    }

    fn eq_latex(&self, s: &str) -> String {
        match top_equals(s).first() {
            Some(&i) => format!("{} = {}", self.shown_text(&s[..i]), self.shown_text(&s[i + 1..])),
            None => self.shown_text(s),
        }
    }

    fn sol_out(&self, s: &Sol, input: String) -> Map<String, Value> {
        let mut m = present_sol(s, &self.st);
        m.insert("kind".into(), json!("solve"));
        m.insert("input".into(), json!(input));
        m
    }

    fn convert(&mut self, src: &str, target: &str) -> R<Option<Map<String, Value>>> {
        let t = target.to_lowercase();
        let special = ["hex", "hexadecimal", "bin", "binary", "oct", "octal", "sci", "scientific", "%", "percent", "frac", "fraction", "dec", "decimal"];
        if special.contains(&t.as_str()) {
            let (v, shown) = self.value(src)?;
            let e = match v {
                Val::E(e) if e.is_const() => e,
                Val::Q(q) if dimensionless(&q.dim) => q.si,
                _ => return Ok(None),
            };
            let input = format!("{} \\rightarrow {}", shown, text_latex(target));
            let mut o = line_out("value");
            o.insert("input".into(), json!(input.clone()));
            let set = |o: &mut Map<String, Value>, l: String, t: String, u: String| {
                o.insert("latex".into(), json!(l));
                o.insert("text".into(), json!(t));
                o.insert("unicode".into(), json!(u));
            };
            match t.as_str() {
                "hex" | "hexadecimal" | "bin" | "binary" | "oct" | "octal" => {
                    let q = e.as_q().filter(|q| q.is_integer()).ok_or_else(|| Fail::Err("only whole numbers can be shown in another base".into()))?.to_integer();
                    let (radix, prefix) = match t.chars().next().unwrap() {
                        'h' => (16, "0x"),
                        'b' => (2, "0b"),
                        _ => (8, "0o"),
                    };
                    let digits = q.abs().to_str_radix(radix).to_uppercase();
                    let txt = format!("{}{}{}", if q.is_negative() { "-" } else { "" }, prefix, digits);
                    set(&mut o, format!("\\mathtt{{{}}}", txt), txt.clone(), txt);
                }
                "%" | "percent" => {
                    let v = mul(vec![e, n(100)]);
                    let s = match &v {
                        E::N(x) => fmt_q(x, self.st.digits),
                        other => fmt_f(eval_f(other), self.st.digits),
                    };
                    set(&mut o, format!("{}\\%", sci_latex(&s)), format!("{}%", s), format!("{}%", sci_unicode(&s)));
                }
                "sci" | "scientific" => {
                    let s = match &e {
                        E::N(x) => fmt_sci_q(x, self.st.digits),
                        other => fmt_sci_f(eval_f(other), self.st.digits),
                    };
                    set(&mut o, sci_latex(&s), s.clone(), sci_unicode(&s));
                }
                "frac" | "fraction" => {
                    let r = match &e {
                        E::N(x) => x.clone(),
                        other => best_fraction(eval_f(other), 10f64.powi(-(self.st.digits.min(15) as i32))).ok_or_else(|| Fail::Err("no fraction".into()))?,
                    };
                    let st = Settings { exact: true, ..self.st.clone() };
                    let mut m = present(&E::N(r), &st, false);
                    m.insert("kind".into(), json!("value"));
                    m.insert("input".into(), json!(input));
                    return Ok(Some(m));
                }
                _ => {
                    let st = Settings { exact: false, ..self.st.clone() };
                    let mut m = present(&e, &st, true);
                    m.insert("kind".into(), json!("value"));
                    m.insert("input".into(), json!(input));
                    return Ok(Some(m));
                }
            }
            return Ok(Some(o));
        }
        let ta = match self.parse(target) {
            Ok(a) => a,
            Err(_) => return Ok(None),
        };
        let mut tids = Vec::new();
        idents(&ta, &mut tids);
        if tids.is_empty() || !tids.iter().all(|i| self.units.get(i).is_some()) {
            return Ok(None);
        }
        let sa = self.parse(src)?;
        self.unit_mode = true;
        let q = self.qv(&sa)?;
        let tq = self.qv(&ta)?;
        let src_shown = self.shown(&sa);
        let tgt_shown = self.shown(&ta);
        self.unit_mode = false;
        let r = match self.units.convert(&q, &tq) {
            Ok(r) => r,
            Err(_) => return err(format!("can't convert {} to {}", src, target)),
        };
        let r = Qty { si: check(r.si)?, ..r };
        let mut o = self.present_qty(&r);
        o.insert("kind".into(), json!("value"));
        o.insert("input".into(), json!(format!("{} \\rightarrow {}", src_shown, tgt_shown)));
        Ok(Some(o))
    }

    fn plot_spec(&self, body: &str) -> R<Value> {
        let mut parts = split_top(body, &[',']);
        let mut range: Option<(String, f64, f64)> = None;
        if parts.len() >= 4 && parts[parts.len() - 3].chars().count() == 1 && parts[parts.len() - 3].chars().all(|c| c.is_alphabetic()) {
            let lo = eval_f(&self.ev(&self.parse(&parts[parts.len() - 2])?)?);
            let hi = eval_f(&self.ev(&self.parse(&parts[parts.len() - 1])?)?);
            range = Some((parts[parts.len() - 3].clone(), lo, hi));
            parts.truncate(parts.len() - 3);
        }
        let mut items = Vec::new();
        for p in parts.iter().filter(|p| !p.is_empty()) {
            items.push(self.plot_item(p, range.as_ref())?);
        }
        if items.is_empty() {
            return err("type something to plot, like plot sin(x)");
        }
        let mut spec = json!({ "items": items });
        if let Some((_, lo, hi)) = range {
            if !items.iter().any(|i| i["kind"] == "param") {
                spec["x"] = json!([lo, hi]);
            }
        }
        Ok(spec)
    }

    fn plot_item(&self, p: &str, range: Option<&(String, f64, f64)>) -> R<Value> {
        let jsx = |e: &E, vars: &[&str]| js(e, vars).ok_or_else(|| Fail::Cas("plot".into()));
        let p = p.trim();
        if p.starts_with('(') && p.ends_with(')') {
            let inner = split_top(&p[1..p.len() - 1], &[',']);
            if inner.len() == 2 {
                let c = self.shadowed("t");
                let ex = c.ev(&c.parse(&inner[0])?)?;
                let ey = c.ev(&c.parse(&inner[1])?)?;
                let mut free = ex.free();
                ey.syms(&mut free);
                let v = range.map(|r| r.0.clone()).unwrap_or_else(|| if free.len() == 1 { free.iter().next().unwrap().clone() } else { "t".into() });
                let (ex, ey) = (subst(&ex, &v, &sym("t")), subst(&ey, &v, &sym("t")));
                let t = [range.map(|r| r.1).unwrap_or(0.0), range.map(|r| r.2).unwrap_or(2.0 * std::f64::consts::PI)];
                return Ok(json!({ "kind": "param", "x": jsx(&ex, &["t"])?, "y": jsx(&ey, &["t"])?, "t": t, "label": format!("\\left({},\\ {}\\right)", latex(&ex), latex(&ey)) }));
            }
        }
        if let Some(&i) = top_equals(p).first() {
            let (l, r) = (p[..i].trim(), p[i + 1..].trim());
            if l == "r" {
                let c = self.shadowed("theta");
                let re = c.ev(&c.parse(r)?)?;
                let re = subst(&subst(&re, "theta", &sym("t")), "θ", &sym("t"));
                let x = mul(vec![re.clone(), fun("cos", vec![sym("t")])]);
                let y = mul(vec![re.clone(), fun("sin", vec![sym("t")])]);
                let t = [range.map(|r| r.1).unwrap_or(0.0), range.map(|r| r.2).unwrap_or(2.0 * std::f64::consts::PI)];
                return Ok(json!({ "kind": "param", "x": jsx(&x, &["t"])?, "y": jsx(&y, &["t"])?, "t": t, "label": format!("r = {}", latex(&subst(&re, "t", &sym("theta")))) }));
            }
            let mut c = self.shadowed("x");
            c.env.remove("y");
            let le = c.ev(&c.parse(l)?)?;
            let rexpr = c.ev(&c.parse(r)?)?;
            if le == sym("y") && !rexpr.has("y") {
                return self.fn_item(&rexpr, format!("y = {}", latex(&rexpr)), range);
            }
            let f = sub(le.clone(), rexpr.clone());
            if f.free().iter().any(|v| v != "x" && v != "y") {
                return err("implicit plots use x and y only");
            }
            return Ok(json!({ "kind": "implicit", "code": jsx(&f, &["x", "y"])?, "label": format!("{} = {}", latex(&le), latex(&rexpr)) }));
        }
        if let Some(Val::Func(params, body)) = self.env.get(p) {
            let e = subst(body, &params[0], &sym("x"));
            return self.fn_item(&e, format!("{}{{\\left(x \\right)}}", p), range);
        }
        let var = range.map(|r| r.0.clone()).unwrap_or_else(|| "x".into());
        let c = self.shadowed(&var);
        let a = c.parse(p)?;
        let e = c.ev(&a)?;
        let label = c.shown(&a);
        self.fn_item(&e, label, range)
    }

    fn fn_item(&self, e: &E, label: String, range: Option<&(String, f64, f64)>) -> R<Value> {
        let free = e.free();
        let v = match range {
            Some(r) => r.0.clone(),
            None => {
                if free.len() <= 1 {
                    free.iter().next().cloned().unwrap_or_else(|| "x".into())
                } else if free.contains("x") {
                    "x".into()
                } else {
                    return err("too many variables to plot");
                }
            }
        };
        let others: Vec<&String> = free.iter().filter(|s| **s != v).collect();
        if !others.is_empty() {
            return err(format!("too many variables to plot: {}", others.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
        }
        let ex = subst(e, &v, &sym("x"));
        let mut item = json!({ "kind": "fn", "label": label });
        match js(&ex, &["x"]) {
            Some(code) => item["code"] = json!(code),
            None => {
                let (lo, hi) = range.map(|r| (r.1, r.2)).unwrap_or((-10.0, 10.0));
                let mut pts = Vec::new();
                for k in 0..=600 {
                    let xv = lo + (hi - lo) * k as f64 / 600.0;
                    let y = eval_f(&subst(&ex, "x", &E::F(xv)));
                    pts.push(json!([xv, if y.is_finite() { json!(y) } else { Value::Null }]));
                }
                item["points"] = json!(pts);
            }
        }
        Ok(item)
    }
}

fn limit_parts(s: &str) -> Option<(String, String, String)> {
    let rest = s.strip_prefix("limit").or_else(|| s.strip_prefix("lim"))?;
    let rest = rest.trim_start().trim_start_matches('_').trim_start().trim_start_matches('{');
    let arrow = rest.find("->")?;
    let var = rest[..arrow].trim().to_string();
    if var.is_empty() || !var.chars().all(|c| c.is_alphanumeric()) {
        return None;
    }
    let after = rest[arrow + 2..].trim_start();
    let end = after.find(|c: char| c.is_whitespace() || c == '}').unwrap_or(after.len());
    let to = after[..end].trim_end_matches(['+', '-']).to_string();
    let body = after[end..].trim_start().trim_start_matches('}').trim().to_string();
    if to.is_empty() || body.is_empty() {
        return None;
    }
    Some((var, to, body))
}

fn has_decimal(s: &str) -> bool {
    let b: Vec<char> = s.chars().collect();
    for i in 0..b.len() {
        if b[i] == '.' && i + 1 < b.len() && b[i + 1].is_ascii_digit() && (i == 0 || !b[i - 1].is_alphabetic()) {
            return true;
        }
    }
    false
}

fn rhs_mentions(rhs: &str, name: &str) -> bool {
    let mut cur = String::new();
    for c in rhs.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || c == '_' {
            cur.push(c);
        } else {
            if cur == name {
                return true;
            }
            cur.clear();
        }
    }
    false
}

fn assignment(s: &str) -> Option<(String, String)> {
    let (l, r) = if let Some(i) = s.find(":=") { (&s[..i], &s[i + 2..]) } else {
        let i = *top_equals(s).first()?;
        (&s[..i], &s[i + 1..])
    };
    let name = l.trim();
    if name.is_empty() || !name.chars().next()?.is_alphabetic() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let r = r.trim();
    if r.is_empty() {
        return None;
    }
    Some((name.to_string(), r.to_string()))
}

fn funcdef(s: &str) -> Option<(String, Vec<String>, String)> {
    let i = *top_equals(s).first()?;
    let head = s[..i].trim().trim_end_matches(':').trim();
    let open = head.find('(')?;
    if !head.ends_with(')') {
        return None;
    }
    let name = head[..open].trim();
    if name.is_empty() || !name.chars().next()?.is_alphabetic() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let params: Vec<String> = head[open + 1..head.len() - 1].split(',').map(|p| p.trim().to_string()).collect();
    if params.iter().any(|p| p.is_empty() || !p.chars().next().unwrap().is_alphabetic() || !p.chars().all(|c| c.is_alphanumeric() || c == '_')) {
        return None;
    }
    Some((name.to_string(), params, s[i + 1..].trim().to_string()))
}

fn deriv_prefix(s: &str) -> Option<(usize, String, String)> {
    let t = s.trim();
    let rest = t.strip_prefix('d')?;
    let (order, rest) = if let Some(r) = rest.strip_prefix('^') {
        let digits: String = r.chars().take_while(|c| c.is_ascii_digit() || *c == ' ').collect();
        (digits.trim().parse::<usize>().ok()?, &r[digits.len()..])
    } else {
        (1, rest)
    };
    let rest = rest.trim_start().strip_prefix('/')?.trim_start().strip_prefix('d')?.trim_start();
    let var: String = rest.chars().take_while(|c| c.is_alphabetic()).collect();
    if var.is_empty() {
        return None;
    }
    let mut body = rest[var.len()..].trim_start();
    if let Some(b) = body.strip_prefix('^') {
        let digits: String = b.chars().take_while(|c| c.is_ascii_digit() || *c == ' ').collect();
        body = b[digits.len()..].trim_start();
    }
    if body.is_empty() {
        return None;
    }
    Some((order.clamp(1, 20), var, body.to_string()))
}

fn integral_prefix(s: &str) -> Option<(Option<String>, Option<String>, String, String)> {
    let t = s.trim();
    let rest = ["integrate", "integral", "int"].iter().find_map(|k| t.strip_prefix(k))?;
    if rest.starts_with('(') || rest.chars().next().map(|c| c.is_alphanumeric()).unwrap_or(true) && !rest.starts_with('_') {
        if !rest.starts_with(' ') {
            return None;
        }
    }
    let mut rest = rest.trim_start().to_string();
    let (mut lo, mut hi) = (None, None);
    let take_arg = |r: &str| -> (String, String) {
        let r = r.trim_start();
        if let Some(stripped) = r.strip_prefix('{') {
            let end = stripped.find('}').unwrap_or(stripped.len());
            (stripped[..end].to_string(), stripped[(end + 1).min(stripped.len())..].to_string())
        } else if r.starts_with('(') {
            let mut depth = 0;
            let mut end = r.len();
            for (i, c) in r.char_indices() {
                if c == '(' {
                    depth += 1;
                } else if c == ')' {
                    depth -= 1;
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
            }
            (r[..end].to_string(), r[end..].to_string())
        } else {
            let end = r.find(|c: char| c.is_whitespace() || c == '^').unwrap_or(r.len());
            (r[..end].to_string(), r[end..].to_string())
        }
    };
    if let Some(r) = rest.strip_prefix('_') {
        let (a, r2) = take_arg(r);
        let r2 = r2.trim_start().strip_prefix('^')?;
        let (b, r3) = take_arg(r2);
        lo = Some(a);
        hi = Some(b);
        rest = r3;
    }
    let body = rest.trim();
    let cut = body.rfind('d')?;
    let var = body[cut + 1..].trim();
    if var.chars().count() != 1 || !var.chars().all(|c| c.is_alphabetic()) {
        return None;
    }
    let before = &body[..cut];
    if !(before.ends_with(' ') || before.ends_with(')') || before.ends_with(|c: char| c.is_ascii_digit()) || before.ends_with(|c: char| c.is_alphabetic()) && before.trim().is_empty()) {
        if !before.ends_with(' ') {
            return None;
        }
    }
    let b = before.trim();
    if b.is_empty() {
        return None;
    }
    Some((lo, hi, b.to_string(), var.to_string()))
}

fn raw_input_latex(raw: &str) -> String {
    let t = tex_escape(raw.trim());
    let t = t.replace('*', " \\cdot ").replace('×', " \\times ").replace('÷', " \\div ");
    let mut out = String::new();
    for w in t.split(' ') {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(match w {
            "of" => "\\text{ of }",
            "in" | "to" | "as" | "into" => "\\rightarrow",
            other => other,
        });
    }
    out
}

thread_local! {
    static REPARSE_UNITS: Units = Units::new();
}

pub fn reparse(text: &str) -> Option<E> {
    REPARSE_UNITS.with(|u| reparse_with(u, text))
}

fn reparse_with(units: &Units, text: &str) -> Option<E> {
    let c = Ctx::new(units, Settings { exact: true, digits: 10, deg: false });
    let t = text.replace("**", "^");
    let mut t2 = String::new();
    let mut cur = String::new();
    for ch in t.chars().chain(std::iter::once('\0')) {
        if ch.is_alphanumeric() || ch == '_' {
            cur.push(ch);
            continue;
        }
        t2.push_str(match cur.as_str() {
            "E" => "e",
            "I" => return None,
            "oo" | "zoo" | "nan" => return None,
            other => other,
        });
        cur.clear();
        if ch != '\0' {
            t2.push(ch);
        }
    }
    let a = c.parse(&t2).ok()?;
    c.ev(&a).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(lines: &[&str], st: Settings) -> Vec<Map<String, Value>> {
        let units = Units::new();
        let mut c = Ctx::new(&units, st);
        lines.iter().map(|l| c.line(l).out).collect()
    }

    fn st() -> Settings {
        Settings { exact: true, digits: 10, deg: false }
    }

    fn one(s: &str) -> Map<String, Value> {
        run(&[s], st()).pop().unwrap()
    }

    fn txt(m: &Map<String, Value>) -> String {
        m.get("text").and_then(|v| v.as_str()).unwrap_or_else(|| m.get("error").and_then(|v| v.as_str()).unwrap_or("?")).to_string()
    }

    #[test]
    fn algebra() {
        let r = one("2x + 3 = 11");
        assert_eq!(r["kind"], "solve");
        assert_eq!(r["latex"], "x = 4");
        assert_eq!(r["input"], "2 x + 3 = 11");
        assert_eq!(txt(&one("x^2 - 5x + 6 = 0")), "x = 2; x = 3");
        assert_eq!(txt(&one("x^2 = 2")), "x = -sqrt(2); x = sqrt(2)");
        assert_eq!(txt(&one("x + y = 3; x - y = 1")), "x = 2, y = 1");
        assert_eq!(txt(&one("solve(x + y = 10, x - y = 2)")), "x = 6, y = 4");
        assert_eq!(txt(&one("solve x^2 + y = 3 for y")), "y = -x^2 + 3");
        assert_eq!(txt(&one("2 + 2 = 4")), "true");
        assert_eq!(txt(&one("2 + 2 = 5")), "false");
        assert_eq!(txt(&one("x + 1 = x")), "no solution");
        assert_eq!(txt(&one("x^2 + 1 = 0")), "no real solution");
        assert_eq!(txt(&one("3 > 2")), "true");
        assert_eq!(one("x^3 = 2")["kind"], "pending");
        assert_eq!(one("x^2 < 4")["kind"], "pending");
    }

    #[test]
    fn calculus() {
        let r = one("d/dx x^3");
        assert_eq!(r["latex"], "3 x^{2}");
        assert_eq!(r["input"], "\\frac{d}{d x} x^{3}");
        assert_eq!(txt(&one("d^2/dx^2 sin(x)")), "-sin(x)");
        assert_eq!(txt(&one("int_0^pi sin(x) dx")), "2");
        assert_eq!(txt(&one("int x^2 dx")), "x^3/3");
        assert_eq!(txt(&one("integrate(x^2, (x, 0, 1))")), "1/3");
        assert_eq!(txt(&one("\\int_0^1 x^2 \\, dx")), "1/3");
        assert_eq!(one("\\int_0^1 x^2 \\, dx")["input"], "\\int_0^1 x^2 \\, dx");
        assert_eq!(one("integrate(sin(x)^2, x)")["kind"], "pending");
        assert_eq!(one("lim x->0 sin(x)/x")["kind"], "pending");
        assert_eq!(txt(&one("sum(k, (k, 1, 100))")), "5050");
        assert_eq!(txt(&one("\\sum_{k=1}^{10} k^2")), "385");
        assert_eq!(one("sum(k^2, (k, 1, n))")["kind"], "pending");
    }

    #[test]
    fn notebook() {
        let r = run(&["a = 5", "b = a^2 + 1", "a + b"], st());
        assert_eq!(r.iter().map(txt).collect::<Vec<_>>(), vec!["5", "26", "31"]);
        assert_eq!(r[0]["kind"], "assign");
        let r = run(&["f(x) = x^2 + 1", "f(3)", "f'(x)", "f''(2)"], st());
        assert_eq!(r[0]["kind"], "define");
        assert_eq!(r[1..].iter().map(txt).collect::<Vec<_>>(), vec!["10", "2*x", "2"]);
        let r = run(&["# Budget", "Rent: 1200", "Shopping list for the week", "", "x.func"], st());
        assert_eq!(r[0]["kind"], "text");
        assert_eq!(r[1]["label"], "Rent");
        assert_eq!(r[2]["kind"], "text");
        assert_eq!(r[3]["kind"], "empty");
        assert_eq!(r[4]["kind"], "error");
        assert_eq!(one("__import__('os')")["kind"], "error");
        assert_eq!(one("2 + 2 // sum")["comment"], "sum");
    }

    #[test]
    fn numbers() {
        let r = one("1/3");
        assert_eq!(r["latex"], "\\frac{1}{3}");
        assert_eq!(r["approx"], "0.3333333333");
        let r = run(&["1/3"], Settings { exact: false, digits: 4, deg: false }).pop().unwrap();
        assert_eq!(r["latex"], "0.3333");
        assert_eq!(r["exact"], "1/3");
        let r = run(&["1/3"], Settings { exact: false, digits: 40, deg: false }).pop().unwrap();
        assert_eq!(r["text"], "0.3333333333333333333333333333333333333333");
        assert_eq!(txt(&one("0.1 + 0.2")), "0.3");
        assert!(!one("0.1 + 0.2").contains_key("approx"));
        assert_eq!(one("sqrt(8)")["latex"], "2 \\sqrt{2}");
        assert_eq!(one("sqrt(8)")["unicode"], "2·√2");
        assert!(one("50!")["latex"].as_str().unwrap().contains("\\times 10^{64}"));
        assert_eq!(txt(&one("e^(i pi)")), "?");
        assert_eq!(txt(&one("255 in hex")), "0xFF");
        assert_eq!(txt(&one("10 in binary")), "0b1010");
        assert_eq!(txt(&one("0.25 in %")), "25%");
        assert_eq!(txt(&one("123456 in sci")), "1.23456e+5");
        assert_eq!(txt(&one("0.75 in fraction")), "3/4");
        assert_eq!(txt(&one("20% of 150")), "30");
        assert_eq!(one("20% of 150")["input"], "20\\% \\text{ of } 150");
        assert_eq!(txt(&one("150 + 10%")), "165");
        assert_eq!(txt(&one("sin(30°)")), "1/2");
        assert_eq!(txt(&run(&["sin(30)"], Settings { exact: true, digits: 10, deg: true })[0]), "1/2");
        assert_eq!(txt(&run(&["asin(1/2)"], Settings { exact: true, digits: 10, deg: true })[0]), "30");
        assert_eq!(txt(&one("[[1,2],[3,4]]^-1")), "[[-2, 1], [3/2, -1/2]]");
        assert_eq!(txt(&one("det([[1,2],[3,4]])")), "-2");
        assert_eq!(txt(&run(&["A = [[1,2],[3,4]]", "A^T"], st())[1]), "[[1, 3], [2, 4]]");
        assert_eq!(txt(&one("mean(1, 2, 3, 4)")), "5/2");
        assert_eq!(txt(&one("log(8, 2)")), "3");
        assert_eq!(txt(&one("5!")), "120");
        assert_eq!(txt(&one("2^10")), "1024");
        assert_eq!(txt(&one("e^0")), "1");
    }

    #[test]
    fn units() {
        let r = one("3 ft in cm");
        assert_eq!(txt(&r), "91.44 cm");
        assert_eq!(r["latex"], "91.44\\ \\mathrm{cm}");
        assert_eq!(r["input"], "3\\,\\mathrm{ft} \\rightarrow \\mathrm{cm}");
        let r = one("60 mph in m/s");
        assert_eq!(txt(&r), "26.8224 m / s");
        assert_eq!(r["latex"], "26.8224\\ \\frac{\\mathrm{m}}{\\mathrm{s}}");
        assert_eq!(txt(&one("100 degF to degC")), "37.77777778 °C");
        assert_eq!(txt(&one("20 °C in °F")), "68 °F");
        assert_eq!(txt(&one("5 kg * 9.8 m/s^2")), "49 N");
        let r = run(&["speed = 60 mph", "speed * 2 h"], st());
        assert_eq!(r[0]["kind"], "assign");
        assert_eq!(txt(&r[1]), "120 mi");
        assert!(txt(&one("3 kg in m")).contains("convert"));
        assert_eq!(txt(&one("2x + 3x")), "5*x");
        assert_eq!(one("2 pi")["latex"], "2 \\pi");
        assert_eq!(txt(&one("2 h / (30 min)")), "4");
        assert_eq!(txt(&one("1 GB in MB")), "1000 MB");
    }

    #[test]
    fn plots() {
        let r = one("plot sin(x), x^2");
        assert_eq!(r["kind"], "plot");
        assert_eq!(r["plot"]["items"][0]["code"], "Math.sin(x)");
        assert_eq!(r["plot"]["items"][1]["code"], "Math.pow(x, 2)");
        assert_eq!(one("plot x^3, x, -2, 2")["plot"]["x"], json!([-2.0, 2.0]));
        let it = &one("plot x^2 + y^2 = 1")["plot"]["items"][0];
        assert_eq!(it["kind"], "implicit");
        assert_eq!(one("plot y = 2x + 1")["plot"]["items"][0]["kind"], "fn");
        assert_eq!(one("plot (cos(t), sin(t))")["plot"]["items"][0]["kind"], "param");
        assert_eq!(one("plot r = 1 + cos(theta)")["plot"]["items"][0]["kind"], "param");
        let r = run(&["g(x) = x^2 - 1", "plot g"], st());
        assert_eq!(r[1]["plot"]["items"][0]["code"], "(Math.pow(x, 2) + -1)");
    }

    #[test]
    fn reparses_cas_text() {
        assert_eq!(key(&reparse("x**3/3 + E").unwrap()), "x^3/3 + E");
        assert!(reparse("2*I").is_none());
    }
}
