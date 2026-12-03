#[derive(Clone, Debug, PartialEq)]
pub enum A {
    Num(String),
    Id(String),
    Call(String, Vec<A>, u32),
    Neg(Box<A>),
    Bin(char, Box<A>, Box<A>),
    Pow(Box<A>, Box<A>),
    Fact(Box<A>),
    Tuple(Vec<A>),
    List(Vec<A>),
    Rel(String, Box<A>, Box<A>),
    Abs(Box<A>),
    Str(String),
    Dot(Box<A>, String),
}

#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(String),
    Id(String),
    Op(String),
    Str(String),
}

const GREEK_CHARS: &[(char, &str)] = &[
    ('α', "alpha"), ('β', "beta"), ('γ', "gamma"), ('δ', "delta"), ('ε', "epsilon"), ('ζ', "zeta"), ('η', "eta"), ('θ', "theta"),
    ('ι', "iota"), ('κ', "kappa"), ('λ', "lambda"), ('μ', "mu"), ('ν', "nu"), ('ξ', "xi"), ('ο', "omicron"), ('π', "pi"),
    ('ρ', "rho"), ('σ', "sigma"), ('τ', "tau"), ('υ', "upsilon"), ('φ', "phi"), ('χ', "chi"), ('ψ', "psi"), ('ω', "omega"),
    ('ϕ', "phi"), ('ϑ', "theta"), ('ϵ', "epsilon"), ('Δ', "Delta"), ('Σ', "Sigma"), ('Ω', "Omega"), ('Φ', "Phi"), ('Γ', "Gamma"),
    ('Λ', "Lambda"), ('Θ', "Theta"), ('Ψ', "Psi"),
];

const CURRENCY: &[(char, &str)] = &[('$', "USD"), ('€', "EUR"), ('£', "GBP"), ('¥', "JPY"), ('₹', "INR"), ('₩', "KRW"), ('₽', "RUB"), ('₺', "TRY")];

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn sup_digit(c: char) -> Option<char> {
    Some(match c {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴' => '4',
        '⁵' => '5',
        '⁶' => '6',
        '⁷' => '7',
        '⁸' => '8',
        '⁹' => '9',
        '⁻' => '-',
        '⁺' => '+',
        _ => return None,
    })
}

fn number_end(c: &[char], mut i: usize) -> usize {
    while i < c.len() && (c[i].is_ascii_digit() || (c[i] == '.' && i + 1 < c.len() && c[i + 1].is_ascii_digit())) {
        i += 1;
    }
    i
}

fn number_start(c: &[char], end: usize) -> usize {
    let mut i = end;
    while i > 0 && (c[i - 1].is_ascii_digit() || c[i - 1] == '.') {
        i -= 1;
    }
    i
}

pub fn normalize(s: &str) -> String {
    let mut s = s.to_string();
    for (a, b) in [
        ("×", "*"), ("·", "*"), ("⋅", "*"), ("∙", "*"), ("÷", "/"), ("−", "-"), ("–", "-"), ("√", "sqrt "), ("∛", "cbrt "),
        ("∞", "oo"), ("≤", "<="), ("≥", ">="), ("≠", "!="), ("→", "->"), ("⇒", "->"), ("≔", ":="), ("∫", "int "), ("∑", "sum "),
        ("½", "(1/2)"), ("¼", "(1/4)"), ("¾", "(3/4)"), ("⅓", "(1/3)"), ("⅔", "(2/3)"), ("\u{a0}", " "), ("**", "^"),
        ("℃", " degC"), ("℉", " degF"), ("°C", " degC"), ("°F", " degF"),
    ] {
        s = s.replace(a, b);
    }
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some((_, name)) = GREEK_CHARS.iter().find(|(g, _)| *g == c) {
            out.push(' ');
            out.push_str(name);
            out.push(' ');
            i += 1;
            continue;
        }
        if sup_digit(c).is_some() {
            out.push_str("^(");
            while i < chars.len() {
                match sup_digit(chars[i]) {
                    Some(d) => out.push(d),
                    None => break,
                }
                i += 1;
            }
            out.push(')');
            continue;
        }
        out.push(c);
        i += 1;
    }
    let mut c: Vec<char> = out.chars().collect();
    let mut r = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() && (i == 0 || !is_ident_char(c[i - 1]) && c[i - 1] != '.') {
            if c[i] == '0' && i + 2 < c.len() && matches!(c[i + 1], 'x' | 'X' | 'b' | 'B' | 'o' | 'O') {
                let radix = match c[i + 1] {
                    'x' | 'X' => 16,
                    'b' | 'B' => 2,
                    _ => 8,
                };
                let mut j = i + 2;
                while j < c.len() && c[j].is_digit(radix) {
                    j += 1;
                }
                if j > i + 2 && (j >= c.len() || !is_ident_char(c[j])) {
                    let digits: String = c[i + 2..j].iter().collect();
                    if let Ok(v) = num_bigint::BigInt::parse_bytes(digits.as_bytes(), radix).ok_or(()) {
                        r.push_str(&v.to_string());
                        i = j;
                        continue;
                    }
                }
            }
            let e = number_end(&c, i);
            let mut k = e;
            while k < c.len() && c[k] == ' ' {
                k += 1;
            }
            if k < c.len() && c[k] == '°' {
                let num: String = c[i..e].iter().collect();
                r.push_str(&format!("({}*pi/180)", num));
                i = k + 1;
                continue;
            }
            r.extend(&c[i..e]);
            i = e;
            continue;
        }
        if let Some((_, code)) = CURRENCY.iter().find(|(g, _)| *g == c[i]) {
            let mut j = i + 1;
            while j < c.len() && c[j] == ' ' {
                j += 1;
            }
            if j < c.len() && c[j].is_ascii_digit() {
                let mut k = j;
                while k < c.len() && (c[k].is_ascii_digit() || c[k] == ',' || (c[k] == '.' && k + 1 < c.len() && c[k + 1].is_ascii_digit())) {
                    k += 1;
                }
                let num: String = c[j..k].iter().filter(|ch| **ch != ',').collect();
                r.push_str(&format!("{} {}", num, code));
                i = k;
                continue;
            }
        }
        r.push(c[i]);
        i += 1;
    }
    s = r;
    if !s.contains('(') && !s.contains('[') {
        s = strip_thousands(&s);
    }
    s = percents(&s);
    c = s.chars().collect();
    let mut t = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '^' {
            let mut j = i + 1;
            while j < c.len() && c[j] == ' ' {
                j += 1;
            }
            if j < c.len() && c[j] == 'T' && (j + 1 >= c.len() || !is_ident_char(c[j + 1])) {
                t.push_str(".T");
                i = j + 1;
                continue;
            }
        }
        t.push(c[i]);
        i += 1;
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_thousands(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() && (i == 0 || !(c[i - 1].is_ascii_digit() || c[i - 1] == ',' || c[i - 1] == '.')) {
            let mut j = i;
            while j < c.len() && c[j].is_ascii_digit() {
                j += 1;
            }
            let lead = j - i;
            let mut k = j;
            let mut groups = 0;
            while lead <= 3 && k + 3 < c.len() && c[k] == ',' && c[k + 1..k + 4].iter().all(|d| d.is_ascii_digit()) && (k + 4 >= c.len() || !c[k + 4].is_ascii_digit()) {
                k += 4;
                groups += 1;
            }
            if groups > 0 && (k >= c.len() || c[k] != ',') {
                out.extend(c[i..k].iter().filter(|ch| **ch != ','));
                i = k;
                continue;
            }
            out.extend(&c[i..j]);
            i = j;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn percents(s: &str) -> String {
    let mut s = s.to_string();
    if let Some(p) = s.find("% of ") {
        let c: Vec<char> = s[..p].chars().collect();
        let st = number_start(&c, c.len());
        if st < c.len() {
            let num: String = c[st..].iter().collect();
            let before: String = c[..st].iter().collect();
            let rest = &s[p + 5..];
            s = format!("{}({}/100)*({})", before, num, rest.trim());
        }
    }
    let trimmed = s.trim_end().to_string();
    if trimmed.ends_with('%') && trimmed.matches('%').count() == 1 {
        let body: Vec<char> = trimmed[..trimmed.len() - 1].trim_end().chars().collect();
        let st = number_start(&body, body.len());
        if st < body.len() {
            let mut k = st;
            while k > 0 && body[k - 1] == ' ' {
                k -= 1;
            }
            if k > 0 && (body[k - 1] == '+' || body[k - 1] == '-') {
                let lhs: String = body[..k - 1].iter().collect();
                if !lhs.trim().is_empty() && !lhs.trim_end().ends_with(['*', '/', '(', '^', '=']) {
                    let num: String = body[st..].iter().collect();
                    return format!("({})*(1{}{}/100)", lhs.trim(), body[k - 1], num);
                }
            }
        }
    }
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() && (i == 0 || !(c[i - 1].is_ascii_digit() || c[i - 1] == '.' || is_ident_char(c[i - 1]))) {
            let e = number_end(&c, i);
            let mut k = e;
            while k < c.len() && c[k] == ' ' {
                k += 1;
            }
            if k < c.len() && c[k] == '%' {
                let num: String = c[i..e].iter().collect();
                out.push_str(&format!("({}/100)", num));
                i = k + 1;
                continue;
            }
            out.extend(&c[i..e]);
            i = e;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn tokenize(s: &str) -> Result<Vec<T>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut t = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && i + 1 < c.len() && c[i + 1].is_ascii_digit()) {
            let mut j = number_end(&c, i);
            if j < c.len() && (c[j] == 'e' || c[j] == 'E') {
                let mut k = j + 1;
                if k < c.len() && (c[k] == '+' || c[k] == '-') {
                    k += 1;
                }
                if k < c.len() && c[k].is_ascii_digit() {
                    let mut m = k;
                    while m < c.len() && c[m].is_ascii_digit() {
                        m += 1;
                    }
                    if m >= c.len() || !is_ident_char(c[m]) {
                        j = m;
                    }
                }
            }
            t.push(T::Num(c[i..j].iter().collect()));
            i = j;
            continue;
        }
        if ch.is_alphabetic() || ch == '_' || ch == 'µ' || ch == 'Ω' {
            let mut j = i;
            while j < c.len() && (is_ident_char(c[j]) || c[j] == 'µ' || c[j] == 'Ω') {
                j += 1;
            }
            t.push(T::Id(c[i..j].iter().collect()));
            i = j;
            continue;
        }
        if ch == '\'' || ch == '"' {
            if let Some(T::Id(_)) | Some(T::Op(_)) = t.last() {
                if ch == '\'' && matches!(t.last(), Some(T::Id(_))) {
                    t.push(T::Op("'".into()));
                    i += 1;
                    continue;
                }
            }
            let mut j = i + 1;
            while j < c.len() && c[j] != ch {
                j += 1;
            }
            if j >= c.len() {
                t.push(T::Op("'".into()));
                i += 1;
                continue;
            }
            t.push(T::Str(c[i + 1..j].iter().collect()));
            i = j + 1;
            continue;
        }
        let two: String = c[i..(i + 2).min(c.len())].iter().collect();
        if ["<=", ">=", "!=", "==", ":=", "->"].contains(&two.as_str()) {
            t.push(T::Op(two));
            i += 2;
            continue;
        }
        if "+-*/^()[],;=<>!|.%:".contains(ch) {
            t.push(T::Op(ch.to_string()));
            i += 1;
            continue;
        }
        return Err(format!("unexpected “{}”", ch));
    }
    Ok(t)
}

pub struct Parser<'a> {
    t: Vec<T>,
    i: usize,
    is_func: &'a dyn Fn(&str) -> bool,
}

pub fn parse(s: &str, is_func: &dyn Fn(&str) -> bool) -> Result<A, String> {
    let t = tokenize(s)?;
    if t.is_empty() {
        return Err("empty".into());
    }
    let mut p = Parser { t, i: 0, is_func };
    let a = p.expr()?;
    if p.i < p.t.len() {
        return Err(format!("couldn't read “{}”", p.rest()));
    }
    Ok(a)
}

impl<'a> Parser<'a> {
    fn rest(&self) -> String {
        self.t[self.i..]
            .iter()
            .map(|x| match x {
                T::Num(s) | T::Id(s) | T::Op(s) | T::Str(s) => s.clone(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn peek(&self) -> Option<&T> {
        self.t.get(self.i)
    }

    fn peek_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(T::Op(o)) if o == op)
    }

    fn eat(&mut self, op: &str) -> bool {
        if self.peek_op(op) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, op: &str) -> Result<(), String> {
        if self.eat(op) {
            Ok(())
        } else {
            Err(format!("missing “{}”", op))
        }
    }

    pub fn expr(&mut self) -> Result<A, String> {
        let l = self.sum()?;
        for op in ["<=", ">=", "!=", "==", "=", "<", ">"] {
            if self.eat(op) {
                let r = self.sum()?;
                return Ok(A::Rel(op.into(), Box::new(l), Box::new(r)));
            }
        }
        Ok(l)
    }

    fn sum(&mut self) -> Result<A, String> {
        let mut l = self.term()?;
        loop {
            if self.eat("+") {
                let r = self.term()?;
                l = A::Bin('+', Box::new(l), Box::new(r));
            } else if self.eat("-") {
                let r = self.term()?;
                l = A::Bin('-', Box::new(l), Box::new(r));
            } else {
                return Ok(l);
            }
        }
    }

    fn starts_primary(&self) -> bool {
        match self.peek() {
            Some(T::Num(_)) | Some(T::Id(_)) => true,
            Some(T::Op(o)) => o == "(" || o == "[",
            _ => false,
        }
    }

    fn term(&mut self) -> Result<A, String> {
        let mut l = self.unary()?;
        loop {
            if self.eat("*") {
                let r = self.unary()?;
                l = A::Bin('*', Box::new(l), Box::new(r));
            } else if self.eat("/") {
                let r = self.unary()?;
                l = A::Bin('/', Box::new(l), Box::new(r));
            } else if self.starts_primary() {
                let r = self.power()?;
                l = A::Bin('*', Box::new(l), Box::new(r));
            } else {
                return Ok(l);
            }
        }
    }

    fn unary(&mut self) -> Result<A, String> {
        if self.eat("-") {
            return Ok(A::Neg(Box::new(self.unary()?)));
        }
        if self.eat("+") {
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> Result<A, String> {
        let b = self.postfix()?;
        if self.eat("^") {
            let e = self.unary()?;
            return Ok(A::Pow(Box::new(b), Box::new(e)));
        }
        Ok(b)
    }

    fn postfix(&mut self) -> Result<A, String> {
        let mut a = self.primary()?;
        loop {
            if self.eat("!") {
                a = A::Fact(Box::new(a));
            } else if self.peek_op(".") && matches!(self.t.get(self.i + 1), Some(T::Id(_))) {
                self.i += 1;
                if let Some(T::Id(n)) = self.t.get(self.i).cloned() {
                    self.i += 1;
                    a = A::Dot(Box::new(a), n);
                }
            } else {
                return Ok(a);
            }
        }
    }

    fn args(&mut self) -> Result<Vec<A>, String> {
        self.expect("(")?;
        let mut out = Vec::new();
        if self.eat(")") {
            return Ok(out);
        }
        loop {
            out.push(self.expr()?);
            if self.eat(",") {
                continue;
            }
            self.expect(")")?;
            return Ok(out);
        }
    }

    fn primary(&mut self) -> Result<A, String> {
        let tok = self.peek().cloned().ok_or_else(|| "the line ends too early".to_string())?;
        match tok {
            T::Num(s) => {
                self.i += 1;
                Ok(A::Num(s))
            }
            T::Str(s) => {
                self.i += 1;
                Ok(A::Str(s))
            }
            T::Id(name) => {
                self.i += 1;
                let mut primes = 0;
                while self.peek_op("'") {
                    self.i += 1;
                    primes += 1;
                }
                if self.peek_op("(") && (primes > 0 || (self.is_func)(&name)) {
                    let a = self.args()?;
                    return Ok(A::Call(name, a, primes));
                }
                if primes > 0 {
                    return Ok(A::Call(name, vec![], primes));
                }
                if (self.is_func)(&name) {
                    if self.peek_op("^") && matches!(self.t.get(self.i + 1), Some(T::Num(_))) {
                        let save = self.i;
                        self.i += 1;
                        let k = match self.peek().cloned() {
                            Some(T::Num(k)) => k,
                            _ => unreachable!(),
                        };
                        self.i += 1;
                        if self.starts_primary() {
                            let arg = if self.peek_op("(") { self.args()? } else { vec![self.power()?] };
                            return Ok(A::Pow(Box::new(A::Call(name, arg, 0)), Box::new(A::Num(k))));
                        }
                        self.i = save;
                    } else if self.starts_primary() {
                        let arg = self.power()?;
                        return Ok(A::Call(name, vec![arg], 0));
                    }
                }
                Ok(A::Id(name))
            }
            T::Op(o) if o == "(" => {
                self.i += 1;
                let first = self.expr()?;
                if self.eat(",") {
                    let mut items = vec![first];
                    loop {
                        items.push(self.expr()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                    self.expect(")")?;
                    return Ok(A::Tuple(items));
                }
                self.expect(")")?;
                Ok(first)
            }
            T::Op(o) if o == "[" => {
                self.i += 1;
                let mut rows: Vec<Vec<A>> = vec![vec![]];
                if self.eat("]") {
                    return Ok(A::List(vec![]));
                }
                loop {
                    rows.last_mut().unwrap().push(self.expr()?);
                    if self.eat(",") {
                        continue;
                    }
                    if self.eat(";") {
                        rows.push(vec![]);
                        continue;
                    }
                    self.expect("]")?;
                    break;
                }
                if rows.len() > 1 {
                    return Ok(A::List(rows.into_iter().map(A::List).collect()));
                }
                Ok(A::List(rows.pop().unwrap()))
            }
            T::Op(o) if o == "|" => {
                self.i += 1;
                let inner = self.sum()?;
                self.expect("|")?;
                Ok(A::Abs(Box::new(inner)))
            }
            T::Op(o) => Err(format!("unexpected “{}”", o)),
        }
    }
}

pub fn split_top(s: &str, seps: &[char]) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in s.chars() {
        if "([{".contains(c) {
            depth += 1;
        } else if ")]}".contains(c) {
            depth -= 1;
        }
        if depth == 0 && seps.contains(&c) {
            parts.push(cur.trim().to_string());
            cur = String::new();
        } else {
            cur.push(c);
        }
    }
    parts.push(cur.trim().to_string());
    parts
}

pub fn top_equals(s: &str) -> Vec<usize> {
    let b: Vec<char> = s.chars().collect();
    let mut depth = 0;
    let mut hits = Vec::new();
    let mut byte = 0;
    for (i, c) in b.iter().enumerate() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 => {
                let prev = if i > 0 { b[i - 1] } else { ' ' };
                let next = b.get(i + 1).copied().unwrap_or(' ');
                if !"<>!=:".contains(prev) && next != '=' {
                    hits.push(byte);
                }
            }
            _ => {}
        }
        byte += c.len_utf8();
    }
    hits
}

pub fn has_top_relation(s: &str) -> bool {
    let mut depth = 0;
    let b: Vec<char> = s.chars().collect();
    for (i, c) in b.iter().enumerate() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '<' | '>' if depth == 0 => {
                if *c == '>' && i > 0 && b[i - 1] == '-' {
                    continue;
                }
                return true;
            }
            _ => {}
        }
    }
    false
}

struct Tex {
    t: Vec<String>,
    i: usize,
}

const TEX_FUNCS: &[&str] = &["sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "coth", "arcsin", "arccos", "arctan", "ln", "log", "exp", "det", "gcd", "max", "min", "arg"];
const CLOSERS: &[&str] = &["}", ")", "]", "\\right", "&", "\\\\", "\\end", "\\}", "\\rfloor", "\\rceil"];

fn tex_tokens(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let mut t = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\\' {
            let mut j = i + 1;
            while j < c.len() && c[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > i + 1 {
                t.push(c[i..j].iter().collect());
                i = j;
                while i < c.len() && c[i] == ' ' {
                    i += 1;
                }
            } else if i + 1 < c.len() {
                t.push(format!("\\{}", c[i + 1]));
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && i + 1 < c.len() && c[i + 1].is_ascii_digit()) {
            let j = number_end(&c, i);
            t.push(c[i..j].iter().collect());
            i = j;
            continue;
        }
        t.push(ch.to_string());
        i += 1;
    }
    t
}

type Piece = (bool, String);

impl Tex {
    fn peek(&self, k: usize) -> Option<&str> {
        self.t.get(self.i + k).map(|s| s.as_str())
    }

    fn take(&mut self) -> Option<String> {
        let t = self.t.get(self.i).cloned();
        self.i += 1;
        t
    }

    fn join(pieces: &[Piece]) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut prev_atom = false;
        for (atom, text) in pieces {
            if *atom && prev_atom {
                out.push("*".into());
            }
            out.push(text.clone());
            prev_atom = *atom;
        }
        out.join(" ")
    }

    fn group(&mut self) -> String {
        match self.peek(0) {
            Some("{") => {
                self.take();
                let inner = self.seq(&["}"], false);
                self.take();
                inner
            }
            None => String::new(),
            _ => {
                let a = self.atom();
                Tex::join(&[a])
            }
        }
    }

    fn script_arg(&mut self) -> String {
        if self.peek(0) == Some("{") {
            return self.group();
        }
        match self.take() {
            None => String::new(),
            Some(t) if t.starts_with('\\') => {
                let name = &t[1..];
                match name {
                    "infty" => "oo".into(),
                    "circ" => "circ".into(),
                    other => other.to_string(),
                }
            }
            Some(t) => t,
        }
    }

    fn raw_group(&mut self) -> String {
        if self.peek(0) != Some("{") {
            return self.take().unwrap_or_default();
        }
        self.take();
        let mut depth = 1;
        let mut out = String::new();
        while let Some(t) = self.take() {
            if t == "{" {
                depth += 1;
            } else if t == "}" {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            if t.starts_with('\\') && t.chars().count() == 2 {
                out.push_str(&t[1..]);
            } else {
                out.push_str(&t);
            }
        }
        out
    }

    fn seq(&mut self, stops: &[&str], term: bool) -> String {
        let mut pieces: Vec<Piece> = Vec::new();
        loop {
            let t = match self.peek(0) {
                None => break,
                Some(t) => t.to_string(),
            };
            if stops.contains(&t.as_str()) || (term && CLOSERS.contains(&t.as_str())) {
                break;
            }
            if term && !pieces.is_empty() && ["+", "-", "=", "<", ">", "\\le", "\\ge", "\\leq", "\\geq", "\\ne", ",", ";"].contains(&t.as_str()) {
                break;
            }
            if term && t == "d" {
                if let Some(v) = self.peek(1) {
                    if v.chars().count() == 1 && v.chars().all(|c| c.is_ascii_alphabetic()) {
                        let after = self.peek(2);
                        if after.is_none() || ["+", "-", "=", "}", ")", "\\right", ","].contains(&after.unwrap()) {
                            break;
                        }
                    }
                }
            }
            if let Some(p) = self.item(&mut pieces) {
                pieces.push(p);
            }
        }
        Tex::join(&pieces)
    }

    fn scripts(&mut self, mut base: Piece) -> Piece {
        while let Some(t) = self.peek(0) {
            match t {
                "'" => {
                    self.take();
                    base = (true, format!("{}'", base.1));
                }
                "^" => {
                    self.take();
                    if self.peek(0) == Some("\\circ") || (self.peek(0) == Some("{") && self.peek(1) == Some("\\circ")) {
                        if self.peek(0) == Some("{") {
                            self.raw_group();
                        } else {
                            self.take();
                        }
                        base = (true, format!("({}*pi/180)", base.1));
                    } else {
                        let a = self.script_arg();
                        base = (true, format!("{}^({})", base.1, a));
                    }
                }
                "_" => {
                    self.take();
                    let sb: String = self.raw_group().chars().filter(|c| c.is_alphanumeric()).collect();
                    base = (true, format!("{}_{}", base.1, sb));
                }
                _ => break,
            }
        }
        base
    }

    fn func_arg(&mut self) -> String {
        match self.peek(0) {
            Some("(") | Some("\\left") => self.atom().1,
            Some("{") => format!("({})", self.group()),
            _ => format!("({})", self.seq(&[], true)),
        }
    }

    fn call(&mut self, name: &str) -> Piece {
        let mut power = None;
        let mut base = None;
        while let Some(t) = self.peek(0) {
            if t == "^" {
                self.take();
                power = Some(self.script_arg());
            } else if t == "_" {
                self.take();
                base = Some(self.script_arg());
            } else {
                break;
            }
        }
        let arg = self.func_arg();
        let name = match name {
            "arcsin" => "asin",
            "arccos" => "acos",
            "arctan" => "atan",
            x => x,
        };
        let mut text = match (name, base) {
            ("log", Some(b)) => format!("log({}, {})", arg, b),
            _ => format!("{}({})", name, arg),
        };
        if let Some(p) = power {
            text = format!("({})^({})", text, p);
        }
        (true, text)
    }

    fn limits(&mut self) -> (Option<String>, Option<String>) {
        let mut lo = None;
        let mut hi = None;
        while let Some(t) = self.peek(0) {
            match t {
                "_" => {
                    self.take();
                    lo = Some(self.script_arg());
                }
                "^" => {
                    self.take();
                    hi = Some(self.script_arg());
                }
                "\\limits" | "\\nolimits" => {
                    self.take();
                }
                _ => break,
            }
        }
        (lo, hi)
    }

    fn integral(&mut self) -> Piece {
        let (lo, hi) = self.limits();
        let start = self.i;
        let mut pieces: Vec<Piece> = Vec::new();
        let mut var = None;
        while let Some(t) = self.peek(0) {
            if ["}", "&", "\\\\", "=", "\\right"].contains(&t) {
                break;
            }
            if t == "d" {
                if let Some(v) = self.peek(1) {
                    if v.chars().count() == 1 && v.chars().all(|c| c.is_ascii_alphabetic()) {
                        let after = self.peek(2);
                        if after.is_none() || ["+", "-", "=", "}", ")", "\\right", ",", "\\,", "\\;"].contains(&after.unwrap()) {
                            self.take();
                            var = self.take();
                            break;
                        }
                    }
                }
            }
            if let Some(p) = self.item(&mut pieces) {
                pieces.push(p);
            }
        }
        let body = Tex::join(&pieces);
        match var {
            None => {
                self.i = start.max(self.i);
                (true, format!("integrate({})", body))
            }
            Some(v) => {
                let body = if body.is_empty() { "1".into() } else { body };
                match (lo, hi) {
                    (Some(a), Some(b)) => (true, format!("integrate({}, ({}, {}, {}))", body, v, a, b)),
                    _ => (true, format!("integrate({}, {})", body, v)),
                }
            }
        }
    }

    fn bigop(&mut self, f: &str) -> Piece {
        let (lo, hi) = self.limits();
        let body = self.seq(&[], true);
        if let (Some(lo), Some(hi)) = (lo, hi) {
            if let Some((v, s)) = lo.split_once('=') {
                return (true, format!("{}({}, ({}, {}, {}))", f, body, v.trim(), s.trim(), hi));
            }
        }
        (true, format!("{}({})", f, body))
    }

    fn limit(&mut self) -> Piece {
        let (lo, _) = self.limits();
        let body = self.seq(&[], true);
        if let Some(lo) = lo {
            if let Some((v, to)) = lo.split_once("->") {
                let mut to = to.trim().to_string();
                let mut dir = "+-";
                if to.ends_with('+') {
                    dir = "+";
                    to.pop();
                } else if to.ends_with('-') {
                    dir = "-";
                    to.pop();
                }
                let to = to.trim().trim_end_matches(['^', '(', ')']).to_string();
                return (true, format!("limit({}, {}, {}, '{}')", body, v.trim(), if to.is_empty() { "0".into() } else { to }, dir));
            }
        }
        (true, format!("limit({})", body))
    }

    fn environment(&mut self) -> Piece {
        let env = self.raw_group();
        if env == "array" && self.peek(0) == Some("{") {
            self.raw_group();
        }
        let mut rows: Vec<Vec<String>> = vec![vec![]];
        let mut cell: Vec<Piece> = Vec::new();
        while let Some(t) = self.peek(0) {
            if t == "\\end" {
                self.take();
                self.raw_group();
                break;
            }
            if t == "&" {
                self.take();
                rows.last_mut().unwrap().push(Tex::join(&cell));
                cell.clear();
                continue;
            }
            if t == "\\\\" {
                self.take();
                rows.last_mut().unwrap().push(Tex::join(&cell));
                cell.clear();
                rows.push(vec![]);
                continue;
            }
            if let Some(p) = self.item(&mut cell) {
                cell.push(p);
            }
        }
        rows.last_mut().unwrap().push(Tex::join(&cell));
        let rows: Vec<Vec<String>> = rows.into_iter().filter(|r| r.iter().any(|x| !x.trim().is_empty())).collect();
        let body = format!(
            "[{}]",
            rows.iter().map(|r| format!("[{}]", r.iter().map(|x| if x.trim().is_empty() { "0".to_string() } else { x.clone() }).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join(", ")
        );
        if env.starts_with("vmatrix") {
            (true, format!("det({})", body))
        } else {
            (true, body)
        }
    }

    fn atom(&mut self) -> Piece {
        let t = match self.take() {
            None => return (true, String::new()),
            Some(t) => t,
        };
        if t == "\\left" {
            return self.atom();
        }
        let opens = [("(", ")"), ("[", "]"), ("\\{", "\\}"), ("\\lbrace", "\\rbrace"), ("\\langle", "\\rangle")];
        if let Some((_, close)) = opens.iter().find(|(o, _)| *o == t) {
            let inner = self.seq(&[close, "\\right"], false);
            if self.peek(0) == Some("\\right") {
                self.take();
            }
            if let Some(p) = self.peek(0) {
                if [")", "]", "\\}", "\\rbrace", "\\rangle", "."].contains(&p) {
                    self.take();
                }
            }
            return self.scripts((true, format!("({})", inner)));
        }
        if t == "|" || t == "\\vert" || t == "\\lvert" {
            let inner = self.seq(&["|", "\\vert", "\\rvert", "\\right"], false);
            if self.peek(0) == Some("\\right") {
                self.take();
            }
            self.take();
            return self.scripts((true, format!("abs({})", inner)));
        }
        if t == "{" {
            let inner = self.seq(&["}"], false);
            self.take();
            return self.scripts((true, format!("({})", inner)));
        }
        if t.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return self.scripts((true, t));
        }
        if t.chars().count() == 1 && t.chars().all(|c| c.is_alphabetic()) {
            return self.scripts((true, t));
        }
        if let Some(name) = t.strip_prefix('\\') {
            let name = name.to_string();
            match name.as_str() {
                "frac" | "dfrac" | "tfrac" | "cfrac" => {
                    let num = self.group();
                    let den = self.group();
                    let nn: String = num.chars().filter(|c| !c.is_whitespace()).collect();
                    let dd: String = den.chars().filter(|c| !c.is_whitespace() && *c != '*').collect();
                    let order = if nn == "d" { Some("1".to_string()) } else { nn.strip_prefix("d^(").and_then(|r| r.strip_suffix(')')).map(|x| x.to_string()) };
                    if let Some(order) = order {
                        if let Some(rest) = dd.strip_prefix('d') {
                            let v: String = rest.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
                            if v.len() == 1 {
                                let body = self.seq(&[], true);
                                return (true, format!("diff({}, {}, {})", if body.is_empty() { "0".into() } else { body }, v, order));
                            }
                        }
                    }
                    return self.scripts((true, format!("(({})/({}))", num, den)));
                }
                "binom" => {
                    let a = self.group();
                    let b = self.group();
                    return (true, format!("binomial({}, {})", a, b));
                }
                "sqrt" => {
                    let mut idx = None;
                    if self.peek(0) == Some("[") {
                        self.take();
                        idx = Some(self.seq(&["]"], false));
                        self.take();
                    }
                    let body = self.group();
                    return self.scripts((true, match idx {
                        Some(k) => format!("root({}, {})", body, k),
                        None => format!("sqrt({})", body),
                    }));
                }
                "mathrm" | "text" | "textrm" | "mathit" | "operatorname" | "mathbf" | "textit" | "mathsf" | "mbox" => {
                    let word: String = self.raw_group().chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
                    if TEX_FUNCS.contains(&word.as_str()) || ["asin", "acos", "atan", "sign", "erf", "abs"].contains(&word.as_str()) {
                        return self.call(&word);
                    }
                    return self.scripts((true, if word.is_empty() { "1".into() } else { word }));
                }
                "int" | "iint" | "oint" => return self.integral(),
                "sum" => return self.bigop("sum"),
                "prod" => return self.bigop("product"),
                "lim" => return self.limit(),
                "lfloor" | "lceil" => {
                    let close = if name == "lfloor" { "\\rfloor" } else { "\\rceil" };
                    let inner = self.seq(&[close, "\\right"], false);
                    if self.peek(0) == Some("\\right") {
                        self.take();
                    }
                    self.take();
                    return self.scripts((true, format!("{}({})", if name == "lfloor" { "floor" } else { "ceiling" }, inner)));
                }
                "begin" => return self.environment(),
                "infty" => return self.scripts((true, "oo".into())),
                "pi" => return self.scripts((true, "pi".into())),
                "varphi" => return self.scripts((true, "phi".into())),
                "vartheta" => return self.scripts((true, "theta".into())),
                "varepsilon" => return self.scripts((true, "epsilon".into())),
                _ => {}
            }
            if TEX_FUNCS.contains(&name.as_str()) {
                return self.call(&name);
            }
            if crate::expr::GREEK.contains(&name.as_str()) || ["Gamma", "Delta", "Theta", "Lambda", "Xi", "Pi", "Sigma", "Phi", "Psi", "Omega"].contains(&name.as_str()) {
                return self.scripts((true, name));
            }
            let op = match name.as_str() {
                "cdot" | "times" | "ast" => "*",
                "div" => "/",
                "le" | "leq" => "<=",
                "ge" | "geq" => ">=",
                "ne" | "neq" => "!=",
                "lt" => "<",
                "gt" => ">",
                "to" | "rightarrow" => "->",
                "pm" => "+",
                "approx" | "equiv" => "=",
                "%" => "%",
                "{" => "(",
                "}" => ")",
                "circ" => "*pi/180",
                _ => "",
            };
            if !op.is_empty() {
                return (false, op.into());
            }
            return (false, String::new());
        }
        if "+-*/=<>!,;:)]".contains(t.as_str()) && t.chars().count() == 1 {
            return (false, t);
        }
        if t == "&" || t == "\\\\" {
            return (false, String::new());
        }
        if t.chars().all(|c| c.is_alphanumeric()) {
            return (true, t);
        }
        (false, String::new())
    }

    fn item(&mut self, pieces: &mut Vec<Piece>) -> Option<Piece> {
        let t = self.peek(0)?.to_string();
        if t == "\\right" {
            self.take();
            self.take();
            return None;
        }
        if t.chars().count() == 1 && "+-*/=<>!,;:)]".contains(t.as_str()) {
            self.take();
            if t == "!" {
                if let Some((a, s)) = pieces.pop() {
                    return Some((a, format!("{}!", s)));
                }
            }
            return Some((false, t));
        }
        if t == "^" || t == "_" {
            if let Some(p) = pieces.pop() {
                return Some(self.scripts(p));
            }
            self.take();
            self.group();
            return None;
        }
        let p = self.atom();
        if p.1.is_empty() {
            None
        } else {
            Some(p)
        }
    }
}

pub fn latex_to_text(s: &str) -> String {
    let mut s = s.trim();
    if s.starts_with("$$") && s.ends_with("$$") && s.len() > 4 {
        s = &s[2..s.len() - 2];
    } else if s.starts_with('$') && s.ends_with('$') && s.len() > 2 {
        s = &s[1..s.len() - 1];
    }
    if s.starts_with("\\[") && s.ends_with("\\]") {
        s = &s[2..s.len() - 2];
    }
    let mut r = Tex { t: tex_tokens(s), i: 0 };
    let out = r.seq(&[], false);
    let out = out.replace("- >", "->").replace("< =", "<=").replace("> =", ">=").replace("! =", "!=").replace(": =", ":=");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> A {
        parse(s, &|n| ["sin", "cos", "sqrt", "f", "log"].contains(&n)).unwrap()
    }

    #[test]
    fn normalizes() {
        assert_eq!(normalize("3 × 4 ÷ 2 − 1"), "3 * 4 / 2 - 1");
        assert_eq!(normalize("x²"), "x^(2)");
        assert_eq!(normalize("20% of 150"), "(20/100)*(150)");
        assert_eq!(normalize("150 + 10%"), "(150)*(1+10/100)");
        assert_eq!(normalize("80 - 25%"), "(80)*(1-25/100)");
        assert_eq!(normalize("0xFF + 0b11"), "255 + 3");
        assert_eq!(normalize("1,000,000 + 1"), "1000000 + 1");
        assert_eq!(normalize("max(1,000)"), "max(1,000)");
        assert_eq!(normalize("$1,200.50"), "1200.50 USD");
        assert_eq!(normalize("30°"), "(30*pi/180)");
        assert_eq!(normalize("20°C"), "20 degC");
        assert_eq!(normalize("A^T"), "A.T");
        assert_eq!(normalize("x ** 2"), "x ^ 2");
    }

    #[test]
    fn parses_implicit_products() {
        assert_eq!(p("2x"), A::Bin('*', Box::new(A::Num("2".into())), Box::new(A::Id("x".into()))));
        assert_eq!(p("sin x"), A::Call("sin".into(), vec![A::Id("x".into())], 0));
        assert_eq!(p("f'(x)"), A::Call("f".into(), vec![A::Id("x".into())], 1));
        assert!(matches!(p("sin^2 x"), A::Pow(..)));
        assert!(matches!(p("-x^2"), A::Neg(_)));
        assert!(matches!(p("[[1,2],[3,4]]"), A::List(_)));
        assert!(matches!(p("x + y = 3"), A::Rel(..)));
        assert!(matches!(p("5!"), A::Fact(_)));
        assert!(matches!(p("|x|"), A::Abs(_)));
        assert!(matches!(p("2(x+1)"), A::Bin('*', ..)));
        assert!(matches!(p("x(y+1)"), A::Bin('*', ..)));
    }

    #[test]
    fn tex() {
        assert_eq!(latex_to_text("\\frac{a}{b}"), "((a)/(b))");
        assert_eq!(latex_to_text("\\sqrt[3]{8}"), "root(8, 3)");
        assert_eq!(latex_to_text("2x"), "2 * x");
        assert_eq!(latex_to_text("\\sin^2 x"), "(sin((x)))^(2)");
        assert_eq!(latex_to_text("\\int_0^1 x^2 \\, dx"), "integrate(x^(2), (x, 0, 1))");
        assert_eq!(latex_to_text("\\int \\sin x dx"), "integrate(sin((x)), x)");
        assert_eq!(latex_to_text("\\sum_{k=1}^{10} k"), "sum(k, (k, 1, 10))");
        assert_eq!(latex_to_text("\\lim_{x \\to 0} \\frac{\\sin x}{x}"), "limit(((sin((x)))/(x)), x, 0, '+-')");
        assert_eq!(latex_to_text("\\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix}"), "[[1, 2], [3, 4]]");
        assert_eq!(latex_to_text("\\frac{d}{dx} x^3"), "diff(x^(3), x, 1)");
        assert_eq!(latex_to_text("$\\frac{1}{2}$"), "((1)/(2))");
        assert_eq!(latex_to_text("30^\\circ"), "(30*pi/180)");
    }

    #[test]
    fn splits() {
        assert_eq!(split_top("f(a, b), g(c)", &[',']), vec!["f(a, b)", "g(c)"]);
        assert_eq!(top_equals("x <= 3"), Vec::<usize>::new());
        assert_eq!(top_equals("2x + 3 = 11"), vec![7]);
        assert!(top_equals("solve(x = 1)").is_empty());
    }
}
