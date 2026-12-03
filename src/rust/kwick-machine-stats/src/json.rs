use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum S {
    St(&'static str),
    Rc(Rc<str>),
    Own(String),
}

impl S {
    pub fn as_str(&self) -> &str {
        match self {
            S::St(s) => s,
            S::Rc(s) => s,
            S::Own(s) => s,
        }
    }
}

impl From<&'static str> for S {
    fn from(s: &'static str) -> S {
        S::St(s)
    }
}

impl From<String> for S {
    fn from(s: String) -> S {
        S::Own(s)
    }
}

impl From<Rc<str>> for S {
    fn from(s: Rc<str>) -> S {
        S::Rc(s)
    }
}

#[derive(Clone, Debug)]
pub enum V {
    Null,
    Bool(bool),
    Int(i64),
    Big(String),
    Float(f64),
    Str(S),
    Arr(Vec<V>),
    Obj(Vec<(S, V)>),
}

pub type Obj = Vec<(S, V)>;

pub fn put(o: &mut Obj, k: &'static str, v: V) {
    o.push((S::St(k), v));
}

pub fn set(o: &mut Obj, k: &str, v: V) {
    for e in o.iter_mut() {
        if e.0.as_str() == k {
            e.1 = v;
            return;
        }
    }
    o.push((S::Own(k.to_string()), v));
}

pub fn set_st(o: &mut Obj, k: &'static str, v: V) {
    for e in o.iter_mut() {
        if e.0.as_str() == k {
            e.1 = v;
            return;
        }
    }
    o.push((S::St(k), v));
}

pub fn oget<'a>(o: &'a Obj, k: &str) -> Option<&'a V> {
    o.iter().find(|e| e.0.as_str() == k).map(|e| &e.1)
}

pub fn st(s: &'static str) -> V {
    V::Str(S::St(s))
}

pub fn own(s: String) -> V {
    V::Str(S::Own(s))
}

pub fn rcs(s: &Rc<str>) -> V {
    V::Str(S::Rc(s.clone()))
}

impl V {
    pub fn get(&self, k: &str) -> Option<&V> {
        match self {
            V::Obj(o) => oget(o, k),
            _ => None,
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            V::Null => false,
            V::Bool(b) => *b,
            V::Int(i) => *i != 0,
            V::Big(_) => true,
            V::Float(f) => *f != 0.0,
            V::Str(s) => !s.as_str().is_empty(),
            V::Arr(a) => !a.is_empty(),
            V::Obj(o) => !o.is_empty(),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            V::Int(i) => Some(*i as f64),
            V::Float(f) => Some(*f),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            V::Int(i) => Some(*i),
            V::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            V::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn py_str(&self) -> String {
        match self {
            V::Null => "None".into(),
            V::Bool(true) => "True".into(),
            V::Bool(false) => "False".into(),
            V::Int(i) => i.to_string(),
            V::Big(s) => s.clone(),
            V::Float(f) => {
                let mut s = String::new();
                repr_f(*f, &mut s);
                match s.as_str() {
                    "NaN" => "nan".into(),
                    "Infinity" => "inf".into(),
                    "-Infinity" => "-inf".into(),
                    _ => s,
                }
            }
            V::Str(s) => s.as_str().to_string(),
            V::Arr(_) => "[...]".into(),
            V::Obj(_) => "{...}".into(),
        }
    }

    #[cfg(test)]
    pub fn to_json(&self) -> String {
        let mut out = Vec::new();
        write(&mut out, self, None, 0);
        String::from_utf8(out).unwrap_or_default()
    }
}

pub fn repr_f(v: f64, out: &mut String) {
    if v.is_nan() {
        out.push_str("NaN");
        return;
    }
    if v.is_infinite() {
        out.push_str(if v > 0.0 { "Infinity" } else { "-Infinity" });
        return;
    }
    let e = format!("{:e}", v);
    let (mant, exp) = match e.split_once('e') {
        Some(x) => x,
        None => (e.as_str(), "0"),
    };
    let exp: i32 = exp.parse().unwrap_or(0);
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    if neg {
        out.push('-');
    }
    if !(-4..16).contains(&exp) {
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exp < 0 { '-' } else { '+' });
        let a = exp.unsigned_abs();
        if a < 10 {
            out.push('0');
        }
        out.push_str(&a.to_string());
    } else if exp >= 0 {
        let ip = (exp + 1) as usize;
        if digits.len() <= ip {
            out.push_str(&digits);
            for _ in digits.len()..ip {
                out.push('0');
            }
            out.push_str(".0");
        } else {
            out.push_str(&digits[..ip]);
            out.push('.');
            out.push_str(&digits[ip..]);
        }
    } else {
        out.push_str("0.");
        for _ in 0..(-exp - 1) {
            out.push('0');
        }
        out.push_str(&digits);
    }
}

pub fn round_to(v: f64, n: usize) -> f64 {
    if !v.is_finite() {
        return v;
    }
    format!("{:.*}", n, v).parse().unwrap_or(v)
}

pub fn r1(v: f64) -> f64 {
    round_to(v, 1)
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    out.push(b'"');
    let b = s.as_bytes();
    let mut start = 0;
    for (i, &c) in b.iter().enumerate() {
        let esc: Option<&[u8]> = match c {
            b'"' => Some(b"\\\""),
            b'\\' => Some(b"\\\\"),
            b'\n' => Some(b"\\n"),
            b'\r' => Some(b"\\r"),
            b'\t' => Some(b"\\t"),
            8 => Some(b"\\b"),
            12 => Some(b"\\f"),
            0..=31 => None,
            _ => continue,
        };
        out.extend_from_slice(&b[start..i]);
        match esc {
            Some(e) => out.extend_from_slice(e),
            None => {
                const H: &[u8; 16] = b"0123456789abcdef";
                out.extend_from_slice(b"\\u00");
                out.push(H[(c >> 4) as usize]);
                out.push(H[(c & 15) as usize]);
            }
        }
        start = i + 1;
    }
    out.extend_from_slice(&b[start..]);
    out.push(b'"');
}

fn newline(out: &mut Vec<u8>, depth: usize, indent: usize) {
    out.push(b'\n');
    for _ in 0..depth * indent {
        out.push(b' ');
    }
}

pub fn write(out: &mut Vec<u8>, v: &V, indent: Option<usize>, depth: usize) {
    match v {
        V::Null => out.extend_from_slice(b"null"),
        V::Bool(true) => out.extend_from_slice(b"true"),
        V::Bool(false) => out.extend_from_slice(b"false"),
        V::Int(i) => {
            use std::io::Write;
            let _ = write!(out, "{}", i);
        }
        V::Big(s) => out.extend_from_slice(s.as_bytes()),
        V::Float(f) => {
            let mut s = String::new();
            repr_f(*f, &mut s);
            out.extend_from_slice(s.as_bytes());
        }
        V::Str(s) => write_str(out, s.as_str()),
        V::Arr(a) => {
            if a.is_empty() {
                out.extend_from_slice(b"[]");
                return;
            }
            out.push(b'[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                if let Some(n) = indent {
                    newline(out, depth + 1, n);
                }
                write(out, x, indent, depth + 1);
            }
            if let Some(n) = indent {
                newline(out, depth, n);
            }
            out.push(b']');
        }
        V::Obj(o) => {
            if o.is_empty() {
                out.extend_from_slice(b"{}");
                return;
            }
            out.push(b'{');
            for (i, (k, x)) in o.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                if let Some(n) = indent {
                    newline(out, depth + 1, n);
                }
                write_str(out, k.as_str());
                out.push(b':');
                if indent.is_some() {
                    out.push(b' ');
                }
                write(out, x, indent, depth + 1);
            }
            if let Some(n) = indent {
                newline(out, depth, n);
            }
            out.push(b'}');
        }
    }
}

pub fn parse(s: &str) -> Option<V> {
    let mut p = P { b: s.as_bytes(), s, i: 0 };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    if p.i != p.b.len() {
        return None;
    }
    Some(v)
}

struct P<'a> {
    b: &'a [u8],
    s: &'a str,
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn lit(&mut self, t: &str) -> bool {
        if self.b[self.i..].starts_with(t.as_bytes()) {
            self.i += t.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Option<V> {
        if depth > 900 || self.i >= self.b.len() {
            return None;
        }
        match self.b[self.i] {
            b'{' => {
                self.i += 1;
                let mut o: Obj = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Some(V::Obj(o));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return None;
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return None;
                    }
                    self.i += 1;
                    self.ws();
                    let v = self.value(depth + 1)?;
                    set(&mut o, &k, v);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Some(V::Obj(o));
                        }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Some(V::Arr(a));
                }
                loop {
                    self.ws();
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Some(V::Arr(a));
                        }
                        _ => return None,
                    }
                }
            }
            b'"' => self.string().map(|s| V::Str(S::Own(s))),
            b'n' => self.lit("null").then_some(V::Null),
            b't' => self.lit("true").then_some(V::Bool(true)),
            b'f' => self.lit("false").then_some(V::Bool(false)),
            b'N' => self.lit("NaN").then_some(V::Float(f64::NAN)),
            b'I' => self.lit("Infinity").then_some(V::Float(f64::INFINITY)),
            b'-' if self.b[self.i..].starts_with(b"-Infinity") => {
                self.i += 9;
                Some(V::Float(f64::NEG_INFINITY))
            }
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn number(&mut self) -> Option<V> {
        let start = self.i;
        if self.b[self.i] == b'-' {
            self.i += 1;
        }
        match self.b.get(self.i) {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                    self.i += 1;
                }
            }
            _ => return None,
        }
        let mut float = false;
        if self.b.get(self.i) == Some(&b'.') && self.b.get(self.i + 1).is_some_and(|c| c.is_ascii_digit()) {
            float = true;
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        if matches!(self.b.get(self.i), Some(b'e') | Some(b'E')) {
            let mut j = self.i + 1;
            if matches!(self.b.get(j), Some(b'+') | Some(b'-')) {
                j += 1;
            }
            if self.b.get(j).is_some_and(|c| c.is_ascii_digit()) {
                while j < self.b.len() && self.b[j].is_ascii_digit() {
                    j += 1;
                }
                self.i = j;
                float = true;
            }
        }
        let t = &self.s[start..self.i];
        if float {
            t.parse::<f64>().ok().map(V::Float)
        } else {
            match t.parse::<i64>() {
                Ok(i) => Some(V::Int(i)),
                Err(_) => Some(V::Big(t.to_string())),
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let h = self.s.get(self.i..self.i + 4)?;
        if !h.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        self.i += 4;
        u32::from_str_radix(h, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        self.i += 1;
        let mut out = String::new();
        loop {
            let start = self.i;
            while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\' && self.b[self.i] >= 0x20 {
                self.i += 1;
            }
            out.push_str(&self.s[start..self.i]);
            match self.b.get(self.i) {
                Some(b'"') => {
                    self.i += 1;
                    return Some(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let c = *self.b.get(self.i)?;
                    self.i += 1;
                    match c {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let u = self.hex4()?;
                            if (0xd800..0xdc00).contains(&u) && self.b[self.i..].starts_with(b"\\u") {
                                let save = self.i;
                                self.i += 2;
                                match self.hex4() {
                                    Some(l) if (0xdc00..0xe000).contains(&l) => {
                                        let c = 0x10000 + ((u - 0xd800) << 10) + (l - 0xdc00);
                                        out.push(char::from_u32(c).unwrap_or('\u{fffd}'));
                                        continue;
                                    }
                                    _ => self.i = save,
                                }
                            }
                            out.push(char::from_u32(u).unwrap_or('\u{fffd}'));
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(v: f64) -> String {
        let mut s = String::new();
        repr_f(v, &mut s);
        s
    }

    #[test]
    fn float_repr_matches_python() {
        assert_eq!(r(12.0), "12.0");
        assert_eq!(r(0.5), "0.5");
        assert_eq!(r(-0.0), "-0.0");
        assert_eq!(r(0.0), "0.0");
        assert_eq!(r(44.4), "44.4");
        assert_eq!(r(1e16), "1e+16");
        assert_eq!(r(1.5e16), "1.5e+16");
        assert_eq!(r(1234567890123456.0), "1234567890123456.0");
        assert_eq!(r(0.0001), "0.0001");
        assert_eq!(r(0.00001), "1e-05");
        assert_eq!(r(1764691234.123), "1764691234.123");
        assert_eq!(r(100.0), "100.0");
        assert_eq!(r(f64::NAN), "NaN");
        assert_eq!(r(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn rounding_matches_python() {
        assert_eq!(r1(0.25), 0.2);
        assert_eq!(r1(0.35), 0.3);
        assert_eq!(r1(0.15), 0.1);
        assert_eq!(round_to(2.675, 2), 2.67);
        assert_eq!(r1(44.44444), 44.4);
        assert_eq!(r1(33.35), 33.4);
        assert_eq!(r(r1(-0.04)), "-0.0");
    }

    #[test]
    fn writer_compact_and_pretty() {
        let v = V::Obj(vec![
            ("a".into(), V::Int(1)),
            ("b".into(), V::Arr(vec![V::Float(1.0), V::Null])),
            ("c".into(), V::Arr(vec![])),
            ("d".into(), V::Obj(vec![])),
            ("e".into(), own("é\"\n\u{1}".into())),
        ]);
        assert_eq!(v.to_json(), "{\"a\":1,\"b\":[1.0,null],\"c\":[],\"d\":{},\"e\":\"é\\\"\\n\\u0001\"}");
        let mut out = Vec::new();
        write(&mut out, &v, Some(1), 0);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\n \"a\": 1,\n \"b\": [\n  1.0,\n  null\n ],\n \"c\": [],\n \"d\": {},\n \"e\": \"é\\\"\\n\\u0001\"\n}"
        );
    }

    #[test]
    fn parser() {
        let v = parse(" {\"cmd\": \"view\", \"procs\": true, \"x\": [1, 2.5, -3e2, null], \"a\": 1, \"a\": 2} ").unwrap();
        assert_eq!(v.get("cmd").unwrap().as_str(), Some("view"));
        assert!(v.get("procs").unwrap().truthy());
        assert_eq!(v.to_json(), "{\"cmd\":\"view\",\"procs\":true,\"x\":[1,2.5,-300.0,null],\"a\":2}");
        assert!(parse("not json").is_none());
        assert!(parse("[1] x").is_none());
        assert!(parse("01").is_none());
        assert_eq!(parse("\"\\ud83d\\ude00\"").unwrap().as_str(), Some("\u{1f600}"));
        assert_eq!(parse("123456789012345678901234567890").unwrap().to_json(), "123456789012345678901234567890");
        assert!(parse("NaN").unwrap().as_f64().unwrap().is_nan());
    }
}
