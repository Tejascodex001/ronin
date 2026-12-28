//! Small helpers for words and patterns. Every pattern ignores case, is built once and then kept.
use fancy_regex::{Regex, RegexBuilder};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The built pattern. A pattern written wrong is a mistake of ours, so it stops the program in the tests.
pub fn re(p: &str) -> Arc<Regex> {
    static KEPT: OnceLock<Mutex<HashMap<String, Arc<Regex>>>> = OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    if let Some(r) = kept.lock().unwrap().get(p) {
        return r.clone();
    }
    let r = RegexBuilder::new(p).case_insensitive(true).backtrack_limit(5_000_000).build().unwrap_or_else(|e| panic!("pattern {p}: {e}"));
    let r = Arc::new(r);
    let mut k = kept.lock().unwrap();
    if k.len() > 1500 {
        k.clear();
    }
    k.insert(p.to_string(), r.clone());
    r
}

/// The parts of the first match, empty where a part took no part in it.
pub fn groups(t: &str, p: &str) -> Option<Vec<String>> {
    let c = re(p).captures(t).ok()??;
    Some((0..c.len()).map(|i| c.get(i).map_or(String::new(), |m| m.as_str().to_string())).collect())
}
pub fn has(t: &str, p: &str) -> bool {
    re(p).is_match(t).unwrap_or(false)
}
/// For the wall: text that takes too long to look through counts as a hit.
pub fn trips(t: &str, p: &str) -> bool {
    re(p).is_match(t).unwrap_or(true)
}
/// The first part of every match.
pub fn every(t: &str, p: &str) -> Vec<String> {
    re(p).captures_iter(t).flatten().filter_map(|c| c.get(1).map(|m| m.as_str().to_string())).collect()
}
/// Text that takes too long to look through stays as it is. `replace_all` would bring the program down there.
pub fn swap(t: &str, p: &str, with: &str) -> String {
    re(p).try_replacen(t, 0, with).map_or_else(|_| t.to_string(), |s| s.into_owned())
}
pub fn safe(s: &str) -> String {
    fancy_regex::escape(s).into_owned()
}
/// The first `n` letters.
pub fn first(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}
/// The last `n` bytes, begun at a whole letter.
pub fn last(s: &str, n: usize) -> &str {
    if s.len() <= n {
        return s;
    }
    let mut i = s.len() - n;
    while !s.is_char_boundary(i) {
        i += 1;
    }
    &s[i..]
}
pub fn letters(s: &str) -> usize {
    s.chars().count()
}
/// Words and numbers, in small letters.
pub fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// What the brain gave a tool.
#[derive(Clone, Debug)]
pub struct Args(pub Value);
impl Args {
    pub fn body(&self, k: &str) -> String {
        match self.0.get(k) {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
        }
    }
    pub fn text(&self, k: &str) -> String {
        self.body(k).trim().to_string()
    }
    pub fn int(&self, k: &str) -> Option<i64> {
        let v = self.0.get(k)?;
        v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str()?.trim().parse::<f64>().ok().map(|f| f as i64))
    }
    pub fn yes(&self, k: &str) -> bool {
        match self.0.get(k) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => matches!(s.trim().to_lowercase().as_str(), "true" | "yes" | "1"),
            Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
            _ => false,
        }
    }
    /// A list, also when the brain sent it as text.
    pub fn list(&self, k: &str) -> Vec<Value> {
        match self.0.get(k) {
            Some(Value::Array(a)) => a.clone(),
            Some(Value::String(s)) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Array(a)) => a,
                _ if s.trim().is_empty() => vec![],
                _ => vec![Value::String(s.clone())],
            },
            Some(Value::Null) | None => vec![],
            Some(v) => vec![v.clone()],
        }
    }
}
#[test]
fn too_much_to_look_through_is_no_crash() {
    // As in outside.rs: a command full of open "<<EOF" is more than this pattern may take.
    let t = "<<EOF\n".repeat(3000);
    assert_eq!(swap(&t, r#"<<-?\s*(['"]?)(\w+)\1[\s\S]*?\n\s*\2\b"#, " ").len(), t.len());
    assert_eq!(swap("a-b-c", "-", "+"), "a+b+c");
}
/// Readers put a space between any two signs. In Chinese and Japanese there is none.
pub fn joined(t: &str) -> String {
    let wide = |c: Option<&char>| c.is_some_and(|c| matches!(*c as u32, 0x3000..=0x30ff | 0x3400..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef));
    let l: Vec<char> = t.trim().chars().collect();
    l.iter().enumerate().filter(|(k, c)| **c != ' ' || !(wide(l.get(k.wrapping_sub(1))) && wide(l.get(k + 1)))).map(|x| x.1).collect()
}
#[test]
fn chinese_has_no_gaps() {
    assert_eq!(joined(" 会 议 室 2 号 "), "会议室 2 号");
    assert_eq!(joined("Total due 5"), "Total due 5");
}
