pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

pub struct Obj {
    parts: Vec<String>,
}

impl Obj {
    pub fn new() -> Obj {
        Obj { parts: Vec::new() }
    }

    pub fn raw(mut self, k: &str, v: String) -> Obj {
        self.parts.push(format!("{}:{}", esc(k), v));
        self
    }

    pub fn str(self, k: &str, v: &str) -> Obj {
        self.raw(k, esc(v))
    }

    pub fn bool(self, k: &str, v: bool) -> Obj {
        self.raw(k, v.to_string())
    }

    pub fn num(self, k: &str, v: i64) -> Obj {
        self.raw(k, v.to_string())
    }

    pub fn opt_str(self, k: &str, v: Option<&str>) -> Obj {
        match v {
            Some(s) => self.str(k, s),
            None => self.raw(k, "null".into()),
        }
    }

    pub fn opt_bool(self, k: &str, v: Option<bool>) -> Obj {
        match v {
            Some(b) => self.bool(k, b),
            None => self.raw(k, "null".into()),
        }
    }

    pub fn build(self) -> String {
        format!("{{{}}}", self.parts.join(","))
    }
}

pub fn arr(items: Vec<String>) -> String {
    format!("[{}]", items.join(","))
}

pub fn str_arr(items: &[String]) -> String {
    arr(items.iter().map(|s| esc(s)).collect())
}
