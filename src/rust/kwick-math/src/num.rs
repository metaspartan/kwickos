use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Pow, Signed, ToPrimitive, Zero};

pub type Q = BigRational;

pub fn qi(n: i64) -> Q {
    Q::from_integer(BigInt::from(n))
}

pub fn q(n: i64, d: i64) -> Q {
    Q::new(BigInt::from(n), BigInt::from(d))
}

pub fn ten_pow(e: u32) -> BigInt {
    Pow::pow(BigInt::from(10), e)
}

pub fn pow10(e: i64) -> Q {
    if e >= 0 {
        Q::from_integer(ten_pow(e as u32))
    } else {
        Q::new(BigInt::one(), ten_pow((-e) as u32))
    }
}

pub fn parse_decimal(s: &str) -> Option<Q> {
    let s = s.trim();
    let (mant, exp) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], s[i + 1..].parse::<i64>().ok()?),
        None => (s, 0),
    };
    let (ip, fp) = match mant.find('.') {
        Some(i) => (&mant[..i], &mant[i + 1..]),
        None => (mant, ""),
    };
    let digits = format!("{}{}", ip, fp);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: BigInt = digits.parse().ok()?;
    let e = exp - fp.len() as i64;
    if e.abs() > 4000 {
        return None;
    }
    Some(Q::from_integer(n) * pow10(e))
}

pub fn to_f64(x: &Q) -> f64 {
    if let Some(f) = x.to_f64() {
        if f.is_finite() {
            return f;
        }
    }
    let n = x.numer().to_f64().unwrap_or(f64::NAN);
    let d = x.denom().to_f64().unwrap_or(f64::NAN);
    n / d
}

pub fn from_f64(f: f64) -> Option<Q> {
    Q::from_float(f)
}

pub fn digit_count(n: &BigInt) -> usize {
    let s = n.abs().to_string();
    s.len()
}

fn layout(neg: bool, digits: &str, e: i64) -> String {
    let d = digits.trim_end_matches('0');
    let d = if d.is_empty() { "0" } else { d };
    let sign = if neg { "-" } else { "" };
    if !(-6..15).contains(&e) {
        let mant = if d.len() > 1 { format!("{}.{}", &d[..1], &d[1..]) } else { d.to_string() };
        return format!("{}{}e{}{}", sign, mant, if e >= 0 { "+" } else { "-" }, e.abs());
    }
    if e >= 0 {
        let il = (e + 1) as usize;
        if d.len() <= il {
            format!("{}{}{}", sign, d, "0".repeat(il - d.len()))
        } else {
            format!("{}{}.{}", sign, &d[..il], &d[il..])
        }
    } else {
        format!("{}0.{}{}", sign, "0".repeat((-e - 1) as usize), d)
    }
}

pub fn fmt_q(x: &Q, digits: usize) -> String {
    if x.is_zero() {
        return "0".into();
    }
    let digits = digits.clamp(1, 400);
    let neg = x.is_negative();
    let a = x.abs();
    let mut e = digit_count(a.numer()) as i64 - digit_count(a.denom()) as i64;
    loop {
        if pow10(e) > a {
            e -= 1;
        } else if pow10(e + 1) <= a {
            e += 1;
        } else {
            break;
        }
    }
    let half = q(1, 2);
    let mut n = (&a * pow10(digits as i64 - 1 - e) + &half).floor().to_integer();
    if digit_count(&n) > digits {
        e += 1;
        n = (&a * pow10(digits as i64 - 1 - e) + &half).floor().to_integer();
    }
    layout(neg, &n.to_string(), e)
}

pub fn fmt_f(x: f64, digits: usize) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "∞".into() } else { "-∞".into() };
    }
    let d = digits.clamp(1, 17);
    let s = format!("{:.*e}", d - 1, x.abs());
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    let e: i64 = e.parse().unwrap_or(0);
    layout(x < 0.0, &m.replace('.', ""), e)
}

pub fn fmt_sci_q(x: &Q, digits: usize) -> String {
    let s = fmt_q(x, digits);
    if s.contains('e') {
        return s;
    }
    sci_of(&s)
}

pub fn fmt_sci_f(x: f64, digits: usize) -> String {
    let s = fmt_f(x, digits);
    if s.contains('e') {
        return s;
    }
    sci_of(&s)
}

fn sci_of(s: &str) -> String {
    let neg = s.starts_with('-');
    let body = s.trim_start_matches('-');
    if body == "0" {
        return "0".into();
    }
    let (ip, fp) = body.split_once('.').unwrap_or((body, ""));
    let all = format!("{}{}", ip, fp);
    let lead = all.bytes().take_while(|b| *b == b'0').count();
    let e = ip.trim_start_matches('0').len() as i64 - 1;
    let e = if ip.trim_start_matches('0').is_empty() { -(lead as i64 - ip.len() as i64) - 1 } else { e };
    let digits = all.trim_start_matches('0').trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let mant = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits.to_string() };
    format!("{}{}e{}{}", if neg { "-" } else { "" }, mant, if e >= 0 { "+" } else { "-" }, e.abs())
}

pub fn sci_latex(text: &str) -> String {
    match text.split_once('e') {
        Some((m, e)) => {
            let e: i64 = e.parse().unwrap_or(0);
            format!("{} \\times 10^{{{}}}", m, e)
        }
        None => text.to_string(),
    }
}

pub fn superscript(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '-' => '⁻',
            '+' => '⁺',
            x => x,
        })
        .collect()
}

pub fn sci_unicode(text: &str) -> String {
    match text.split_once('e') {
        Some((m, e)) => {
            let e: i64 = e.parse().unwrap_or(0);
            format!("{}×10{}", m, superscript(&e.to_string()))
        }
        None => text.to_string(),
    }
}

pub fn extract_root(n: &BigInt, k: u32) -> (BigInt, BigInt) {
    let mut rest = n.clone();
    let mut out = BigInt::one();
    if rest.is_zero() || k < 2 {
        return (BigInt::one(), rest);
    }
    let r = rest.nth_root(k);
    if Pow::pow(&r, k) == rest {
        return (r, BigInt::one());
    }
    let mut p = BigInt::from(2u32);
    let limit = BigInt::from(20000u32);
    while p <= limit {
        let pk = Pow::pow(&p, k);
        if pk > rest {
            break;
        }
        while (&rest % &pk).is_zero() {
            rest /= &pk;
            out *= &p;
        }
        p += 1;
    }
    let r = rest.nth_root(k);
    if r > BigInt::one() && Pow::pow(&r, k) == rest {
        out *= r;
        rest = BigInt::one();
    }
    (out, rest)
}

pub fn small_int(x: &Q) -> Option<i64> {
    if x.is_integer() {
        x.to_integer().to_i64()
    } else {
        None
    }
}

pub fn factorial(n: u64) -> BigInt {
    let mut r = BigInt::one();
    for i in 2..=n {
        r *= i;
    }
    r
}

pub fn gcd(a: &BigInt, b: &BigInt) -> BigInt {
    a.gcd(b)
}

pub fn lcm(a: &BigInt, b: &BigInt) -> BigInt {
    a.lcm(b)
}

pub fn gamma(x: f64) -> f64 {
    if x < 0.5 {
        return std::f64::consts::PI / ((std::f64::consts::PI * x).sin() * gamma(1.0 - x));
    }
    let g = 7.0;
    let c = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    let x = x - 1.0;
    let mut a = c[0];
    let t = x + g + 0.5;
    for (i, ci) in c.iter().enumerate().skip(1) {
        a += ci / (x + i as f64);
    }
    (2.0 * std::f64::consts::PI).sqrt() * t.powf(x + 0.5) * (-t).exp() * a
}

pub fn best_fraction(x: f64, tol: f64) -> Option<Q> {
    if !x.is_finite() {
        return None;
    }
    let neg = x < 0.0;
    let mut v = x.abs();
    let (mut h0, mut h1) = (BigInt::zero(), BigInt::one());
    let (mut k0, mut k1) = (BigInt::one(), BigInt::zero());
    for _ in 0..64 {
        let a = v.floor();
        let ab = BigInt::from(a as u64);
        let h2 = &ab * &h1 + &h0;
        let k2 = &ab * &k1 + &k0;
        h0 = h1;
        h1 = h2;
        k0 = k1;
        k1 = k2;
        let approx = to_f64(&Q::new(h1.clone(), k1.clone()));
        if (approx - x.abs()).abs() <= tol * x.abs().max(1e-300) || v - a < 1e-15 {
            break;
        }
        v = 1.0 / (v - a);
    }
    let r = Q::new(h1, k1);
    Some(if neg { -r } else { r })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals() {
        assert_eq!(parse_decimal("0.1").unwrap(), q(1, 10));
        assert_eq!(parse_decimal("1.5e3").unwrap(), qi(1500));
        assert_eq!(parse_decimal(".25").unwrap(), q(1, 4));
    }

    #[test]
    fn formatting() {
        assert_eq!(fmt_q(&q(1, 3), 10), "0.3333333333");
        assert_eq!(fmt_q(&q(2, 3), 4), "0.6667");
        assert_eq!(fmt_q(&qi(1200), 10), "1200");
        assert_eq!(fmt_q(&q(1, 8), 10), "0.125");
        assert_eq!(fmt_q(&parse_decimal("123456789012345678").unwrap(), 5), "1.2346e+17");
        assert_eq!(fmt_q(&q(1, 3), 40), "0.3333333333333333333333333333333333333333");
        assert_eq!(fmt_f(std::f64::consts::PI, 6), "3.14159");
        assert_eq!(fmt_f(1.5e20, 10), "1.5e+20");
        assert_eq!(fmt_f(-0.000_012_5, 3), "-0.0000125");
        assert_eq!(fmt_sci_q(&qi(123456), 10), "1.23456e+5");
        assert_eq!(fmt_sci_q(&q(1, 8), 10), "1.25e-1");
        assert_eq!(sci_latex("1.5e+20"), "1.5 \\times 10^{20}");
        assert_eq!(sci_unicode("1.5e-7"), "1.5×10⁻⁷");
    }

    #[test]
    fn roots() {
        assert_eq!(extract_root(&BigInt::from(8), 2), (BigInt::from(2), BigInt::from(2)));
        assert_eq!(extract_root(&BigInt::from(27), 3), (BigInt::from(3), BigInt::from(1)));
        assert_eq!(extract_root(&BigInt::from(72), 2), (BigInt::from(6), BigInt::from(2)));
    }

    #[test]
    fn fractions() {
        assert_eq!(best_fraction(0.75, 1e-10).unwrap(), q(3, 4));
        assert_eq!(best_fraction(0.333_333_333_333, 1e-9).unwrap(), q(1, 3));
        assert!((gamma(5.0) - 24.0).abs() < 1e-9);
    }
}
