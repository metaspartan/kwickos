use crate::expr::*;
use crate::num::*;
use std::collections::HashMap;

pub const DIMS: usize = 9;
pub type Dim = [i8; DIMS];

const L: Dim = [1, 0, 0, 0, 0, 0, 0, 0, 0];
const M: Dim = [0, 1, 0, 0, 0, 0, 0, 0, 0];
const T: Dim = [0, 0, 1, 0, 0, 0, 0, 0, 0];
const I: Dim = [0, 0, 0, 1, 0, 0, 0, 0, 0];
const K: Dim = [0, 0, 0, 0, 1, 0, 0, 0, 0];
const BIT: Dim = [0, 0, 0, 0, 0, 0, 0, 1, 0];
const CUR: Dim = [0, 0, 0, 0, 0, 0, 0, 0, 1];
const ONE: Dim = [0; DIMS];

fn d(parts: &[(Dim, i8)]) -> Dim {
    let mut out = [0i8; DIMS];
    for (b, p) in parts {
        for i in 0..DIMS {
            out[i] += b[i] * p;
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Unit {
    pub show: String,
    pub factor: E,
    pub dim: Dim,
    pub offset: Option<E>,
}

#[derive(Clone, Debug)]
pub struct Qty {
    pub si: E,
    pub dim: Dim,
    pub show: Vec<(String, i32)>,
}

pub struct Units {
    table: HashMap<String, Unit>,
    pub rates_date: String,
}

fn dec(s: &str) -> E {
    E::N(parse_decimal(s).unwrap())
}

const PREFIXES: &[(&str, &str)] = &[("k", "1000"), ("M", "1e6"), ("G", "1e9"), ("T", "1e12"), ("m", "0.001"), ("u", "1e-6"), ("µ", "1e-6"), ("n", "1e-9")];

pub const UNIT_LETTERS: &[&str] = &["m", "s", "g", "h", "L", "K", "N", "J", "W", "V", "A"];

pub const IMPERIAL: &[&str] = &["mi", "mph", "ft", "in", "yd", "lb", "oz", "gal", "qt", "pt", "acre", "°F", "lbf", "psi", "floz", "cup", "st"];

impl Units {
    pub fn new() -> Units {
        let mut u = Units { table: HashMap::new(), rates_date: String::new() };
        let speed = d(&[(L, 1), (T, -1)]);
        let energy = d(&[(M, 1), (L, 2), (T, -2)]);
        let power = d(&[(M, 1), (L, 2), (T, -3)]);
        let force = d(&[(M, 1), (L, 1), (T, -2)]);
        let pressure = d(&[(M, 1), (L, -1), (T, -2)]);
        let volume = d(&[(L, 3)]);
        let area = d(&[(L, 2)]);
        let volt = d(&[(M, 1), (L, 2), (T, -3), (I, -1)]);
        let ohm = d(&[(M, 1), (L, 2), (T, -3), (I, -2)]);
        let freq = d(&[(T, -1)]);
        let base: Vec<(&[&str], &str, &str, Dim, bool)> = vec![
            (&["m", "meter", "meters", "metre", "metres"], "m", "1", L, true),
            (&["cm"], "cm", "0.01", L, false),
            (&["mi", "mile", "miles"], "mi", "1609.344", L, false),
            (&["ft", "foot", "feet"], "ft", "0.3048", L, false),
            (&["in", "inch", "inches"], "in", "0.0254", L, false),
            (&["yd", "yard", "yards"], "yd", "0.9144", L, false),
            (&["nmi"], "nmi", "1852", L, false),
            (&["au"], "au", "149597870700", L, false),
            (&["ly", "lightyear", "lightyears"], "ly", "9460730472580800", L, false),
            (&["g", "gram", "grams"], "g", "0.001", M, true),
            (&["tonne", "tonnes"], "t", "1000", M, false),
            (&["lb", "lbs", "pound", "pounds"], "lb", "0.45359237", M, false),
            (&["oz", "ounce", "ounces"], "oz", "0.028349523125", M, false),
            (&["st", "stone"], "st", "6.35029318", M, false),
            (&["s", "sec", "second", "seconds"], "s", "1", T, true),
            (&["min", "minute", "minutes"], "min", "60", T, false),
            (&["h", "hr", "hour", "hours"], "h", "3600", T, false),
            (&["d", "day", "days"], "d", "86400", T, false),
            (&["wk", "week", "weeks"], "wk", "604800", T, false),
            (&["yr", "year", "years"], "yr", "31557600", T, false),
            (&["mph"], "mph", "0.44704", speed, false),
            (&["kph", "kmh"], "km/h", "0", speed, false),
            (&["knot", "knots", "kn"], "kn", "0", speed, false),
            (&["L", "l", "liter", "liters", "litre", "litres"], "L", "0.001", volume, true),
            (&["gal", "gallon", "gallons"], "gal", "0.003785411784", volume, false),
            (&["qt", "quart", "quarts"], "qt", "0.000946352946", volume, false),
            (&["pt", "pint", "pints"], "pt", "0.000473176473", volume, false),
            (&["cup", "cups"], "cup", "0.0002365882365", volume, false),
            (&["floz"], "floz", "0.0000295735295625", volume, false),
            (&["tbsp"], "tbsp", "0.00001478676478125", volume, false),
            (&["tsp"], "tsp", "0.00000492892159375", volume, false),
            (&["acre", "acres"], "acre", "4046.8564224", area, false),
            (&["ha", "hectare", "hectares"], "ha", "10000", area, false),
            (&["J", "joule", "joules"], "J", "1", energy, true),
            (&["cal", "calorie", "calories"], "cal", "4.184", energy, false),
            (&["kcal", "Cal"], "kcal", "4184", energy, false),
            (&["Wh"], "Wh", "3600", energy, true),
            (&["eV"], "eV", "1.602176634e-19", energy, true),
            (&["BTU", "btu"], "BTU", "1055.05585262", energy, false),
            (&["W", "watt", "watts"], "W", "1", power, true),
            (&["hp", "horsepower"], "hp", "745.69987158227022", power, false),
            (&["N", "newton", "newtons"], "N", "1", force, true),
            (&["lbf"], "lbf", "4.4482216152605", force, false),
            (&["Pa", "pascal"], "Pa", "1", pressure, true),
            (&["bar"], "bar", "100000", pressure, false),
            (&["atm"], "atm", "101325", pressure, false),
            (&["psi"], "psi", "6894.757293168361", pressure, false),
            (&["mmHg"], "mmHg", "133.322387415", pressure, false),
            (&["A", "amp", "amps", "ampere"], "A", "1", I, true),
            (&["V", "volt", "volts"], "V", "1", volt, true),
            (&["ohm", "ohms", "Ω"], "Ω", "1", ohm, false),
            (&["coulomb", "coulombs"], "C", "1", d(&[(T, 1), (I, 1)]), false),
            (&["Hz", "hertz"], "Hz", "1", freq, true),
            (&["bit", "bits"], "bit", "1", BIT, true),
            (&["B", "byte", "bytes"], "B", "8", BIT, true),
            (&["KiB"], "KiB", "8192", BIT, false),
            (&["MiB"], "MiB", "8388608", BIT, false),
            (&["GiB"], "GiB", "8589934592", BIT, false),
            (&["TiB"], "TiB", "8796093022208", BIT, false),
            (&["rad", "radian", "radians"], "rad", "1", ONE, false),
            (&["K", "kelvin"], "K", "1", K, false),
        ];
        for (names, show, f, dim, prefixed) in base {
            let factor = match show {
                "km/h" => E::N(q(5, 18)),
                "kn" => E::N(q(1852, 3600)),
                _ => dec(f),
            };
            for n in names {
                u.table.insert(n.to_string(), Unit { show: show.into(), factor: factor.clone(), dim, offset: None });
            }
            if prefixed {
                for (p, pf) in PREFIXES {
                    let name = format!("{}{}", p, show);
                    let fac = mul(vec![factor.clone(), dec(pf)]);
                    let shown = name.replace('u', "µ");
                    u.table.entry(name).or_insert(Unit { show: shown, factor: fac, dim, offset: None });
                }
            }
        }
        for (names, show, factor, off) in [
            (vec!["degC", "celsius"], "°C", E::N(qi(1)), dec("273.15")),
            (vec!["degF", "fahrenheit"], "°F", E::N(q(5, 9)), dec("459.67")),
        ] {
            for n in names {
                u.table.insert(n.into(), Unit { show: show.into(), factor: factor.clone(), dim: K, offset: Some(off.clone()) });
            }
        }
        for (n, show) in [("deg", "°"), ("degree", "°"), ("degrees", "°")] {
            u.table.insert(n.into(), Unit { show: show.into(), factor: E::F(std::f64::consts::PI / 180.0), dim: ONE, offset: None });
        }
        u.table.insert("ml".into(), Unit { show: "mL".into(), factor: dec("0.000001"), dim: volume, offset: None });
        u.table.insert("kB".into(), Unit { show: "kB".into(), factor: dec("8000"), dim: BIT, offset: None });
        u
    }

    pub fn set_rates(&mut self, date: &str, rates: &[(String, f64)]) {
        self.table.retain(|_, v| v.dim != CUR);
        self.table.insert("EUR".into(), Unit { show: "EUR".into(), factor: n(1), dim: CUR, offset: None });
        for (code, rate) in rates {
            if *rate > 0.0 && code.len() == 3 && code.chars().all(|c| c.is_ascii_uppercase()) && !self.table.contains_key(code) {
                let f = from_f64(1.0 / rate).map(E::N).unwrap_or(E::F(1.0 / rate));
                self.table.insert(code.clone(), Unit { show: code.clone(), factor: f, dim: CUR, offset: None });
            }
        }
        self.rates_date = date.to_string();
    }

    pub fn get(&self, name: &str) -> Option<&Unit> {
        self.table.get(name)
    }

    pub fn is_unit(&self, name: &str) -> bool {
        if name.chars().count() == 1 && !UNIT_LETTERS.contains(&name) {
            return false;
        }
        self.table.contains_key(name)
    }

    pub fn factor_of(&self, show: &[(String, i32)]) -> E {
        let mut parts = Vec::new();
        for (name, p) in show {
            if let Some(u) = self.by_show(name) {
                parts.push(pow(u.factor.clone(), n(*p as i64)));
            }
        }
        mul(parts)
    }

    fn by_show(&self, show: &str) -> Option<&Unit> {
        self.table.get(show).filter(|u| u.show == show).or_else(|| self.table.values().find(|u| u.show == show))
    }

    pub fn qty(&self, value: E, name: &str) -> Option<Qty> {
        let u = self.get(name)?;
        let si = match &u.offset {
            Some(off) => mul(vec![add(vec![value, off.clone()]), u.factor.clone()]),
            None => mul(vec![value, u.factor.clone()]),
        };
        Some(Qty { si, dim: u.dim, show: vec![(u.show.clone(), 1)] })
    }

    pub fn magnitude(&self, q: &Qty) -> E {
        if q.show.len() == 1 && q.show[0].1 == 1 {
            if let Some(u) = self.by_show(&q.show[0].0) {
                if let Some(off) = &u.offset {
                    return sub(div(q.si.clone(), u.factor.clone()), off.clone());
                }
            }
        }
        div(q.si.clone(), self.factor_of(&q.show))
    }

    pub fn convert(&self, q: &Qty, target: &Qty) -> Result<Qty, String> {
        if q.dim != target.dim {
            return Err("those units measure different things".into());
        }
        Ok(Qty { si: q.si.clone(), dim: q.dim, show: target.show.clone() })
    }

    pub fn nicer(&self, q: Qty) -> Qty {
        let distinct: Vec<&String> = q.show.iter().map(|x| &x.0).collect();
        if distinct.len() < 2 {
            return q;
        }
        let derived = [("N", "N"), ("J", "J"), ("W", "W"), ("Pa", "Pa"), ("V", "V"), ("Ω", "ohm")];
        for (show, name) in derived {
            if let Some(u) = self.get(name) {
                if u.dim == q.dim {
                    return Qty { si: q.si, dim: q.dim, show: vec![(show.into(), 1)] };
                }
            }
        }
        let imperial = q.show.iter().any(|(s, _)| IMPERIAL.contains(&s.as_str()));
        let dims_l = |p: i8| d(&[(L, p)]);
        let pick: Option<&str> = if q.dim == dims_l(1) {
            Some(if imperial { "mi" } else { "km" })
        } else if q.dim == M {
            Some(if imperial { "lb" } else { "kg" })
        } else if q.dim == d(&[(L, 1), (T, -1)]) {
            Some(if imperial { "mph" } else { "kmh" })
        } else if q.dim == dims_l(3) {
            Some(if imperial { "gal" } else { "L" })
        } else if q.dim == T {
            Some("h")
        } else {
            None
        };
        match pick.and_then(|p| self.get(p)) {
            Some(u) => {
                let mut out = Qty { si: q.si.clone(), dim: q.dim, show: vec![(u.show.clone(), 1)] };
                if !imperial && (u.show == "km") {
                    let v = eval_f(&self.magnitude(&out)).abs();
                    if v < 1.0 {
                        out.show = vec![("m".into(), 1)];
                    }
                }
                out
            }
            None => q,
        }
    }

    pub fn tex(&self, show: &[(String, i32)]) -> String {
        let one = |name: &str, p: i32| -> String {
            let base = format!("\\mathrm{{{}}}", name);
            if p == 1 {
                base
            } else {
                format!("{}^{{{}}}", base, p)
            }
        };
        let num: Vec<String> = show.iter().filter(|x| x.1 > 0).map(|(s, p)| one(s, *p)).collect();
        let den: Vec<String> = show.iter().filter(|x| x.1 < 0).map(|(s, p)| one(s, -*p)).collect();
        let ns = if num.is_empty() { "1".to_string() } else { num.join(" \\cdot ") };
        if den.is_empty() {
            ns
        } else {
            format!("\\frac{{{}}}{{{}}}", ns, den.join(" \\cdot "))
        }
    }

    pub fn text(&self, show: &[(String, i32)], unicode: bool) -> String {
        let one = |name: &str, p: i32| -> String {
            if p == 1 {
                name.to_string()
            } else if unicode {
                format!("{}{}", name, superscript(&p.to_string()))
            } else {
                format!("{}^{}", name, p)
            }
        };
        let num: Vec<String> = show.iter().filter(|x| x.1 > 0).map(|(s, p)| one(s, *p)).collect();
        let den: Vec<String> = show.iter().filter(|x| x.1 < 0).map(|(s, p)| one(s, -*p)).collect();
        let sep = if unicode { "·" } else { "*" };
        let ns = if num.is_empty() { "1".to_string() } else { num.join(sep) };
        if den.is_empty() {
            ns
        } else if unicode {
            format!("{}/{}", ns, den.join(sep))
        } else {
            format!("{} / {}", ns, den.join(" / "))
        }
    }
}

pub fn merge_show(a: &[(String, i32)], b: &[(String, i32)], sign: i32) -> Vec<(String, i32)> {
    let mut out: Vec<(String, i32)> = a.to_vec();
    for (s, p) in b {
        if let Some(slot) = out.iter_mut().find(|x| &x.0 == s) {
            slot.1 += p * sign;
        } else {
            out.push((s.clone(), p * sign));
        }
    }
    out.retain(|x| x.1 != 0);
    out
}

pub fn dim_add(a: Dim, b: Dim, sign: i8) -> Dim {
    let mut out = a;
    for i in 0..DIMS {
        out[i] += b[i] * sign;
    }
    out
}

pub fn dimensionless(d: &Dim) -> bool {
    d.iter().all(|x| *x == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion() {
        let u = Units::new();
        let ft = u.qty(n(3), "ft").unwrap();
        let cm = u.qty(n(1), "cm").unwrap();
        let r = u.convert(&ft, &cm).unwrap();
        assert_eq!(fmt_q(u.magnitude(&r).as_q().unwrap(), 10), "91.44");
        let f = u.qty(n(100), "degF").unwrap();
        let c = u.qty(n(0), "degC").unwrap();
        let r = u.convert(&f, &c).unwrap();
        assert_eq!(fmt_q(u.magnitude(&r).as_q().unwrap(), 10), "37.77777778");
        assert!(u.get("km").is_some());
        assert!(!u.is_unit("x"));
        assert!(u.is_unit("m"));
    }
}
