use crate::num::*;
use num_bigint::BigInt;
use num_traits::{One, Pow, Signed, ToPrimitive, Zero};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub enum E {
    N(Q),
    F(f64),
    S(String),
    Pi,
    Eu,
    Add(Vec<E>),
    Mul(Vec<E>),
    Pow(Box<E>, Box<E>),
    Fun(String, Vec<E>),
    Mat(Vec<Vec<E>>),
    Err(String),
}

pub const GREEK: [&str; 24] = [
    "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu", "nu", "xi",
    "omicron", "pi", "rho", "sigma", "tau", "upsilon", "phi", "chi", "psi", "omega",
];

pub fn n(i: i64) -> E {
    E::N(qi(i))
}

pub fn nq(a: i64, b: i64) -> E {
    E::N(q(a, b))
}

pub fn sym(s: &str) -> E {
    E::S(s.to_string())
}

pub fn half() -> E {
    nq(1, 2)
}

impl E {
    pub fn is_num(&self) -> bool {
        matches!(self, E::N(_) | E::F(_))
    }

    pub fn is_zero(&self) -> bool {
        match self {
            E::N(x) => x.is_zero(),
            E::F(f) => *f == 0.0,
            _ => false,
        }
    }

    pub fn is_one(&self) -> bool {
        match self {
            E::N(x) => x.is_one(),
            E::F(f) => *f == 1.0,
            _ => false,
        }
    }

    pub fn as_q(&self) -> Option<&Q> {
        if let E::N(x) = self {
            Some(x)
        } else {
            None
        }
    }

    pub fn int(&self) -> Option<i64> {
        self.as_q().and_then(small_int)
    }

    pub fn is_err(&self) -> bool {
        matches!(self, E::Err(_))
    }

    pub fn has(&self, v: &str) -> bool {
        match self {
            E::S(s) => s == v,
            E::Add(xs) | E::Mul(xs) | E::Fun(_, xs) => xs.iter().any(|x| x.has(v)),
            E::Pow(a, b) => a.has(v) || b.has(v),
            E::Mat(rows) => rows.iter().any(|r| r.iter().any(|x| x.has(v))),
            _ => false,
        }
    }

    pub fn syms(&self, out: &mut BTreeSet<String>) {
        match self {
            E::S(s) => {
                out.insert(s.clone());
            }
            E::Add(xs) | E::Mul(xs) | E::Fun(_, xs) => xs.iter().for_each(|x| x.syms(out)),
            E::Pow(a, b) => {
                a.syms(out);
                b.syms(out);
            }
            E::Mat(rows) => rows.iter().for_each(|r| r.iter().for_each(|x| x.syms(out))),
            _ => {}
        }
    }

    pub fn free(&self) -> BTreeSet<String> {
        let mut s = BTreeSet::new();
        self.syms(&mut s);
        s
    }

    pub fn is_const(&self) -> bool {
        self.free().is_empty() && !self.has_mat() && !self.has_err()
    }

    pub fn has_mat(&self) -> bool {
        match self {
            E::Mat(_) => true,
            E::Add(xs) | E::Mul(xs) | E::Fun(_, xs) => xs.iter().any(|x| x.has_mat()),
            E::Pow(a, b) => a.has_mat() || b.has_mat(),
            _ => false,
        }
    }

    pub fn has_err(&self) -> bool {
        match self {
            E::Err(_) => true,
            E::Add(xs) | E::Mul(xs) | E::Fun(_, xs) => xs.iter().any(|x| x.has_err()),
            E::Pow(a, b) => a.has_err() || b.has_err(),
            E::Mat(rows) => rows.iter().any(|r| r.iter().any(|x| x.has_err())),
            _ => false,
        }
    }

    pub fn has_float(&self) -> bool {
        match self {
            E::F(_) => true,
            E::Add(xs) | E::Mul(xs) | E::Fun(_, xs) => xs.iter().any(|x| x.has_float()),
            E::Pow(a, b) => a.has_float() || b.has_float(),
            E::Mat(rows) => rows.iter().any(|r| r.iter().any(|x| x.has_float())),
            _ => false,
        }
    }
}

fn first_err(v: &[E]) -> Option<E> {
    v.iter().find(|x| x.is_err()).cloned()
}

pub fn fval(e: &E) -> f64 {
    match e {
        E::N(x) => to_f64(x),
        E::F(f) => *f,
        _ => eval_f(e),
    }
}

fn num_add(a: &E, b: &E) -> E {
    match (a, b) {
        (E::N(x), E::N(y)) => E::N(x + y),
        _ => E::F(fval(a) + fval(b)),
    }
}

fn num_mul(a: &E, b: &E) -> E {
    match (a, b) {
        (E::N(x), E::N(y)) => E::N(x * y),
        _ => E::F(fval(a) * fval(b)),
    }
}

pub fn key(e: &E) -> String {
    print(e, Mode::Plain)
}

fn split_coef(t: E) -> (E, E) {
    match t {
        E::Mul(mut xs) if xs.first().map(|x| x.is_num()).unwrap_or(false) => {
            let c = xs.remove(0);
            let rest = if xs.len() == 1 { xs.pop().unwrap() } else { E::Mul(xs) };
            (c, rest)
        }
        x => (n(1), x),
    }
}

fn degree(t: &E) -> i64 {
    match t {
        E::S(_) => 1,
        E::Pow(b, e) => match (&**b, e.int()) {
            (E::S(_), Some(k)) => k,
            _ => 0,
        },
        E::Mul(xs) => xs.iter().map(degree).sum(),
        _ => 0,
    }
}

fn factor_rank(f: &E) -> u8 {
    match f {
        E::N(_) | E::F(_) => 0,
        E::Pi | E::Eu => 1,
        E::S(_) => 2,
        E::Pow(b, _) if matches!(**b, E::S(_)) => 2,
        E::Pow(b, _) if b.is_num() => 1,
        E::Fun(..) => 4,
        E::Pow(..) => 3,
        _ => 5,
    }
}

fn factor_key(f: &E) -> String {
    match f {
        E::Pow(b, _) => key(b),
        _ => key(f),
    }
}

pub fn add(v: Vec<E>) -> E {
    let mut flat = Vec::new();
    for t in v {
        match t {
            E::Add(xs) => flat.extend(xs),
            x => flat.push(x),
        }
    }
    if let Some(e) = first_err(&flat) {
        return e;
    }
    if flat.iter().any(|t| matches!(t, E::Mat(_))) {
        return mat_add(flat);
    }
    let mut cnum: Option<E> = None;
    let mut terms: Vec<(E, E, String)> = Vec::new();
    for t in flat {
        if t.is_num() {
            cnum = Some(match cnum {
                None => t,
                Some(c) => num_add(&c, &t),
            });
            continue;
        }
        let (c, r) = split_coef(t);
        let k = key(&r);
        if let Some(slot) = terms.iter_mut().find(|x| x.2 == k) {
            slot.0 = num_add(&slot.0, &c);
        } else {
            terms.push((c, r, k));
        }
    }
    let mut out: Vec<(E, i64, String)> = Vec::new();
    for (c, r, k) in terms {
        if c.is_zero() {
            continue;
        }
        let d = degree(&r);
        let t = if c.is_one() && !matches!(c, E::F(_)) { r } else { mul_raw(c, r) };
        out.push((t, d, k));
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
    let mut terms: Vec<E> = out.into_iter().map(|x| x.0).collect();
    if let Some(c) = cnum {
        if !c.is_zero() || terms.is_empty() {
            if terms.is_empty() {
                return c;
            }
            terms.push(c);
        }
    }
    if terms.iter().any(|t| t.has_float()) && terms.iter().all(|t| t.is_const()) {
        return E::F(terms.iter().map(fval).sum());
    }
    match terms.len() {
        0 => n(0),
        1 => terms.pop().unwrap(),
        _ => E::Add(terms),
    }
}

fn mul_raw(c: E, r: E) -> E {
    match r {
        E::Mul(mut xs) => {
            xs.insert(0, c);
            E::Mul(xs)
        }
        x => E::Mul(vec![c, x]),
    }
}

pub fn neg(e: E) -> E {
    mul(vec![n(-1), e])
}

pub fn sub(a: E, b: E) -> E {
    add(vec![a, neg(b)])
}

pub fn div(a: E, b: E) -> E {
    if b.is_zero() {
        return E::Err("division by zero".into());
    }
    if let (E::Mat(_), false) = (&b, a.has_mat()) {
        return mul(vec![a, pow(b, n(-1))]);
    }
    mul(vec![a, pow(b, n(-1))])
}

pub fn mul(v: Vec<E>) -> E {
    let mut flat = Vec::new();
    for t in v {
        match t {
            E::Mul(xs) => flat.extend(xs),
            x => flat.push(x),
        }
    }
    if let Some(e) = first_err(&flat) {
        return e;
    }
    let mut mats: Vec<E> = Vec::new();
    let mut coef = n(1);
    let mut bases: Vec<(E, E, String)> = Vec::new();
    for f in flat {
        if let E::Mat(_) = f {
            mats.push(f);
            continue;
        }
        if f.is_num() {
            coef = num_mul(&coef, &f);
            continue;
        }
        let (b, e) = match f {
            E::Pow(b, e) => (*b, *e),
            x => (x, n(1)),
        };
        let k = key(&b);
        if let Some(slot) = bases.iter_mut().find(|x| x.2 == k) {
            slot.1 = add(vec![slot.1.clone(), e]);
        } else {
            bases.push((b, e, k));
        }
    }
    if coef.is_zero() && mats.is_empty() {
        return coef;
    }
    let mut factors: Vec<E> = Vec::new();
    for (b, e, _) in bases {
        let p = pow(b, e);
        match p {
            E::Err(_) => return p,
            x if x.is_num() => coef = num_mul(&coef, &x),
            E::Mul(xs) => {
                for x in xs {
                    if x.is_num() {
                        coef = num_mul(&coef, &x);
                    } else {
                        factors.push(x);
                    }
                }
            }
            x => factors.push(x),
        }
    }
    if matches!(coef, E::F(_)) && factors.iter().all(|f| f.is_const()) {
        let mut v = fval(&coef);
        for f in &factors {
            v *= eval_f(f);
        }
        coef = E::F(v);
        factors.clear();
    }
    factors.sort_by(|a, b| factor_rank(a).cmp(&factor_rank(b)).then_with(|| factor_key(a).cmp(&factor_key(b))));
    if !mats.is_empty() {
        let mut m = mats.remove(0);
        for other in mats {
            m = mat_mul(&m, &other);
            if m.is_err() {
                return m;
            }
        }
        let mut scal = factors;
        if !coef.is_one() {
            scal.insert(0, coef);
        }
        if scal.is_empty() {
            return m;
        }
        let s = if scal.len() == 1 { scal.pop().unwrap() } else { E::Mul(scal) };
        return mat_map(&m, |x| mul(vec![s.clone(), x.clone()]));
    }
    if factors.is_empty() {
        return coef;
    }
    if factors.len() == 1 && !coef.is_one() {
        if let E::Add(ts) = &factors[0] {
            return add(ts.iter().map(|t| mul(vec![coef.clone(), t.clone()])).collect());
        }
    }
    if coef.is_one() && !matches!(coef, E::F(_)) {
        if factors.len() == 1 {
            return factors.pop().unwrap();
        }
        return E::Mul(factors);
    }
    factors.insert(0, coef);
    E::Mul(factors)
}

fn pow_q(x: &Q, y: &Q) -> E {
    if y.is_integer() {
        let k = match y.to_integer().to_i64() {
            Some(k) => k,
            None => return E::F(to_f64(x).powf(to_f64(y))),
        };
        if x.is_zero() && k < 0 {
            return E::Err("division by zero".into());
        }
        let bits = digit_count(x.numer()).max(digit_count(x.denom())) as i64;
        if k.abs() > 100_000 || bits * k.abs() > 200_000 {
            return E::F(to_f64(x).powf(k as f64));
        }
        let r = Pow::pow(x, k.unsigned_abs() as u32);
        return E::N(if k < 0 { r.recip() } else { r });
    }
    let m = y.floor();
    let f = y - &m;
    let p = f.numer().to_u32().unwrap_or(0);
    let d = f.denom().to_u32().unwrap_or(0);
    if d == 0 || d > 64 || p == 0 || p > 64 {
        return E::Pow(Box::new(E::N(x.clone())), Box::new(E::N(y.clone())));
    }
    let base_m = match pow_q(x, &m) {
        E::N(v) => v,
        other => return other,
    };
    let xp = Pow::pow(x, p);
    let negative = xp.is_negative();
    if negative && d % 2 == 0 {
        return E::Err("complex result".into());
    }
    let xa = xp.abs();
    let (an, rn) = extract_root(xa.numer(), d);
    let (ad, rd) = extract_root(xa.denom(), d);
    let inner = &rn * Pow::pow(&rd, d - 1);
    let (a2, r2) = extract_root(&inner, d);
    let mut coef = Q::new(an * a2, ad * &rd) * base_m;
    if negative {
        coef = -coef;
    }
    if r2.is_one() {
        return E::N(coef);
    }
    let radical = E::Pow(Box::new(E::N(Q::from_integer(r2))), Box::new(E::N(Q::new(BigInt::one(), BigInt::from(d)))));
    if coef.is_one() {
        radical
    } else {
        E::Mul(vec![E::N(coef), radical])
    }
}

pub fn pow(b: E, e: E) -> E {
    if b.is_err() {
        return b;
    }
    if e.is_err() {
        return e;
    }
    if let E::Mat(_) = b {
        return match e.int() {
            Some(k) => mat_pow(&b, k),
            None => E::Err("matrices can only be raised to whole powers".into()),
        };
    }
    if e.is_zero() {
        return n(1);
    }
    if e.is_one() {
        return b;
    }
    if b.is_one() {
        return b;
    }
    match (&b, &e) {
        (E::N(x), E::N(y)) => return pow_q(x, y),
        (E::F(_), _) | (_, E::F(_)) if b.is_const() && e.is_const() => {
            let r = fval(&b).powf(fval(&e));
            return if r.is_nan() { E::Err("complex result".into()) } else { E::F(r) };
        }
        (E::N(x), _) if x.is_zero() => return n(0),
        _ => {}
    }
    if let (E::Eu, E::Fun(name, args)) = (&b, &e) {
        if name == "log" && args.len() == 1 {
            return args[0].clone();
        }
    }
    if let E::Pow(bb, ee) = &b {
        if e.int().is_some() || matches!(**bb, E::Eu | E::Pi) || (bb.is_num() && fval(bb) > 0.0) {
            return pow((**bb).clone(), mul(vec![(**ee).clone(), e]));
        }
    }
    if let (E::Mul(xs), Some(_)) = (&b, e.int()) {
        return mul(xs.iter().map(|x| pow(x.clone(), e.clone())).collect());
    }
    E::Pow(Box::new(b), Box::new(e))
}

fn pi_multiple(e: &E) -> Option<Q> {
    match e {
        E::Pi => Some(qi(1)),
        E::N(x) if x.is_zero() => Some(qi(0)),
        E::Mul(xs) if xs.len() == 2 => match (&xs[0], &xs[1]) {
            (E::N(c), E::Pi) => Some(c.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn surd(c: Q, r: i64) -> E {
    mul(vec![E::N(c), pow(n(r), half())])
}

fn sin_table(k: i64) -> Option<E> {
    let k = k.rem_euclid(24);
    let v = match k {
        0 | 12 => n(0),
        2 | 10 => nq(1, 2),
        3 | 9 => surd(q(1, 2), 2),
        4 | 8 => surd(q(1, 2), 3),
        6 => n(1),
        14 | 22 => nq(-1, 2),
        15 | 21 => surd(q(-1, 2), 2),
        16 | 20 => surd(q(-1, 2), 3),
        18 => n(-1),
        _ => return None,
    };
    Some(v)
}

fn twelfths(e: &E) -> Option<i64> {
    let m = pi_multiple(e)?;
    let t = m * qi(12);
    if t.is_integer() {
        t.to_integer().to_i64()
    } else {
        None
    }
}

pub fn eval_fun(name: &str, x: f64) -> f64 {
    match name {
        "sin" => x.sin(),
        "cos" => x.cos(),
        "tan" => x.tan(),
        "sec" => 1.0 / x.cos(),
        "csc" => 1.0 / x.sin(),
        "cot" => 1.0 / x.tan(),
        "asin" => x.asin(),
        "acos" => x.acos(),
        "atan" => x.atan(),
        "sinh" => x.sinh(),
        "cosh" => x.cosh(),
        "tanh" => x.tanh(),
        "asinh" => x.asinh(),
        "acosh" => x.acosh(),
        "atanh" => x.atanh(),
        "log" => x.ln(),
        "exp" => x.exp(),
        "sqrt" => x.sqrt(),
        "cbrt" => x.cbrt(),
        "abs" => x.abs(),
        "floor" => x.floor(),
        "ceiling" => x.ceil(),
        "round" => x.round(),
        "sign" => {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        }
        "factorial" => gamma(x + 1.0),
        "gamma" => gamma(x),
        "erf" => erf(x),
        _ => f64::NAN,
    }
}

fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let y = 1.0 - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736) * t + 0.254_829_592) * t * (-x * x).exp();
    if x >= 0.0 {
        y
    } else {
        -y
    }
}

pub fn fun(name: &str, args: Vec<E>) -> E {
    if let Some(e) = first_err(&args) {
        return e;
    }
    let one = args.len() == 1;
    if one {
        let a = &args[0];
        if let E::F(x) = a {
            let r = eval_fun(name, *x);
            return if r.is_nan() { E::Err("not a real number".into()) } else { E::F(r) };
        }
        match name {
            "sqrt" => return pow(a.clone(), half()),
            "cbrt" => return pow(a.clone(), nq(1, 3)),
            "exp" => return pow(E::Eu, a.clone()),
            "sin" | "cos" | "tan" => {
                if let Some(k) = twelfths(a) {
                    let s = sin_table(k);
                    let c = sin_table(k + 6);
                    let r = match name {
                        "sin" => s,
                        "cos" => c,
                        _ => match (s, c) {
                            (Some(s), Some(c)) => {
                                if c.is_zero() {
                                    return E::Err("tan is undefined there".into());
                                }
                                Some(div(s, c))
                            }
                            _ => None,
                        },
                    };
                    if let Some(r) = r {
                        return r;
                    }
                }
            }
            "asin" | "acos" | "atan" => {
                let k = key(a);
                let t: Option<E> = match (name, k.as_str()) {
                    (_, "0") if name != "acos" => Some(n(0)),
                    ("asin", "1") => Some(mul(vec![half(), E::Pi])),
                    ("asin", "-1") => Some(mul(vec![nq(-1, 2), E::Pi])),
                    ("asin", "1/2") => Some(mul(vec![nq(1, 6), E::Pi])),
                    ("asin", "-1/2") => Some(mul(vec![nq(-1, 6), E::Pi])),
                    ("asin", "sqrt(2)/2") => Some(mul(vec![nq(1, 4), E::Pi])),
                    ("asin", "sqrt(3)/2") => Some(mul(vec![nq(1, 3), E::Pi])),
                    ("acos", "0") => Some(mul(vec![half(), E::Pi])),
                    ("acos", "1") => Some(n(0)),
                    ("acos", "-1") => Some(E::Pi),
                    ("acos", "1/2") => Some(mul(vec![nq(1, 3), E::Pi])),
                    ("acos", "-1/2") => Some(mul(vec![nq(2, 3), E::Pi])),
                    ("acos", "sqrt(2)/2") => Some(mul(vec![nq(1, 4), E::Pi])),
                    ("acos", "sqrt(3)/2") => Some(mul(vec![nq(1, 6), E::Pi])),
                    ("atan", "1") => Some(mul(vec![nq(1, 4), E::Pi])),
                    ("atan", "-1") => Some(mul(vec![nq(-1, 4), E::Pi])),
                    ("atan", "sqrt(3)") => Some(mul(vec![nq(1, 3), E::Pi])),
                    _ => None,
                };
                if let Some(t) = t {
                    return t;
                }
                if a.is_const() && name != "atan" && fval(a).abs() > 1.0 {
                    return E::Err("complex result".into());
                }
            }
            "log" => {
                if a.is_one() {
                    return n(0);
                }
                if let E::Eu = a {
                    return n(1);
                }
                if let E::Pow(b, e) = a {
                    if matches!(**b, E::Eu) {
                        return (**e).clone();
                    }
                }
                if let E::N(x) = a {
                    if x.is_zero() {
                        return E::Err("log of zero".into());
                    }
                    if x.is_negative() {
                        return E::Err("complex result".into());
                    }
                }
            }
            "abs" => {
                if let E::N(x) = a {
                    return E::N(x.abs());
                }
                if a.is_const() {
                    let v = eval_f(a);
                    if v >= 0.0 {
                        return a.clone();
                    }
                    return neg(a.clone());
                }
            }
            "floor" | "ceiling" | "round" | "sign" => {
                if let E::N(x) = a {
                    let r = match name {
                        "floor" => x.floor(),
                        "ceiling" => x.ceil(),
                        "round" => (x + q(1, 2)).floor(),
                        _ => qi(if x.is_positive() { 1 } else if x.is_negative() { -1 } else { 0 }),
                    };
                    return E::N(r);
                }
                if a.is_const() {
                    let v = eval_fun(name, eval_f(a));
                    return E::N(Q::from_integer(BigInt::from(v as i64)));
                }
            }
            "factorial" => {
                if let Some(k) = a.int() {
                    if k < 0 {
                        return E::Err("factorial of a negative number".into());
                    }
                    if k <= 20000 {
                        return E::N(Q::from_integer(factorial(k as u64)));
                    }
                    return E::Err("number too large".into());
                }
            }
            "gamma" => {
                if let Some(k) = a.int() {
                    if k >= 1 && k <= 20001 {
                        return E::N(Q::from_integer(factorial((k - 1) as u64)));
                    }
                }
            }
            _ => {}
        }
    }
    E::Fun(name.to_string(), args)
}

pub fn eval_f(e: &E) -> f64 {
    match e {
        E::N(x) => to_f64(x),
        E::F(f) => *f,
        E::Pi => std::f64::consts::PI,
        E::Eu => std::f64::consts::E,
        E::Add(xs) => xs.iter().map(eval_f).sum(),
        E::Mul(xs) => xs.iter().map(eval_f).product(),
        E::Pow(b, x) => eval_f(b).powf(eval_f(x)),
        E::Fun(name, args) if args.len() == 1 => eval_fun(name, eval_f(&args[0])),
        E::Fun(name, args) if name == "log" && args.len() == 2 => eval_f(&args[0]).ln() / eval_f(&args[1]).ln(),
        _ => f64::NAN,
    }
}

pub fn to_float(e: &E) -> E {
    match e {
        E::N(x) if !x.is_integer() => E::F(to_f64(x)),
        E::Pi | E::Eu => E::F(eval_f(e)),
        E::Add(xs) => add(xs.iter().map(to_float).collect()),
        E::Mul(xs) => mul(xs.iter().map(to_float).collect()),
        E::Pow(b, x) => {
            if e.is_const() {
                E::F(eval_f(e))
            } else {
                let xe = if x.int().is_some() { (**x).clone() } else { to_float(x) };
                pow(to_float(b), xe)
            }
        }
        E::Fun(name, args) => {
            if e.is_const() {
                E::F(eval_f(e))
            } else {
                fun(name, args.iter().map(to_float).collect())
            }
        }
        E::Mat(rows) => E::Mat(rows.iter().map(|r| r.iter().map(to_float).collect()).collect()),
        x => x.clone(),
    }
}

pub fn subst(e: &E, v: &str, val: &E) -> E {
    match e {
        E::S(s) if s == v => val.clone(),
        E::Add(xs) => add(xs.iter().map(|x| subst(x, v, val)).collect()),
        E::Mul(xs) => mul(xs.iter().map(|x| subst(x, v, val)).collect()),
        E::Pow(b, x) => pow(subst(b, v, val), subst(x, v, val)),
        E::Fun(name, args) => fun(name, args.iter().map(|x| subst(x, v, val)).collect()),
        E::Mat(rows) => E::Mat(rows.iter().map(|r| r.iter().map(|x| subst(x, v, val)).collect()).collect()),
        x => x.clone(),
    }
}

pub fn diff(e: &E, x: &str) -> Result<E, String> {
    if !e.has(x) {
        return Ok(n(0));
    }
    Ok(match e {
        E::S(_) => n(1),
        E::Add(xs) => add(xs.iter().map(|t| diff(t, x)).collect::<Result<Vec<_>, _>>()?),
        E::Mul(xs) => {
            let mut terms = Vec::new();
            for i in 0..xs.len() {
                if !xs[i].has(x) {
                    continue;
                }
                let mut f = xs.clone();
                f[i] = diff(&xs[i], x)?;
                terms.push(mul(f));
            }
            add(terms)
        }
        E::Pow(b, k) => {
            if !k.has(x) {
                mul(vec![(**k).clone(), pow((**b).clone(), sub((**k).clone(), n(1))), diff(b, x)?])
            } else if !b.has(x) {
                mul(vec![e.clone(), fun("log", vec![(**b).clone()]), diff(k, x)?])
            } else {
                mul(vec![
                    e.clone(),
                    add(vec![mul(vec![diff(k, x)?, fun("log", vec![(**b).clone()])]), mul(vec![(**k).clone(), diff(b, x)?, pow((**b).clone(), n(-1))])]),
                ])
            }
        }
        E::Fun(name, args) if args.len() == 1 => {
            let u = &args[0];
            let du = diff(u, x)?;
            let outer = match name.as_str() {
                "sin" => fun("cos", vec![u.clone()]),
                "cos" => neg(fun("sin", vec![u.clone()])),
                "tan" => add(vec![pow(fun("tan", vec![u.clone()]), n(2)), n(1)]),
                "sec" => mul(vec![fun("sec", vec![u.clone()]), fun("tan", vec![u.clone()])]),
                "csc" => neg(mul(vec![fun("csc", vec![u.clone()]), fun("cot", vec![u.clone()])])),
                "cot" => neg(add(vec![pow(fun("cot", vec![u.clone()]), n(2)), n(1)])),
                "log" => pow(u.clone(), n(-1)),
                "asin" => pow(sub(n(1), pow(u.clone(), n(2))), nq(-1, 2)),
                "acos" => neg(pow(sub(n(1), pow(u.clone(), n(2))), nq(-1, 2))),
                "atan" => pow(add(vec![pow(u.clone(), n(2)), n(1)]), n(-1)),
                "sinh" => fun("cosh", vec![u.clone()]),
                "cosh" => fun("sinh", vec![u.clone()]),
                "tanh" => sub(n(1), pow(fun("tanh", vec![u.clone()]), n(2))),
                "asinh" => pow(add(vec![pow(u.clone(), n(2)), n(1)]), nq(-1, 2)),
                "abs" => fun("sign", vec![u.clone()]),
                _ => return Err(format!("needs symbolic math to differentiate {}", name)),
            };
            mul(vec![outer, du])
        }
        E::Mat(rows) => E::Mat(rows.iter().map(|r| r.iter().map(|v| diff(v, x)).collect::<Result<Vec<_>, _>>()).collect::<Result<Vec<_>, _>>()?),
        _ => return Err("needs symbolic math".into()),
    })
}

pub fn expand(e: &E) -> E {
    match e {
        E::Add(xs) => add(xs.iter().map(expand).collect()),
        E::Mul(xs) => {
            let parts: Vec<E> = xs.iter().map(expand).collect();
            let mut acc: Vec<E> = vec![n(1)];
            for p in parts {
                let terms = match p {
                    E::Add(ts) => ts,
                    x => vec![x],
                };
                if acc.len() * terms.len() > 4000 {
                    return e.clone();
                }
                let mut next = Vec::new();
                for a in &acc {
                    for t in &terms {
                        next.push(mul(vec![a.clone(), t.clone()]));
                    }
                }
                acc = next;
            }
            add(acc)
        }
        E::Pow(b, k) => match (k.int(), &**b) {
            (Some(m), E::Add(_)) if (2..=12).contains(&m) => {
                let base = expand(b);
                let mut r = base.clone();
                for _ in 1..m {
                    r = distribute(&r, &base);
                }
                r
            }
            _ => pow(expand(b), (**k).clone()),
        },
        _ => e.clone(),
    }
}

fn distribute(a: &E, b: &E) -> E {
    let ta = match a {
        E::Add(ts) => ts.clone(),
        x => vec![x.clone()],
    };
    let tb = match b {
        E::Add(ts) => ts.clone(),
        x => vec![x.clone()],
    };
    if ta.len() * tb.len() > 4000 {
        return mul(vec![a.clone(), b.clone()]);
    }
    let mut out = Vec::new();
    for x in &ta {
        for y in &tb {
            out.push(expand(&mul(vec![x.clone(), y.clone()])));
        }
    }
    add(out)
}

pub fn poly(e: &E, x: &str) -> Option<Vec<E>> {
    let ex = expand(e);
    let terms = match ex {
        E::Add(ts) => ts,
        t => vec![t],
    };
    let mut coeffs: Vec<Vec<E>> = Vec::new();
    for t in terms {
        let factors = match t {
            E::Mul(fs) => fs,
            f => vec![f],
        };
        let mut deg = 0usize;
        let mut rest = Vec::new();
        for f in factors {
            match &f {
                E::S(s) if s == x => deg += 1,
                E::Pow(b, k) if matches!(&**b, E::S(s) if s == x) => match k.int() {
                    Some(m) if (0..=64).contains(&m) => deg += m as usize,
                    _ => return None,
                },
                other if other.has(x) => return None,
                _ => rest.push(f),
            }
        }
        while coeffs.len() <= deg {
            coeffs.push(Vec::new());
        }
        coeffs[deg].push(mul(rest));
    }
    let mut out: Vec<E> = coeffs.into_iter().map(add).collect();
    while out.len() > 1 && out.last().map(|c| c.is_zero()).unwrap_or(false) {
        out.pop();
    }
    if out.is_empty() {
        out.push(n(0));
    }
    Some(out)
}

fn linear_in(u: &E, x: &str) -> Option<(E, E)> {
    let p = poly(u, x)?;
    if p.len() == 2 && !p[1].is_zero() {
        Some((p[1].clone(), p[0].clone()))
    } else {
        None
    }
}

pub fn integrate(e: &E, x: &str) -> Option<E> {
    let xs = sym(x);
    if !e.has(x) {
        return Some(mul(vec![e.clone(), xs]));
    }
    match e {
        E::Add(ts) => {
            let mut out = Vec::new();
            for t in ts {
                out.push(integrate(t, x)?);
            }
            Some(add(out))
        }
        E::S(_) => Some(mul(vec![half(), pow(xs, n(2))])),
        E::Pow(b, k) => {
            if let (E::S(s), false) = (&**b, k.has(x)) {
                if s == x {
                    if key(k) == "-1" {
                        return Some(fun("log", vec![xs]));
                    }
                    let k1 = add(vec![(**k).clone(), n(1)]);
                    return Some(div(pow(xs, k1.clone()), k1));
                }
            }
            if !b.has(x) {
                let (a, _) = linear_in(k, x)?;
                let lnb = if matches!(**b, E::Eu) { n(1) } else { fun("log", vec![(**b).clone()]) };
                return Some(div(e.clone(), mul(vec![a, lnb])));
            }
            if let Some(m) = k.int() {
                if m >= 2 {
                    let ex = expand(e);
                    if ex != *e {
                        return integrate(&ex, x);
                    }
                }
                if let Some((a, _)) = linear_in(b, x) {
                    if m == -1 {
                        return Some(div(fun("log", vec![(**b).clone()]), a));
                    }
                    return Some(div(pow((**b).clone(), n(m + 1)), mul(vec![a, n(m + 1)])));
                }
            }
            None
        }
        E::Fun(name, args) if args.len() == 1 => {
            let (a, _) = linear_in(&args[0], x)?;
            let u = args[0].clone();
            let r = match name.as_str() {
                "sin" => neg(fun("cos", vec![u])),
                "cos" => fun("sin", vec![u]),
                "sinh" => fun("cosh", vec![u]),
                "cosh" => fun("sinh", vec![u]),
                _ => return None,
            };
            Some(div(r, a))
        }
        E::Mul(fs) => {
            let (c, v): (Vec<E>, Vec<E>) = fs.iter().cloned().partition(|f| !f.has(x));
            if !c.is_empty() {
                let inner = mul(v);
                return Some(mul(vec![mul(c), integrate(&inner, x)?]));
            }
            let ex = expand(e);
            if ex != *e {
                return integrate(&ex, x);
            }
            None
        }
        _ => None,
    }
}

pub fn mat_map(m: &E, f: impl Fn(&E) -> E) -> E {
    match m {
        E::Mat(rows) => E::Mat(rows.iter().map(|r| r.iter().map(&f).collect()).collect()),
        x => f(x),
    }
}

fn dims(m: &E) -> (usize, usize) {
    match m {
        E::Mat(rows) => (rows.len(), rows.first().map(|r| r.len()).unwrap_or(0)),
        _ => (0, 0),
    }
}

fn mat_add(terms: Vec<E>) -> E {
    let mut acc: Option<E> = None;
    for t in terms {
        if !matches!(t, E::Mat(_)) {
            if t.is_zero() {
                continue;
            }
            return E::Err("can't add a number to a matrix".into());
        }
        acc = Some(match acc {
            None => t,
            Some(a) => {
                if dims(&a) != dims(&t) {
                    return E::Err("matrix sizes don't match".into());
                }
                let (E::Mat(ra), E::Mat(rb)) = (&a, &t) else { unreachable!() };
                E::Mat(ra.iter().zip(rb).map(|(x, y)| x.iter().zip(y).map(|(p, q)| add(vec![p.clone(), q.clone()])).collect()).collect())
            }
        });
    }
    acc.unwrap_or(n(0))
}

pub fn mat_mul(a: &E, b: &E) -> E {
    let (E::Mat(ra), E::Mat(rb)) = (a, b) else { return E::Err("not a matrix".into()) };
    let (_, ac) = dims(a);
    let (br, bc) = dims(b);
    if ac != br {
        return E::Err("matrix sizes don't match for multiplication".into());
    }
    E::Mat(ra.iter().map(|row| (0..bc).map(|j| add((0..ac).map(|k| mul(vec![row[k].clone(), rb[k][j].clone()])).collect())).collect()).collect())
}

pub fn identity(k: usize) -> E {
    E::Mat((0..k).map(|i| (0..k).map(|j| n((i == j) as i64)).collect()).collect())
}

fn mat_pow(m: &E, k: i64) -> E {
    let (r, c) = dims(m);
    if r != c {
        return E::Err("only square matrices have powers".into());
    }
    if k < 0 {
        let inv = mat_inv(m);
        if inv.is_err() {
            return inv;
        }
        return mat_pow(&inv, -k);
    }
    if k > 1000 {
        return E::Err("power too large".into());
    }
    let mut out = identity(r);
    for _ in 0..k {
        out = mat_mul(&out, m);
    }
    out
}

pub fn transpose(m: &E) -> E {
    let E::Mat(rows) = m else { return m.clone() };
    let (r, c) = dims(m);
    E::Mat((0..c).map(|j| (0..r).map(|i| rows[i][j].clone()).collect()).collect())
}

pub fn det(m: &E) -> E {
    let E::Mat(rows) = m else { return E::Err("det needs a matrix".into()) };
    let (r, c) = dims(m);
    if r != c || r == 0 {
        return E::Err("det needs a square matrix".into());
    }
    if r == 1 {
        return rows[0][0].clone();
    }
    if r > 8 {
        return E::Err("matrix too large".into());
    }
    let mut terms = Vec::new();
    for j in 0..c {
        let minor = E::Mat(rows[1..].iter().map(|row| row.iter().enumerate().filter(|(k, _)| *k != j).map(|(_, v)| v.clone()).collect()).collect());
        let sign = if j % 2 == 0 { n(1) } else { n(-1) };
        terms.push(mul(vec![sign, rows[0][j].clone(), det(&minor)]));
    }
    add(terms)
}

pub fn mat_inv(m: &E) -> E {
    let E::Mat(rows) = m else { return pow(m.clone(), n(-1)) };
    let (r, c) = dims(m);
    if r != c {
        return E::Err("only square matrices have inverses".into());
    }
    let d = det(m);
    if d.is_zero() {
        return E::Err("the matrix isn't invertible".into());
    }
    let mut cof = Vec::new();
    for i in 0..r {
        let mut row = Vec::new();
        for j in 0..c {
            if r == 1 {
                row.push(n(1));
                continue;
            }
            let minor = E::Mat(rows.iter().enumerate().filter(|(a, _)| *a != i).map(|(_, rr)| rr.iter().enumerate().filter(|(b, _)| *b != j).map(|(_, v)| v.clone()).collect()).collect());
            let sign = if (i + j) % 2 == 0 { n(1) } else { n(-1) };
            row.push(mul(vec![sign, det(&minor)]));
        }
        cof.push(row);
    }
    let adj = transpose(&E::Mat(cof));
    mat_map(&adj, |x| div(x.clone(), d.clone()))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Plain,
    Uni,
}

fn neg_coef(e: &E) -> bool {
    match e {
        E::N(x) => x.is_negative(),
        E::F(f) => *f < 0.0,
        E::Mul(xs) => xs.first().map(neg_coef).unwrap_or(false),
        _ => false,
    }
}

fn fmt_float(f: f64) -> String {
    fmt_f(f, 15)
}

fn sym_plain(s: &str, mode: Mode) -> String {
    if mode == Mode::Uni {
        let g = match s {
            "alpha" => "α",
            "beta" => "β",
            "gamma" => "γ",
            "delta" => "δ",
            "epsilon" => "ε",
            "theta" => "θ",
            "lambda" => "λ",
            "mu" => "μ",
            "sigma" => "σ",
            "omega" => "ω",
            "phi" => "φ",
            "tau" => "τ",
            "rho" => "ρ",
            "psi" => "ψ",
            _ => "",
        };
        if !g.is_empty() {
            return g.into();
        }
    }
    s.to_string()
}

fn split_frac(xs: &[E]) -> (Vec<E>, Vec<E>) {
    let mut num = Vec::new();
    let mut den = Vec::new();
    for x in xs {
        match x {
            E::N(qv) if !qv.is_integer() => {
                if !qv.numer().is_one() {
                    num.push(E::N(Q::from_integer(qv.numer().clone())));
                }
                den.push(E::N(Q::from_integer(qv.denom().clone())));
            }
            E::Pow(b, k) if neg_coef(k) && k.is_num() => {
                let pk = neg((**k).clone());
                den.push(if pk.is_one() { (**b).clone() } else { E::Pow(b.clone(), Box::new(pk)) });
            }
            other => num.push(other.clone()),
        }
    }
    (num, den)
}

pub fn print(e: &E, mode: Mode) -> String {
    match e {
        E::N(x) => x.to_string(),
        E::F(f) => fmt_float(*f),
        E::S(s) => sym_plain(s, mode),
        E::Pi => if mode == Mode::Uni { "π".into() } else { "pi".into() },
        E::Eu => if mode == Mode::Uni { "e".into() } else { "E".into() },
        E::Err(m) => m.clone(),
        E::Add(xs) => {
            let mut s = String::new();
            for (i, t) in xs.iter().enumerate() {
                if i == 0 {
                    s += &print(t, mode);
                } else if neg_coef(t) {
                    s += if mode == Mode::Uni { " − " } else { " - " };
                    s += &print(&neg(t.clone()), mode);
                } else {
                    s += " + ";
                    s += &print(t, mode);
                }
            }
            s
        }
        E::Mul(xs) => {
            if neg_coef(e) {
                let inner = print(&neg(e.clone()), mode);
                return format!("-{}", inner);
            }
            let (num, den) = split_frac(xs);
            let star = if mode == Mode::Uni { "·" } else { "*" };
            let wrap = |f: &E| -> String {
                let s = print(f, mode);
                if matches!(f, E::Add(_)) { format!("({})", s) } else { s }
            };
            let ns = if num.is_empty() { "1".to_string() } else { num.iter().map(wrap).collect::<Vec<_>>().join(star) };
            if den.is_empty() {
                return ns;
            }
            let ds: Vec<String> = den.iter().map(wrap).collect();
            if ds.len() == 1 && !matches!(den[0], E::Mul(_)) {
                format!("{}/{}", ns, ds[0])
            } else {
                format!("{}/({})", ns, ds.join(star))
            }
        }
        E::Pow(b, k) => {
            if key(k) == "1/2" {
                return if mode == Mode::Uni {
                    let s = print(b, mode);
                    if matches!(**b, E::N(_) | E::S(_)) { format!("√{}", s) } else { format!("√({})", s) }
                } else {
                    format!("sqrt({})", print(b, mode))
                };
            }
            if neg_coef(k) && k.is_num() {
                return format!("1/{}", print(&pow((**b).clone(), neg((**k).clone())), mode));
            }
            let bs = print(b, mode);
            let bs = if matches!(**b, E::Add(_) | E::Mul(_) | E::Pow(..)) || neg_coef(b) || matches!(&**b, E::N(x) if !x.is_integer()) { format!("({})", bs) } else { bs };
            if mode == Mode::Uni {
                if let Some(m) = k.int() {
                    return format!("{}{}", bs, superscript(&m.to_string()));
                }
            }
            let ks = print(k, mode);
            let ks = if matches!(**k, E::Add(_) | E::Mul(_)) || matches!(&**k, E::N(x) if !x.is_integer()) || neg_coef(k) { format!("({})", ks) } else { ks };
            format!("{}^{}", bs, ks)
        }
        E::Fun(name, args) => {
            if name == "factorial" && args.len() == 1 {
                let s = print(&args[0], mode);
                return if matches!(args[0], E::N(_) | E::S(_)) { format!("{}!", s) } else { format!("({})!", s) };
            }
            format!("{}({})", name, args.iter().map(|a| print(a, mode)).collect::<Vec<_>>().join(", "))
        }
        E::Mat(rows) => format!("[{}]", rows.iter().map(|r| format!("[{}]", r.iter().map(|x| print(x, mode)).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join(", ")),
    }
}

pub fn sym_latex(s: &str) -> String {
    let (base, subs) = match s.split_once('_') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let b = if GREEK.contains(&base) || ["Gamma", "Delta", "Theta", "Lambda", "Xi", "Pi", "Sigma", "Phi", "Psi", "Omega"].contains(&base) {
        format!("\\{}", base)
    } else if base.chars().count() > 1 {
        format!("\\mathit{{{}}}", base)
    } else {
        base.to_string()
    };
    match subs {
        Some(sb) => format!("{}_{{{}}}", b, sb),
        None => b,
    }
}

fn latex_num(x: &Q) -> String {
    if x.is_integer() {
        return x.to_string();
    }
    let sign = if x.is_negative() { "- " } else { "" };
    format!("{}\\frac{{{}}}{{{}}}", sign, x.numer().abs(), x.denom())
}

const TEXFUN: &[&str] = &["sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "coth", "log", "exp", "det", "gcd", "max", "min", "arg"];

fn latex_needs_parens(f: &E) -> bool {
    matches!(f, E::Add(_)) || neg_coef(f)
}

pub fn latex(e: &E) -> String {
    match e {
        E::N(x) => latex_num(x),
        E::F(f) => sci_latex(&fmt_float(*f)),
        E::S(s) => sym_latex(s),
        E::Pi => "\\pi".into(),
        E::Eu => "e".into(),
        E::Err(m) => format!("\\text{{{}}}", m),
        E::Add(xs) => {
            let mut s = String::new();
            for (i, t) in xs.iter().enumerate() {
                if i == 0 {
                    s += &latex(t);
                } else if neg_coef(t) {
                    s += " - ";
                    s += &latex(&neg(t.clone()));
                } else {
                    s += " + ";
                    s += &latex(t);
                }
            }
            s
        }
        E::Mul(xs) => {
            if neg_coef(e) {
                return format!("- {}", latex(&neg(e.clone())));
            }
            let (num, den) = split_frac(xs);
            let join = |fs: &[E]| -> String {
                let mut s = String::new();
                for (i, f) in fs.iter().enumerate() {
                    let t = if latex_needs_parens(f) { format!("\\left({}\\right)", latex(f)) } else { latex(f) };
                    if i > 0 {
                        let prev_num = fs[i - 1].is_num();
                        s += if prev_num && f.is_num() { " \\cdot " } else { " " };
                    }
                    s += &t;
                }
                s
            };
            let ns = if num.is_empty() { "1".to_string() } else { join(&num) };
            if den.is_empty() {
                ns
            } else {
                format!("\\frac{{{}}}{{{}}}", ns, join(&den))
            }
        }
        E::Pow(b, k) => {
            let ks = key(k);
            if ks == "1/2" {
                return format!("\\sqrt{{{}}}", latex(b));
            }
            if let E::N(x) = &**k {
                if x.numer().is_one() && !x.is_integer() {
                    return format!("\\sqrt[{}]{{{}}}", x.denom(), latex(b));
                }
                if x.is_negative() {
                    return format!("\\frac{{1}}{{{}}}", latex(&pow((**b).clone(), neg((**k).clone()))));
                }
            }
            if let (E::Fun(name, args), Some(m)) = (&**b, k.int()) {
                if m > 0 && args.len() == 1 && TEXFUN.contains(&name.as_str()) && name != "log" {
                    return format!("\\{}^{{{}}}{{\\left({} \\right)}}", name, m, latex(&args[0]));
                }
            }
            let bs = latex(b);
            let bs = if matches!(**b, E::Add(_) | E::Mul(_) | E::Pow(..) | E::Fun(..)) || neg_coef(b) || matches!(&**b, E::N(x) if !x.is_integer()) {
                format!("\\left({}\\right)", bs)
            } else {
                bs
            };
            format!("{}^{{{}}}", bs, latex(k))
        }
        E::Fun(name, args) => {
            let inner = args.iter().map(latex).collect::<Vec<_>>().join(", ");
            match name.as_str() {
                "abs" => format!("\\left|{}\\right|", inner),
                "floor" => format!("\\left\\lfloor{{{}}}\\right\\rfloor", inner),
                "ceiling" => format!("\\left\\lceil{{{}}}\\right\\rceil", inner),
                "factorial" => {
                    if matches!(args[0], E::N(_) | E::S(_)) {
                        format!("{}!", inner)
                    } else {
                        format!("\\left({}\\right)!", inner)
                    }
                }
                n if TEXFUN.contains(&n) => format!("\\{}{{\\left({} \\right)}}", n, inner),
                n if n.chars().count() == 1 || n.ends_with('\'') => format!("{}{{\\left({} \\right)}}", n, inner),
                n => format!("\\operatorname{{{}}}{{\\left({} \\right)}}", n, inner),
            }
        }
        E::Mat(rows) => format!("\\left[\\begin{{matrix}}{}\\end{{matrix}}\\right]", rows.iter().map(|r| r.iter().map(latex).collect::<Vec<_>>().join(" & ")).collect::<Vec<_>>().join("\\\\")),
    }
}

pub fn js(e: &E, vars: &[&str]) -> Option<String> {
    Some(match e {
        E::N(x) => {
            let f = to_f64(x);
            if x.is_integer() && f.abs() < 1e15 {
                x.to_string()
            } else {
                format!("{:e}", f)
            }
        }
        E::F(f) => format!("{:e}", f),
        E::S(s) => {
            if vars.contains(&s.as_str()) {
                s.clone()
            } else {
                return None;
            }
        }
        E::Pi => "Math.PI".into(),
        E::Eu => "Math.E".into(),
        E::Add(xs) => format!("({})", xs.iter().map(|x| js(x, vars)).collect::<Option<Vec<_>>>()?.join(" + ")),
        E::Mul(xs) => format!("({})", xs.iter().map(|x| js(x, vars)).collect::<Option<Vec<_>>>()?.join("*")),
        E::Pow(b, k) => {
            if key(k) == "1/2" {
                format!("Math.sqrt({})", js(b, vars)?)
            } else if matches!(**b, E::Eu) {
                format!("Math.exp({})", js(k, vars)?)
            } else {
                format!("Math.pow({}, {})", js(b, vars)?, js(k, vars)?)
            }
        }
        E::Fun(name, args) => {
            let a = args.iter().map(|x| js(x, vars)).collect::<Option<Vec<_>>>()?;
            let f = match name.as_str() {
                "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "asinh" | "acosh" | "atanh" | "exp" | "sqrt" | "cbrt" | "abs" | "floor" | "sign" | "round" => format!("Math.{}", name),
                "ceiling" => "Math.ceil".into(),
                "log" if a.len() == 2 => return Some(format!("(Math.log({})/Math.log({}))", a[0], a[1])),
                "log" => "Math.log".into(),
                "sec" => return Some(format!("(1/Math.cos({}))", a[0])),
                "csc" => return Some(format!("(1/Math.sin({}))", a[0])),
                "cot" => return Some(format!("(1/Math.tan({}))", a[0])),
                _ => return None,
            };
            format!("{}({})", f, a.join(", "))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x() -> E {
        sym("x")
    }

    #[test]
    fn collects_like_terms() {
        let e = add(vec![mul(vec![n(2), x()]), n(3), mul(vec![n(3), x()])]);
        assert_eq!(key(&e), "5*x + 3");
        assert_eq!(latex(&e), "5 x + 3");
        let p = mul(vec![x(), x(), n(2)]);
        assert_eq!(latex(&p), "2 x^{2}");
    }

    #[test]
    fn exact_roots() {
        assert_eq!(latex(&pow(n(8), half())), "2 \\sqrt{2}");
        assert_eq!(latex(&pow(n(2), nq(-1, 2))), "\\frac{\\sqrt{2}}{2}");
        assert_eq!(pow(n(27), nq(1, 3)), n(3));
        assert_eq!(mul(vec![pow(n(2), half()), pow(n(2), half())]), n(2));
        assert!(pow(n(-4), half()).is_err());
    }

    #[test]
    fn trig_table() {
        assert_eq!(fun("sin", vec![mul(vec![nq(1, 6), E::Pi])]), half());
        assert_eq!(fun("cos", vec![E::Pi]), n(-1));
        assert_eq!(key(&fun("cos", vec![mul(vec![nq(1, 4), E::Pi])])), "sqrt(2)/2");
        assert_eq!(fun("asin", vec![half()]), mul(vec![nq(1, 6), E::Pi]));
    }

    #[test]
    fn derivatives() {
        let e = pow(x(), n(3));
        assert_eq!(latex(&diff(&e, "x").unwrap()), "3 x^{2}");
        let s = mul(vec![pow(x(), n(3)), fun("sin", vec![x()])]);
        assert_eq!(key(&diff(&s, "x").unwrap()), "x^3*cos(x) + 3*x^2*sin(x)");
        assert_eq!(key(&diff(&fun("log", vec![x()]), "x").unwrap()), "1/x");
    }

    #[test]
    fn integrals() {
        assert_eq!(key(&integrate(&pow(x(), n(2)), "x").unwrap()), "x^3/3");
        assert_eq!(key(&integrate(&fun("cos", vec![mul(vec![n(2), x()])]), "x").unwrap()), "sin(2*x)/2");
        assert_eq!(key(&integrate(&pow(x(), n(-1)), "x").unwrap()), "log(x)");
        assert!(integrate(&pow(fun("sin", vec![x()]), n(2)), "x").is_none());
    }

    #[test]
    fn polynomials() {
        let e = expand(&pow(add(vec![x(), n(1)]), n(2)));
        assert_eq!(key(&e), "x^2 + 2*x + 1");
        let p = poly(&e, "x").unwrap();
        assert_eq!(p, vec![n(1), n(2), n(1)]);
    }

    #[test]
    fn matrices() {
        let m = E::Mat(vec![vec![n(1), n(2)], vec![n(3), n(4)]]);
        assert_eq!(det(&m), n(-2));
        assert_eq!(key(&pow(m.clone(), n(-1))), "[[-2, 1], [3/2, -1/2]]");
        assert_eq!(key(&mul(vec![m.clone(), identity(2)])), key(&m));
    }

    #[test]
    fn printing() {
        assert_eq!(print(&add(vec![pow(x(), n(2)), E::Pi]), Mode::Uni), "x² + π");
        assert_eq!(latex(&fun("sin", vec![x()])), "\\sin{\\left(x \\right)}");
        assert_eq!(js(&add(vec![pow(x(), n(2)), fun("sin", vec![x()])]), &["x"]).unwrap(), "(Math.pow(x, 2) + Math.sin(x))");
        assert!(js(&sym("window"), &["x"]).is_none());
    }
}
