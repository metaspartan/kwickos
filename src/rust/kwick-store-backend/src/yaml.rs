use crate::util::{is_space, strip, Obj};
use serde_json::Value;

struct P {
    lines: Vec<String>,
    pos: usize,
    depth: usize,
}

fn ind(s: &str) -> usize {
    s.len() - s.trim_start_matches(' ').len()
}

fn is_item(s: &str) -> bool {
    s == "-" || s.starts_with("- ")
}

fn flow_split(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth: i64 = 0;
    let mut cur = String::new();
    let mut q: Option<char> = None;
    for c in s.chars() {
        if let Some(qc) = q {
            cur.push(c);
            if c == qc {
                q = None;
            }
        } else if c == '\'' || c == '"' {
            q = Some(c);
            cur.push(c);
        } else if c == '[' || c == '{' {
            depth += 1;
            cur.push(c);
        } else if c == ']' || c == '}' {
            depth -= 1;
            cur.push(c);
        } else if c == ',' && depth == 0 {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    if !strip(&cur).is_empty() {
        parts.push(cur);
    }
    parts
}

pub fn scalar(v: &str) -> Value {
    let v = strip(v);
    let n = v.chars().count();
    if n >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return Value::String(v[1..v.len() - 1].replace("''", "'"));
    }
    if n >= 2 && v.starts_with('"') && v.ends_with('"') {
        if let Ok(s) = serde_json::from_str::<String>(v) {
            return Value::String(s);
        }
        return Value::String(v[1..v.len() - 1].to_string());
    }
    if v.starts_with('[') && v.ends_with(']') && n >= 1 {
        if n == 1 {
            return Value::Array(Vec::new());
        }
        return Value::Array(flow_split(&v[1..v.len() - 1]).iter().map(|x| scalar(x)).collect());
    }
    if v.starts_with('{') && v.ends_with('}') && n >= 1 {
        let mut d = Obj::new();
        if n > 1 {
            for x in flow_split(&v[1..v.len() - 1]) {
                let (k, val) = match x.split_once(':') {
                    Some((a, b)) => (a.to_string(), b.to_string()),
                    None => (x.clone(), String::new()),
                };
                d.insert(strip(&k).to_string(), scalar(&val));
            }
        }
        return Value::Object(d);
    }
    Value::String(v.to_string())
}

fn map_key_line(rest: &str) -> bool {
    let mut it = rest.char_indices();
    let first = match it.next() {
        Some((_, c)) => c,
        None => return false,
    };
    if "'\"[{#".contains(first) {
        return false;
    }
    let after_first = first.len_utf8();
    match rest[after_first..].find(':') {
        Some(off) => {
            let ci = after_first + off;
            match rest[ci + 1..].chars().next() {
                None => true,
                Some(c) => is_space(c),
            }
        }
        None => false,
    }
}

impl P {
    fn n(&self) -> usize {
        self.lines.len()
    }

    fn skip(&mut self) {
        while self.pos < self.n() {
            let l = &self.lines[self.pos];
            if strip(l).is_empty() || l.trim_start_matches(is_space).starts_with('#') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn block(&mut self, style: &str, base: usize) -> Value {
        let mut got: Vec<String> = Vec::new();
        while self.pos < self.n() {
            let l = &self.lines[self.pos];
            if !strip(l).is_empty() && ind(l) <= base {
                break;
            }
            got.push(l.clone());
            self.pos += 1;
        }
        while got.last().map(|l| strip(l).is_empty()).unwrap_or(false) {
            got.pop();
        }
        if got.is_empty() {
            return Value::String(String::new());
        }
        let m = got.iter().filter(|l| !strip(l).is_empty()).map(|l| ind(l)).min().unwrap_or(0);
        let got: Vec<String> = got.iter().map(|l| if strip(l).is_empty() { String::new() } else { l[m..].to_string() }).collect();
        if style.starts_with('|') {
            return Value::String(got.join("\n"));
        }
        let mut paras: Vec<String> = Vec::new();
        let mut cur: Vec<String> = Vec::new();
        for l in &got {
            if l.is_empty() {
                if !cur.is_empty() {
                    paras.push(cur.join(" "));
                    cur.clear();
                }
            } else {
                cur.push(strip(l).to_string());
            }
        }
        if !cur.is_empty() {
            paras.push(cur.join(" "));
        }
        Value::String(paras.join("\n"))
    }

    fn node(&mut self) -> Result<Value, ()> {
        self.depth += 1;
        if self.depth > 900 {
            return Err(());
        }
        self.skip();
        let r = if self.pos >= self.n() {
            Ok(Value::Null)
        } else {
            let l = self.lines[self.pos].clone();
            let s = strip(&l);
            if is_item(s) {
                self.seq(ind(&l))
            } else {
                self.mapping(ind(&l))
            }
        };
        self.depth -= 1;
        r
    }

    fn value(&mut self, v: &str, base: usize) -> Result<Value, ()> {
        let v = strip(v);
        if [">", ">-", ">+", "|", "|-", "|+"].contains(&v) {
            return Ok(self.block(v, base));
        }
        if v.is_empty() {
            self.skip();
            if self.pos < self.n() {
                let l = &self.lines[self.pos];
                let i = ind(l);
                let s = strip(l);
                if i > base || (i == base && is_item(s)) {
                    return self.node();
                }
            }
            return Ok(Value::Null);
        }
        Ok(scalar(v))
    }

    fn mapping(&mut self, level: usize) -> Result<Value, ()> {
        let mut d = Obj::new();
        loop {
            self.skip();
            if self.pos >= self.n() {
                break;
            }
            let l = self.lines[self.pos].clone();
            let i = ind(&l);
            let s = strip(&l);
            if i < level || (i == level && is_item(s)) {
                break;
            }
            if i > level {
                self.pos += 1;
                continue;
            }
            self.pos += 1;
            let (k, v) = match s.split_once(':') {
                Some(x) => x,
                None => continue,
            };
            let k = strip(k).trim_matches(|c| c == '\'' || c == '"').to_string();
            let val = self.value(v, level)?;
            d.insert(k, val);
        }
        Ok(Value::Object(d))
    }

    fn seq(&mut self, level: usize) -> Result<Value, ()> {
        let mut lst = Vec::new();
        loop {
            self.skip();
            if self.pos >= self.n() {
                break;
            }
            let l = self.lines[self.pos].clone();
            let i = ind(&l);
            let s = strip(&l);
            if i != level || !is_item(s) {
                break;
            }
            let rest = if s.starts_with("- ") { &s[2..] } else { "" };
            if rest.is_empty() {
                self.pos += 1;
                lst.push(self.node()?);
            } else if map_key_line(rest) {
                self.lines[self.pos] = format!("{}{}", " ".repeat(level + 2), rest);
                self.depth += 1;
                if self.depth > 900 {
                    return Err(());
                }
                let m = self.mapping(level + 2);
                self.depth -= 1;
                lst.push(m?);
            } else {
                self.pos += 1;
                lst.push(scalar(rest));
            }
        }
        Ok(Value::Array(lst))
    }
}

pub fn parse(text: &str) -> Option<Value> {
    let mut p = P { lines: text.split('\n').map(|s| s.to_string()).collect(), pos: 0, depth: 0 };
    p.node().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dep11_component() {
        let doc = "Type: desktop-application\nID: galculator.desktop\nPackage: galculator\nName:\n  C: Galculator\nDescription:\n  C: >-\n    <p>A GTK calculator\n    with RPN.</p>\n\n    <p>Two.</p>\nCategories:\n- Utility\n- Calculator\nIcon:\n  cached:\n  - name: galculator.png\n    width: 64\n    height: 64\n  stock: galculator\nScreenshots:\n- default: true\n  source-image:\n    url: https://x/a.png\n    width: 800\n  thumbnails:\n  - url: https://x/t.png\n    width: 752\nKeywords:\n  C: [calc, 'math''s', \"q\\u00e9\"]\nUrl: {homepage: https://example.org}\n";
        let v = parse(doc).unwrap();
        assert_eq!(v["ID"], json!("galculator.desktop"));
        assert_eq!(v["Name"]["C"], json!("Galculator"));
        assert_eq!(v["Description"]["C"], json!("<p>A GTK calculator with RPN.</p>\n<p>Two.</p>"));
        assert_eq!(v["Categories"], json!(["Utility", "Calculator"]));
        assert_eq!(v["Icon"]["cached"][0]["width"], json!("64"));
        assert_eq!(v["Icon"]["stock"], json!("galculator"));
        assert_eq!(v["Screenshots"][0]["default"], json!("true"));
        assert_eq!(v["Screenshots"][0]["thumbnails"][0]["width"], json!("752"));
        assert_eq!(v["Keywords"]["C"], json!(["calc", "math's", "q\u{e9}"]));
        assert_eq!(v["Url"]["homepage"], json!("https://example.org"));
    }

    #[test]
    fn literal_blocks_and_comments() {
        let v = parse("# c\nA: |\n  one\n    two\n\nB: x\n").unwrap();
        assert_eq!(v["A"], json!("one\n  two"));
        assert_eq!(v["B"], json!("x"));
        assert_eq!(parse(""), Some(Value::Null));
    }
}
