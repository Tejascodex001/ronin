//! Mends what a model wrote nearly right, and finds tool calls it wrote as plain text. Only for answers that arrived whole:
//! half a command that is made to look complete could do something else than was meant.
use crate::text::{groups, has, re, swap};
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Call {
    pub id: String,
    pub name: String,
    /// Valid JSON, once mended.
    pub args: String,
    /// What some servers want back with the call, untouched.
    pub extra: Option<Value>,
}
fn object(s: &str) -> bool {
    matches!(serde_json::from_str::<Value>(s), Ok(Value::Object(_)))
}
/// Arguments as valid JSON, or none when they can't be saved.
pub fn json(s: &str) -> Option<String> {
    let s = s.trim();
    if object(s) {
        return Some(s.to_string());
    }
    // The whole set written as one text.
    if let Ok(Value::String(t)) = serde_json::from_str(s) {
        return object(&t).then_some(t);
    }
    let (mut out, mut open, mut text, mut skip, mut comma) = (String::new(), vec![], false, false, None::<usize>);
    for c in s.chars() {
        if text {
            if skip {
                skip = false;
                out.push(c);
                continue;
            }
            match c {
                '\\' => {
                    skip = true;
                    out.push(c)
                }
                '"' => {
                    text = false;
                    out.push(c)
                }
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c => out.push(c),
            }
            continue;
        }
        if c == '}' || c == ']' {
            if open.pop() != Some(if c == '}' { '{' } else { '[' }) {
                return None;
            }
            if let Some(k) = comma.take() {
                out.remove(k);
            }
        } else if !c.is_whitespace() {
            comma = (c == ',').then_some(out.len());
        }
        if c == '{' || c == '[' {
            open.push(c);
        }
        text = c == '"';
        out.push(c);
    }
    // A text that never ended was cut off somewhere, and nobody knows what is missing. The same goes for a comma with nothing after it.
    if text || comma.is_some() || open.len() > 2 {
        return None;
    }
    out.extend(open.iter().rev().map(|c| if *c == '{' { '}' } else { ']' }));
    object(&out).then_some(out)
}
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let now = (before + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            before = std::mem::replace(&mut row[j + 1], now);
        }
    }
    row[b.len()]
}
/// The real name behind "functions.Read-File" or "read_fil". What fits no tool, or two of them, stays as it is.
pub fn name(raw: &str, real: &[&str]) -> String {
    if real.contains(&raw) {
        return raw.to_string();
    }
    let n = swap(raw.trim(), r"^(?:functions?|tools?|ronin|mcp__ronin_?)[._:/]+", "");
    let n = swap(&n, r":\d+$", "");
    let n = swap(&n, r"(?-i)([a-z])([A-Z])", "${1}_$2").to_lowercase();
    let n = swap(&n, r"[^a-z0-9]+", "_");
    if real.contains(&n.as_str()) {
        return n;
    }
    if n.len() > 4 {
        let near: Vec<&&str> = real.iter().filter(|r| distance(r, &n) <= if n.len() > 9 { 2 } else { 1 }).collect();
        if near.len() == 1 {
            return near[0].to_string();
        }
    }
    raw.to_string()
}

// Calls written as text.
pub const MARKS: [&str; 5] = ["<｜DSML｜", "<|DSML|", "<｜｜DSML｜｜", "<tool_call>", "<function_calls>"];
#[derive(Debug, PartialEq)]
pub enum Found {
    Prose,
    Calls(Vec<Call>),
    Garbled,
}
fn all(p: &str, s: &str) -> Vec<Vec<String>> {
    re(p).captures_iter(s).flatten().map(|c| (0..c.len()).map(|i| c.get(i).map_or(String::new(), |m| m.as_str().to_string())).collect()).collect()
}
/// What `s` holds, starting at one of the marks. `kind` says of which type an argument of a tool is.
pub fn markup(s: &str, real: &[&str], kind: &dyn Fn(&str, &str) -> Option<String>) -> Found {
    let t = swap(s, r"[｜|]{1,2}DSML[｜|]{1,2}", "").trim().to_string();
    if t == s.trim() && !has(&t, r"^<tool_call>\s*(?:\{|<function=|[\w.-]+\s*<arg_key>)|^<function_calls>\s*<invoke\b") {
        return Found::Prose;
    }
    let mut calls: Vec<Call> = vec![];
    let mut rest = t.clone();
    let mut add = |n: &str, args: Option<String>| -> bool {
        let n = name(n, real);
        match args.and_then(|a| json(&a)) {
            Some(j) if real.contains(&n.as_str()) => {
                calls.push(Call { id: format!("text_{}", calls.len()), name: n, args: j, extra: None });
                true
            }
            _ => false,
        }
    };
    // Text stays text, everything else must be a value.
    let pack = |tool: &str, l: Vec<(String, String, String)>| -> Option<String> {
        let n = name(tool, real);
        let mut o = Map::new();
        for (k, how, v) in l {
            if how == "true" || how.is_empty() && kind(&n, &k).as_deref().unwrap_or("string") == "string" {
                o.insert(k, Value::String(v));
            } else if let Ok(x) = serde_json::from_str::<Value>(v.trim()) {
                o.insert(k, x);
            } else if how.is_empty() {
                o.insert(k, Value::String(v));
            } else {
                return None;
            }
        }
        Some(Value::Object(o).to_string())
    };
    for m in all(r#"<invoke\s+name="([^"]+)"\s*>([\s\S]*?)</invoke>"#, &t) {
        let l = all(r#"<parameter\s+name="([^"]+)"(?:\s+string="(true|false)")?\s*>([\s\S]*?)</parameter>"#, &m[2]).into_iter().map(|p| (p[1].clone(), p[2].clone(), p[3].clone())).collect();
        if !add(&m[1], pack(&m[1], l)) {
            return Found::Garbled;
        }
        rest = rest.replace(&m[0], "");
    }
    for m in all(r"<tool_call>([\s\S]*?)(?:</tool_call>|$)", &t) {
        let b = m[1].trim();
        let mut ok = false;
        if b.starts_with('{') {
            if let Some(a) = json(b).and_then(|j| serde_json::from_str::<Value>(&j).ok()) {
                let v = a.get("arguments").or(a.get("parameters")).cloned().unwrap_or(Value::Object(Map::new()));
                ok = add(a["name"].as_str().unwrap_or(""), Some(v.as_str().map_or(v.to_string(), String::from)));
            }
        } else if let Some(f) = groups(b, r"^<function=([^>]+)>([\s\S]*)</function>$") {
            let l = all(r"<parameter=([^>]+)>\n?([\s\S]*?)\n?</parameter>", &f[2]).into_iter().map(|p| (p[1].clone(), String::new(), p[2].clone())).collect();
            ok = add(&f[1], pack(&f[1], l));
        } else if m[0].ends_with("</tool_call>") {
            if let Some(f) = groups(b, r"^([\w.-]+)\s*(<arg_key>[\s\S]*)$") {
                let l = all(r"<arg_key>([\s\S]*?)</arg_key>\s*<arg_value>([\s\S]*?)</arg_value>", &f[2]).into_iter().map(|p| (p[1].trim().to_string(), String::new(), p[2].clone())).collect();
                ok = add(&f[1], pack(&f[1], l));
            }
        }
        if !ok {
            return Found::Garbled;
        }
        rest = rest.replace(&m[0], "");
    }
    rest = swap(&rest, r"</?(?:function_calls|tool_calls|tool_call)>", "");
    // A call is the last thing a model says. With words after it, it was more likely a quote.
    if calls.is_empty() || !rest.trim().is_empty() {
        Found::Garbled
    } else {
        Found::Calls(calls)
    }
}

/// Sits between the server and your eyes: lets words through, and holds back thoughts and anything that may be a tool call written as text.
#[derive(Default)]
pub struct Sieve {
    pub held: String,
    pub said: String,
    pub thoughts: String,
    wait: String,
    thinking: bool,
    holding: bool,
}
impl Sieve {
    /// The words that may be shown now.
    pub fn add(&mut self, s: &str) -> String {
        if self.holding {
            self.held += s;
            return String::new();
        }
        self.wait += s;
        let mut out = String::new();
        while !self.wait.is_empty() {
            if self.thinking {
                if let Some(e) = self.wait.find("</think>") {
                    self.thoughts += &self.wait[..e];
                    self.wait = self.wait[e + 8..].to_string();
                    self.thinking = false;
                    continue;
                }
                let k = self.wait.len() - self.tail(&["</think>"]);
                self.thoughts += &self.wait[..k];
                self.wait = self.wait[k..].to_string();
                break;
            }
            let first = self.said.trim().is_empty() && out.trim().is_empty();
            if first && self.wait.trim_start().starts_with("<think>") {
                self.wait = self.wait.trim_start()[7..].to_string();
                self.thinking = true;
                continue;
            }
            if let Some(m) = MARKS.iter().filter_map(|m| self.wait.find(m)).min() {
                let before = format!("{}{out}{}", self.said, &self.wait[..m]);
                // Between backticks it is an example somebody asked for.
                if before.ends_with('`') || before.matches("```").count() % 2 == 1 {
                    out += &self.wait[..m + 1];
                    self.wait = self.wait[m + 1..].to_string();
                    continue;
                }
                out += &self.wait[..m];
                self.held = self.wait[m..].to_string();
                self.wait.clear();
                self.holding = true;
                break;
            }
            let mut l = MARKS.to_vec();
            if first {
                l.push("<think>");
            }
            let k = self.wait.len() - self.tail(&l);
            out += &self.wait[..k];
            self.wait = self.wait[k..].to_string();
            break;
        }
        self.said += &out;
        out
    }
    /// The answer is over: what was only waiting for its next letter is let through.
    pub fn end(&mut self) -> String {
        let w = std::mem::take(&mut self.wait);
        if self.thinking {
            self.thoughts += &w;
            return String::new();
        }
        self.said += &w;
        w
    }
    /// It was no call after all.
    pub fn release(&mut self) -> String {
        let h = std::mem::take(&mut self.held);
        self.holding = false;
        self.said += &h;
        h
    }
    /// How many bytes at the end could be the start of one of these.
    fn tail(&self, l: &[&str]) -> usize {
        l.iter().map(|m| (1..m.len()).rev().find(|n| m.is_char_boundary(*n) && self.wait.ends_with(&m[..*n])).unwrap_or(0)).max().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const REAL: [&str; 3] = ["read_file", "write_file", "open_url"];
    #[test]
    fn mends() {
        assert_eq!(json(r#"{"a":1,}"#).unwrap(), r#"{"a":1}"#);
        assert_eq!(json(r#"{"a":[1,2"#).unwrap(), r#"{"a":[1,2]}"#);
        assert_eq!(json("{\"a\":\"x\ny\"}").unwrap(), r#"{"a":"x\ny"}"#);
        assert_eq!(json(r#""{\"a\":1}""#).unwrap(), r#"{"a":1}"#);
        for s in [r#"{"a":"rm -rf"#, r#"{"a":1,"#, "[1]", "", r#"{"a":1]"#] {
            assert!(json(s).is_none(), "{s}");
        }
    }
    #[test]
    fn names() {
        for n in ["functions.Read-File", "readFile", "read_fil", "read_file:0"] {
            assert_eq!(name(n, &REAL), "read_file", "{n}");
        }
        assert_eq!(name("fly", &REAL), "fly");
    }
    #[test]
    fn written_calls() {
        let k = |_: &str, k: &str| Some(if k == "n" { "integer" } else { "string" }.to_string());
        for s in ["<tool_call>{\"name\":\"read_file\",\"arguments\":{\"path\":\"a\"}}</tool_call>", "<tool_call><function=read_file>\n<parameter=path>\na\n</parameter>\n</function></tool_call>", "<tool_call>read_file <arg_key>path</arg_key><arg_value>a</arg_value></tool_call>", "<｜DSML｜function_calls><｜DSML｜invoke name=\"read_file\"><｜DSML｜parameter name=\"path\" string=\"true\">a</｜DSML｜parameter></｜DSML｜invoke></｜DSML｜function_calls>"] {
            match markup(s, &REAL, &k) {
                Found::Calls(c) => assert_eq!((c[0].name.as_str(), c[0].args.as_str()), ("read_file", r#"{"path":"a"}"#), "{s}"),
                f => panic!("{s}: {f:?}"),
            }
        }
        assert_eq!(markup("<tool_call> is the tag", &REAL, &k), Found::Prose);
        assert_eq!(markup("<tool_call>{\"name\":\"nope\"}</tool_call>", &REAL, &k), Found::Garbled);
    }
    #[test]
    fn sieve() {
        let mut s = Sieve::default();
        let out: String = ["<thi", "nk>secret</th", "ink>Hello <", "b> and <tool", "_call>{\"a\""].iter().map(|p| s.add(p)).collect();
        assert_eq!((out.as_str(), s.thoughts.as_str(), s.held.as_str()), ("Hello <b> and ", "secret", "<tool_call>{\"a\""));
        let mut s = Sieve::default();
        assert_eq!(s.add("Write `<tool_call>` there") + &s.end(), "Write `<tool_call>` there");
    }
}
