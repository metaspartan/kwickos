pub const DEFAULT_TITLE: &str = "New Note";
pub const TITLE_MAX: usize = 80;
pub const SNIPPET_MAX: usize = 160;

const LATIN1: &str = "AAAAAAACEEEEIIIIDNOOOOO×OUUUUYÞsaaaaaaaceeeeiiiidnooooo÷ouuuuyþy";
const LATIN_A: &str = "AaAaAaCcCcCcCcDdDdEeEeEeEeEeGgGgGgGgHhHhIiIiIiIiIiJjJjKkkLlLlLlLlLlNnNnNnnNnOoOoOoOoRrRrRrSsSsSsSsTtTtTtUuUuUuUuUuUuWwYyYZzZzZzs";

pub fn deaccent(c: char) -> Option<char> {
    let u = c as u32;
    if (0x300..0x370).contains(&u) {
        return None;
    }
    if (0xc0..0x100).contains(&u) {
        return LATIN1.chars().nth((u - 0xc0) as usize);
    }
    if (0x100..0x180).contains(&u) {
        return LATIN_A.chars().nth((u - 0x100) as usize);
    }
    Some(c)
}

pub fn fold(s: &str) -> String {
    s.chars().filter_map(deaccent).flat_map(|c| c.to_lowercase()).collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn fence(line: &str) -> Option<String> {
    let lead = line.len() - line.trim_start_matches(' ').len();
    if lead > 3 {
        return None;
    }
    let rest = &line[lead..];
    let first = rest.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let run: String = rest.chars().take_while(|c| *c == first).collect();
    if run.chars().count() >= 3 {
        Some(run)
    } else {
        None
    }
}

fn closes(line: &str, open: &str) -> bool {
    match fence(line) {
        Some(m) => m.starts_with(open.chars().next().unwrap_or('`')) && m.len() >= open.len() && line.trim()[m.len()..].trim().is_empty(),
        None => false,
    }
}

fn is_list_line(line: &str) -> bool {
    let t = line.trim_start();
    let mut cs = t.chars();
    match cs.next() {
        Some('-') | Some('*') | Some('+') => cs.next().map(char::is_whitespace).unwrap_or(false),
        Some(c) if c.is_ascii_digit() => {
            let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
            let after: Vec<char> = t.chars().skip(digits).take(2).collect();
            digits <= 9 && after.len() == 2 && (after[0] == '.' || after[0] == ')') && after[1].is_whitespace()
        }
        _ => false,
    }
}

pub fn each_line(body: &str, f: impl Fn(&str) -> String) -> String {
    let mut lines: Vec<String> = body.split('\n').map(String::from).collect();
    let mut open: Option<String> = None;
    for i in 0..lines.len() {
        if let Some(o) = &open {
            if closes(&lines[i], o) {
                open = None;
            }
            continue;
        }
        if let Some(m) = fence(&lines[i]) {
            open = Some(m);
            continue;
        }
        if lines[i].starts_with("    ") && (i == 0 || lines[i - 1].trim().is_empty()) && !is_list_line(&lines[i]) {
            continue;
        }
        lines[i] = f(&lines[i]);
    }
    lines.join("\n")
}

pub fn outside_code(line: &str, mut f: impl FnMut(&str) -> String) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut seg = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '`' {
            let k = c[i..].iter().take_while(|x| **x == '`').count();
            let mut found = None;
            let mut j = i + k + 1;
            while j + k <= c.len() {
                if c[j..j + k].iter().all(|x| *x == '`') {
                    found = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(j) = found {
                out.push_str(&f(&seg));
                seg.clear();
                out.extend(&c[i..j + k]);
                i = j + k;
                continue;
            }
            seg.extend(&c[i..i + k]);
            i += k;
            continue;
        }
        seg.push(c[i]);
        i += 1;
    }
    out.push_str(&f(&seg));
    out
}

pub fn delim_sub(s: &str, d: &str, open: &str, close: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let dc: Vec<char> = d.chars().collect();
    let dl = dc.len();
    let at = |i: usize| i + dl <= c.len() && c[i..i + dl] == dc[..];
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if at(i) && (i == 0 || !(is_word(c[i - 1]) || c[i - 1] == '\\')) && i + dl < c.len() && !c[i + dl].is_whitespace() && c[i + dl] != '_' {
            let mut j = i + dl + 1;
            let mut hit = None;
            while j + dl <= c.len() {
                if at(j) && !c[j - 1].is_whitespace() && c[j - 1] != '_' && c[j - 1] != '\\' && (j + dl == c.len() || !is_word(c[j + dl])) {
                    hit = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(j) = hit {
                out.push_str(open);
                out.extend(&c[i + dl..j]);
                out.push_str(close);
                i = j + dl;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

pub fn for_editor(body: &str) -> String {
    each_line(body, |line| {
        outside_code(line, |s| delim_sub(&delim_sub(s, "__", "**", "**"), "_", "*", "*")).replace("![](", "![image](")
    })
}

fn is_hr(t: &str) -> bool {
    let t = t.trim();
    let n = t.chars().filter(|c| matches!(c, '-' | '*' | '_')).count();
    n >= 3 && t.chars().all(|c| matches!(c, '-' | '*' | '_') || c.is_whitespace()) && !t.starts_with(char::is_whitespace)
}

fn heading_prefix(t: &str) -> Option<usize> {
    let n = t.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&n) && t[n..].chars().next().map(char::is_whitespace).unwrap_or(true) {
        Some(n)
    } else {
        None
    }
}

fn block_start(line: &str) -> bool {
    let t = line.trim_start();
    if t.is_empty() {
        return false;
    }
    let first = t.chars().next().unwrap();
    let second = t.chars().nth(1);
    if matches!(first, '-' | '*' | '+') && second.map(char::is_whitespace).unwrap_or(true) {
        return true;
    }
    if first.is_ascii_digit() {
        let n = t.chars().take_while(|c| c.is_ascii_digit()).count();
        let rest: Vec<char> = t.chars().skip(n).take(2).collect();
        if n <= 9 && !rest.is_empty() && (rest[0] == '.' || rest[0] == ')') && rest.get(1).map(|c| c.is_whitespace()).unwrap_or(true) {
            return true;
        }
    }
    if heading_prefix(t).is_some() || is_hr(t) {
        return true;
    }
    if t.starts_with('>') || t.starts_with("```") || t.starts_with("~~~") || t.starts_with('|') || t.starts_with('<') || t.starts_with("![") {
        return true;
    }
    if t.starts_with('[') {
        if let Some(k) = t.find(']') {
            return t[k + 1..].starts_with(':');
        }
    }
    false
}

fn no_join_prev(prev: &str) -> bool {
    let t = prev.trim_start();
    heading_prefix(t).is_some() || t.starts_with("```") || t.starts_with("~~~") || t.starts_with('|') || is_hr(t) || t.starts_with('<')
}

pub fn unwrap(body: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut open: Option<String> = None;
    for line in body.split('\n') {
        if let Some(o) = &open {
            let m = fence(line);
            out.push(line.to_string());
            if let Some(m) = m {
                if m.starts_with(o.chars().next().unwrap()) && m.len() >= o.len() {
                    open = None;
                }
            }
            continue;
        }
        if let Some(m) = fence(line) {
            open = Some(m);
            out.push(line.to_string());
            continue;
        }
        let join = match out.last() {
            Some(prev) => {
                !line.trim().is_empty()
                    && !prev.trim().is_empty()
                    && !block_start(line)
                    && !no_join_prev(prev)
                    && !prev.ends_with("  ")
                    && !prev.ends_with('\\')
                    && !line.starts_with("        ")
                    && fence(prev).is_none()
            }
            None => false,
        };
        if join {
            let prev = out.pop().unwrap();
            out.push(format!("{} {}", prev.trim_end(), line.trim()));
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n")
}

fn token_at(c: &[char], i: usize) -> Option<(usize, &'static str)> {
    let rest: String = c[i..c.len().min(i + 4)].iter().collect();
    for t in ["</u>", "<u>", "**", "~~", "*"] {
        if rest.starts_with(t) {
            return Some((t.chars().count(), t));
        }
    }
    None
}

pub fn fix_nesting(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut h = 0;
    while h < c.len() && c[h].is_whitespace() {
        h += 1;
    }
    let lead_end = {
        let t: String = c[h..].iter().collect();
        let mut n = 0;
        let tc: Vec<char> = t.chars().collect();
        if !tc.is_empty() && matches!(tc[0], '-' | '*' | '+') && tc.get(1).map(|x| x.is_whitespace()).unwrap_or(false) {
            n = 1;
            while n < tc.len() && tc[n].is_whitespace() {
                n += 1;
            }
            if tc.len() >= n + 3 && tc[n] == '[' && matches!(tc[n + 1], ' ' | 'x' | 'X') && tc[n + 2] == ']' {
                let mut m = n + 3;
                while m < tc.len() && tc[m].is_whitespace() {
                    m += 1;
                }
                if m > n + 3 {
                    n = m;
                }
            }
        } else if let Some(k) = heading_prefix(&t) {
            n = k;
            while n < tc.len() && tc[n].is_whitespace() {
                n += 1;
            }
        } else if !tc.is_empty() && tc[0] == '>' {
            n = 1;
            if tc.get(1) == Some(&' ') {
                n = 2;
            }
        } else if !tc.is_empty() && tc[0].is_ascii_digit() {
            let d = tc.iter().take_while(|x| x.is_ascii_digit()).count();
            if d <= 9 && matches!(tc.get(d), Some('.') | Some(')')) && tc.get(d + 1).map(|x| x.is_whitespace()).unwrap_or(false) {
                n = d + 1;
                while n < tc.len() && tc[n].is_whitespace() {
                    n += 1;
                }
            }
        }
        h + n
    };
    let body = &c[lead_end..];
    let mut tokens: Vec<(usize, usize, &str)> = Vec::new();
    let mut i = 0;
    while i < body.len() {
        if body[i] == '\\' {
            i += 2;
            continue;
        }
        if let Some((len, t)) = token_at(body, i) {
            tokens.push((i, i + len, t));
            i += len;
            continue;
        }
        i += 1;
    }
    if tokens.is_empty() {
        return text.to_string();
    }
    let mut out: String = c[..lead_end].iter().collect();
    let mut stack: Vec<&str> = Vec::new();
    let mut last = 0;
    let mut a = 0;
    while a < tokens.len() {
        let mut b = a;
        while b + 1 < tokens.len() && tokens[b + 1].0 == tokens[b].1 {
            b += 1;
        }
        out.extend(&body[last..tokens[a].0]);
        let mut closers: Vec<&str> = Vec::new();
        let mut openers: Vec<&str> = Vec::new();
        for (_, _, t) in &tokens[a..=b] {
            let kind = if *t == "<u>" || *t == "</u>" { "u" } else { *t };
            if (*t == "</u>" || (*t != "<u>" && stack.contains(&kind))) && stack.contains(&kind) && !closers.contains(&kind) {
                closers.push(kind);
            } else {
                openers.push(t);
            }
        }
        for k in stack.clone().into_iter().rev() {
            if closers.contains(&k) {
                let pos = stack.iter().rposition(|x| *x == k).unwrap();
                stack.remove(pos);
                out.push_str(if k == "u" { "</u>" } else { k });
            }
        }
        for t in openers {
            if t == "</u>" {
                continue;
            }
            stack.push(if t == "<u>" { "u" } else { t });
            out.push_str(t);
        }
        last = tokens[b].1;
        a = b + 1;
    }
    out.extend(&body[last..]);
    out
}

pub fn from_editor(markdown: &str) -> String {
    let body = markdown.replace("\r\n", "\n").replace('\u{2028}', "\n").replace('\u{a0}', " ");
    let body = unwrap(&body);
    let body = each_line(&body, |line| outside_code(line, |s| delim_sub(s, "_", "<u>", "</u>")));
    let body = each_line(&body, |line| if line.contains('`') { line.to_string() } else { fix_nesting(line) });
    let mut lines: Vec<String> = body.split('\n').map(|l| if l.ends_with("  ") { l.to_string() } else { l.trim_end().to_string() }).collect();
    while lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        lines.pop();
    }
    while lines.first().map(|l| l.trim().is_empty()).unwrap_or(false) {
        lines.remove(0);
    }
    if lines.is_empty() {
        String::new()
    } else {
        lines.join("\n") + "\n"
    }
}

fn table_sep(line: &str) -> bool {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let cells: Vec<&str> = t.split('|').collect();
    cells.len() >= 2
        && cells.iter().all(|c| {
            let c = c.trim();
            let c = c.strip_prefix(':').unwrap_or(c);
            let c = c.strip_suffix(':').unwrap_or(c);
            c.len() >= 3 && c.chars().all(|x| x == '-')
        })
}

fn table_row(line: &str) -> bool {
    let t = line.trim_start();
    let t = t.strip_prefix('|').unwrap_or(t);
    match t.find('|') {
        Some(k) => k > 0 && t.len() > k + 1,
        None => false,
    }
}

fn html_tag(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    for i in 0..c.len() {
        if c[i] != '<' {
            continue;
        }
        let rest: String = c[i + 1..].iter().collect();
        let low = rest.to_ascii_lowercase();
        if low.starts_with("u>") || low.starts_with("/u>") || low.starts_with("!--") {
            if low.starts_with("!--") {
                return true;
            }
            continue;
        }
        if low.starts_with("br") {
            let after = low[2..].trim_start();
            if after.starts_with('>') || after.starts_with("/>") {
                continue;
            }
        }
        let r: Vec<char> = rest.chars().collect();
        let (slash, start) = if r.first() == Some(&'/') { (true, 1) } else { (false, 0) };
        if !r.get(start).map(|x| x.is_ascii_alphabetic()).unwrap_or(false) {
            continue;
        }
        let mut k = start + 1;
        while k < r.len() && (r[k].is_ascii_alphanumeric() || r[k] == '-') {
            k += 1;
        }
        match r.get(k) {
            Some('>') => return true,
            Some('/') if !slash && r.get(k + 1) == Some(&'>') => return true,
            Some(x) if x.is_whitespace() && !slash => {
                if r[k..].contains(&'>') {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn strip_code_spans(line: &str) -> String {
    let mut out = String::new();
    let mut keep = String::new();
    let _ = outside_code(line, |s| {
        keep.push_str(s);
        String::new()
    });
    out.push_str(&keep);
    out
}

pub fn rich_ok(body: &str) -> bool {
    let lines: Vec<&str> = body.split('\n').collect();
    let mut open: Option<String> = None;
    for (i, line) in lines.iter().enumerate() {
        if let Some(o) = &open {
            if let Some(m) = fence(line) {
                if m.starts_with(o.chars().next().unwrap()) {
                    open = None;
                }
            }
            continue;
        }
        if let Some(m) = fence(line) {
            open = Some(m);
            continue;
        }
        if table_sep(line) && i > 0 && table_row(lines[i - 1]) {
            return false;
        }
        if line.trim_start().starts_with("[^") && line.contains("]:") {
            return false;
        }
        if html_tag(&strip_code_spans(line)) {
            return false;
        }
    }
    true
}

pub fn replace_links(s: &str, f: &dyn Fn(bool, &str, &str) -> String) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let bang = c[i] == '!' && c.get(i + 1) == Some(&'[');
        if c[i] == '[' || bang {
            let lb = if bang { i + 1 } else { i };
            if let Some(rb) = c[lb + 1..].iter().position(|x| *x == ']').map(|p| p + lb + 1) {
                if c.get(rb + 1) == Some(&'(') {
                    if let Some(rp) = c[rb + 2..].iter().position(|x| *x == ')').map(|p| p + rb + 2) {
                        let label: String = c[lb + 1..rb].iter().collect();
                        let target: String = c[rb + 2..rp].iter().collect();
                        out.push_str(&f(bang, &label, &target));
                        i = rp + 1;
                        continue;
                    }
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

pub fn link_target(content: &str) -> &str {
    content.split_whitespace().next().unwrap_or("")
}

fn remove_tags(s: &str) -> String {
    let s = s.replace("<u>", "").replace("</u>", "");
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '<' {
            if let Some(p) = c[i + 1..].iter().position(|x| *x == '>') {
                if p > 0 {
                    i += p + 2;
                    continue;
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn unescape(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\\' && i + 1 < c.len() && "\\`*_{}[]()#+-.!|~<>".contains(c[i + 1]) {
            out.push(c[i + 1]);
            i += 2;
            continue;
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn drop_markers(s: &str) -> String {
    let s = s.replace("~~", "").replace("__", "");
    let s: String = s.chars().filter(|c| *c != '*' && *c != '`').collect();
    delim_sub(&s, "_", "", "")
}

pub fn strip_inline(s: &str) -> String {
    let s = replace_links(s, &|bang, label, _| if bang { String::new() } else { label.to_string() });
    let s = remove_tags(&s);
    unescape(&drop_markers(&s)).trim().to_string()
}

pub fn text_inline(s: &str) -> String {
    let s = replace_links(s, &|bang, label, content| {
        if bang {
            format!("[{}]", if label.is_empty() { "Image" } else { label })
        } else {
            let t = link_target(content);
            if label == t {
                label.to_string()
            } else {
                format!("{} ({})", label, t)
            }
        }
    });
    let s = s.replace("<u>", "").replace("</u>", "");
    unescape(&drop_markers(&s))
}

fn strip_list_prefix(s: &str) -> &str {
    let mut cs = s.char_indices();
    match cs.next() {
        Some((_, '-')) | Some((_, '*')) | Some((_, '+')) => {
            if s[1..].starts_with(char::is_whitespace) {
                return s[1..].trim_start();
            }
        }
        Some((_, c)) if c.is_ascii_digit() => {
            let n = s.chars().take_while(|c| c.is_ascii_digit()).count();
            if n <= 9 && (s[n..].starts_with('.') || s[n..].starts_with(')')) && s[n + 1..].starts_with(char::is_whitespace) {
                return s[n + 1..].trim_start();
            }
        }
        _ => {}
    }
    s
}

pub fn line_text(line: &str) -> String {
    let mut s = line.trim();
    if let Some(n) = heading_prefix(s) {
        if s.len() > n && s[n..].starts_with(char::is_whitespace) {
            s = s[n..].trim_start();
        }
    }
    if let Some(r) = s.strip_prefix('>') {
        s = r.strip_prefix(' ').unwrap_or(r);
    }
    s = strip_list_prefix(s);
    for p in ["[ ]", "[x]", "[X]"] {
        if let Some(r) = s.strip_prefix(p) {
            if r.starts_with(char::is_whitespace) {
                s = r.trim_start();
            }
        }
    }
    if is_hr(s) || fence(s).is_some() || table_sep(s) {
        return String::new();
    }
    if s.len() > 1 && s.starts_with('|') && s.ends_with('|') {
        let joined = s.trim_matches('|').split('|').map(str::trim).filter(|c| !c.is_empty()).collect::<Vec<_>>().join("  ");
        return strip_inline(&joined);
    }
    strip_inline(s)
}

pub fn title_of(body: &str) -> String {
    for line in body.split('\n') {
        let t = line_text(line);
        if !t.is_empty() {
            return t.chars().take(200).collect();
        }
    }
    String::new()
}

pub fn snippet_of(body: &str, title: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut seen = false;
    let mut size = 0;
    for line in body.split('\n') {
        let t = line_text(line);
        if t.is_empty() {
            continue;
        }
        if !seen && t == title {
            seen = true;
            continue;
        }
        size += t.chars().count() + 1;
        parts.push(t);
        if size > SNIPPET_MAX {
            break;
        }
    }
    parts.join(" ").chars().take(SNIPPET_MAX).collect()
}

pub fn plain_of(body: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut open: Option<String> = None;
    for line in body.split('\n') {
        if let Some(o) = &open {
            match fence(line) {
                Some(m) if m.starts_with(o.chars().next().unwrap()) => open = None,
                _ => out.push(line.to_string()),
            }
            continue;
        }
        if let Some(m) = fence(line) {
            open = Some(m);
            continue;
        }
        let t = line_text(line);
        if !t.is_empty() {
            out.push(t);
        }
    }
    out.join("\n")
}

pub fn to_text(body: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut open: Option<String> = None;
    for line in body.split('\n') {
        if let Some(o) = &open {
            match fence(line) {
                Some(m) if m.starts_with(o.chars().next().unwrap()) => open = None,
                _ => out.push(format!("    {}", line)),
            }
            continue;
        }
        if let Some(m) = fence(line) {
            open = Some(m);
            continue;
        }
        let ind = line.len() - line.trim_start_matches(' ').len();
        let s = line.trim();
        let pad = " ".repeat(ind);
        if is_hr(s) {
            out.push("\u{2014}\u{2014}\u{2014}".into());
            continue;
        }
        if matches!(s.chars().next(), Some('-') | Some('*') | Some('+')) && s[1..].starts_with(char::is_whitespace) {
            let r = s[1..].trim_start();
            let mut check = None;
            for (p, v) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
                if let Some(rest) = r.strip_prefix(p) {
                    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                        check = Some((v, rest.trim_start()));
                    }
                }
            }
            match check {
                Some((v, rest)) => out.push(format!("{}{} {}", pad, if v { '\u{2611}' } else { '\u{2610}' }, text_inline(rest))),
                None => out.push(format!("{}\u{2022} {}", pad, text_inline(r))),
            }
            continue;
        }
        if s.starts_with(|c: char| c.is_ascii_digit()) {
            let n = s.chars().take_while(|c| c.is_ascii_digit()).count();
            if n <= 9 && (s[n..].starts_with('.') || s[n..].starts_with(')')) && s[n + 1..].starts_with(char::is_whitespace) {
                out.push(format!("{}{} {}", pad, &s[..n + 1], text_inline(s[n + 1..].trim_start())));
                continue;
            }
        }
        if let Some(n) = heading_prefix(s) {
            if s.len() > n && s[n..].starts_with(char::is_whitespace) {
                out.push(text_inline(s[n..].trim_start()));
                continue;
            }
        }
        let q = s.strip_prefix('>').map(|r| r.strip_prefix(' ').unwrap_or(r)).unwrap_or(s);
        out.push(format!("{}{}", pad, text_inline(q)));
    }
    let text = out.join("\n");
    let text = text.trim_matches('\n');
    let mut res = String::new();
    let mut blank = 0;
    for l in text.split('\n') {
        if l.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        res.push_str(l);
        res.push('\n');
    }
    if res.is_empty() {
        res.push('\n');
    }
    res
}

pub fn file_name(title: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if (c as u32) < 0x20 || c == '\u{7f}' || "/\\:*?\"<>|".contains(c) {
            s.push(' ');
        } else {
            s.push(c);
        }
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim_start_matches('.').trim().to_string();
    let s = if s.chars().count() > TITLE_MAX {
        let cut: String = s.chars().take(TITLE_MAX).collect();
        let cut = match cut.rfind(' ') {
            Some(sp) if cut[..sp].chars().count() > TITLE_MAX / 2 => cut[..sp].to_string(),
            _ => cut,
        };
        cut.trim_end_matches(|c| " .,;:-".contains(c)).to_string()
    } else {
        s
    };
    if s.is_empty() {
        DEFAULT_TITLE.to_string()
    } else {
        s
    }
}

fn safe_run(s: &str, allow_dot: bool) -> String {
    let mut out = String::new();
    let mut bad = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || (allow_dot && c == '.') {
            if bad {
                out.push('-');
                bad = false;
            }
            out.push(c);
        } else {
            bad = true;
        }
    }
    if bad {
        out.push('-');
    }
    out
}

pub fn safe_attachment_name(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    let (stem, ext) = match base.rfind('.') {
        Some(k) if k > 0 => (&base[..k], &base[k..]),
        _ => (base, ""),
    };
    let ascii: String = stem.chars().filter_map(deaccent).filter(|c| c.is_ascii()).collect();
    let mut stem = safe_run(&ascii, true).trim_matches(|c| c == '-' || c == '.').to_string();
    if stem.is_empty() {
        stem = "attachment".into();
    }
    let stem: String = stem.chars().take(60).collect();
    let ext: String = ext.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_' || *c == '-').take(10).collect();
    let ext = if ext.is_empty() || ext.starts_with('.') { ext } else { format!(".{}", ext) };
    stem + &ext
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underline_from_editor() {
        assert_eq!(from_editor("Some _under_ and *it* and `a_b_c` x_y_z\n"), "Some <u>under</u> and *it* and `a_b_c` x_y_z\n");
        assert_eq!(from_editor("```\n_keep_\n```\n"), "```\n_keep_\n```\n");
    }

    #[test]
    fn unwrap_paragraphs() {
        let out = from_editor("A long line that the writer\nwrapped here\n\n- item that\n  wraps too\n- next\n1.  one\n# Head\nnot joined\n");
        assert!(out.contains("A long line that the writer wrapped here\n"));
        assert!(out.contains("- item that wraps too\n- next\n1.  one\n"));
        assert!(out.contains("# Head\nnot joined"));
        let out = from_editor("```\na\nb\n```\nafter\n\nhard  \nbreak\n");
        assert!(out.contains("```\na\nb\n```\nafter"));
        assert!(out.contains("hard  \nbreak"));
    }

    #[test]
    fn nesting() {
        assert_eq!(from_editor("Some **bold and _under**_"), "Some **bold and <u>under</u>**\n");
        assert_eq!(from_editor("~~s **b~~**"), "~~s **b**~~\n");
        assert_eq!(from_editor("5 * 3 * 2"), "5 * 3 * 2\n");
        assert_eq!(from_editor("*it **both***"), "*it **both***\n");
        assert_eq!(from_editor("- [ ] **x** and *y*"), "- [ ] **x** and *y*\n");
    }

    #[test]
    fn editor_input() {
        assert_eq!(for_editor("_it_ __bold__ snake_case ![](a.png) `_x_`"), "*it* **bold** snake_case ![image](a.png) `_x_`");
        assert_eq!(for_editor("```\n_x_\n```"), "```\n_x_\n```");
    }

    #[test]
    fn rich() {
        assert!(rich_ok("# T\n\n- [ ] a\n\n<u>x</u> and <https://kwickos.org>\n"));
        assert!(!rich_ok("| a | b |\n|---|---|\n| 1 | 2 |\n"));
        assert!(!rich_ok("<div>x</div>\n"));
        assert!(!rich_ok("text[^1]\n\n[^1]: note\n"));
        assert!(rich_ok("```\n<div>\n| a |\n|---|\n```\n"));
        assert!(rich_ok("a `<div>` b\n"));
    }

    #[test]
    fn titles() {
        let body = "# **Groceries** list\n\n- [ ] milk\n- [x] [eggs](https://x)\n";
        let t = title_of(body);
        assert_eq!(t, "Groceries list");
        assert_eq!(snippet_of(body, &t), "milk eggs");
        assert_eq!(title_of("\n\n---\n\n"), "");
        assert_eq!(line_text("| Q | Goal |"), "Q  Goal");
        assert_eq!(line_text("|---|---|"), "");
    }

    #[test]
    fn plain_text() {
        let body = "# Title\n\n- [ ] a\n- [x] b\n- c\n  - d\n1. e\n\n**bold** [site](https://k.org) ![pic](x.png)\n\n```\ncode\n```\n";
        let out = to_text(body);
        assert!(out.contains("Title\n"));
        assert!(out.contains("\u{2610} a\n\u{2611} b\n\u{2022} c\n  \u{2022} d\n1. e\n"));
        assert!(out.contains("bold site (https://k.org) [pic]"));
        assert!(out.contains("    code"));
        assert_eq!(to_text("# Title\n\n- [x] done\n"), "Title\n\n\u{2611} done\n");
    }

    #[test]
    fn names() {
        assert_eq!(file_name("a/b: c?"), "a b c");
        assert_eq!(file_name("..hidden"), "hidden");
        assert_eq!(file_name(""), "New Note");
        assert!(file_name(&"word ".repeat(40)).chars().count() <= TITLE_MAX);
        assert_eq!(safe_attachment_name("/x/Ünïcode photo (1).JPG"), "Unicode-photo-1.jpg");
        assert_eq!(fold("CAFÉ Ünïcode"), "cafe unicode");
    }

    #[test]
    fn links() {
        let out = replace_links("a ![p](x.png) [t](u \"title\") [no] b", &|bang, l, c| format!("<{}|{}|{}>", bang, l, link_target(c)));
        assert_eq!(out, "a <true|p|x.png> <false|t|u> [no] b");
    }
}
