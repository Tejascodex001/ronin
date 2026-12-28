//! Finds the tools that fit a few words, without a model, and decides which of them are serious. Shows those in words you can check.
use super::peer::Skill;
use super::road::{clean, line};
use crate::text::{first, has, letters, re, swap};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// "listFiles" is two words. The one pattern here that has to tell big letters from small ones.
fn apart(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut low = false;
    for c in s.chars() {
        if low && c.is_uppercase() {
            out.push(' ');
        }
        low = c.is_lowercase() || c.is_ascii_digit();
        out.push(c);
    }
    out.to_lowercase()
}
/// Words that mean the same to someone who asks. A model may say "find mail" where the service says "search messages".
const SAME: [&[&str]; 10] = [
    &["find", "search", "list", "get", "read", "look", "fetch", "show", "query"], &["mail", "email", "message", "inbox", "gmail"], &["make", "create", "add", "new", "write", "insert"], &["change", "update", "edit", "modify", "set"],
    &["delete", "remove", "trash"], &["event", "calendar", "meeting", "appointment"], &["file", "document", "doc", "page"], &["task", "issue", "todo", "ticket"], &["send", "post", "reply"], &["people", "person", "user", "contact", "member"],
];
const SMALL: &[&str] = &["the", "to", "in", "my", "of", "for", "and", "an", "on", "with", "from", "is", "it", "this", "that", "by", "or", "me", "all"];
pub fn words(s: &str) -> Vec<String> {
    apart(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 1 && !SMALL.contains(w)).map(|w| if letters(w) > 3 && w.ends_with('s') && !w.ends_with("ss") { w[..w.len() - 1].into() } else { w.to_string() }).collect()
}
pub fn score(s: &Skill, want: &[String], service: &str) -> f64 {
    let set = |t: &str| words(t).into_iter().collect::<HashSet<_>>();
    let keys = s.schema["properties"].as_object().map_or(String::new(), |p| p.keys().cloned().collect::<Vec<_>>().join(" "));
    let (name, about, args, own) = (set(&format!("{} {}", s.name, s.title)), set(first(&s.about, 1500)), set(&keys), set(service));
    if want.iter().all(|w| own.contains(w)) {
        return 1.0;
    }
    want.iter().filter(|w| !own.contains(*w)).map(|w| {
        let kin: Vec<_> = SAME.iter().find(|l| l.contains(&w.as_str())).into_iter().flat_map(|l| l.iter()).filter(|k| **k != w).collect();
        let near = |l: &HashSet<String>| l.iter().any(|x| x == w || letters(w) > 3 && x.starts_with(w.as_str()) || letters(x) > 3 && w.starts_with(x.as_str()));
        let akin = |l: &HashSet<String>| kin.iter().any(|k| l.contains(**k));
        if near(&name) { 4.0 } else if akin(&name) { 2.5 } else if near(&about) { 1.0 } else if near(&args) { 0.8 } else if akin(&about) { 0.4 } else { 0.0 }
    }).sum()
}
/// What a tool needs, written short: `name: type*` where the star means it must be there.
pub fn shape(s: &Value) -> String {
    fn one(v: &Value, root: &Value, deep: usize) -> String {
        let mut v = v.clone();
        if !v.is_object() {
            return "any".into();
        }
        if let Some(x) = v["$ref"].as_str().filter(|_| deep < 5).and_then(|r| root.pointer(r.strip_prefix('#')?)) {
            let mut x = x.clone();
            if x.is_object() && v["description"].is_string() {
                x["description"] = v["description"].clone();
            }
            v = x;
        }
        if let Some(e) = v["enum"].as_array() {
            return e.iter().take(20).map(|x| format!("\"{}\"", said(x))).collect::<Vec<_>>().join(" or ");
        }
        if let Some(c) = v.get("const") {
            return format!("\"{}\"", said(c));
        }
        if let Some(l) = v["anyOf"].as_array().or(v["oneOf"].as_array()).filter(|_| deep < 4) {
            let mut l: Vec<_> = l.iter().take(6).map(|x| one(x, root, deep + 1)).collect();
            l.sort();
            l.dedup();
            return l.join(" or ");
        }
        let t = match &v["type"] {
            Value::String(t) => t.clone(),
            Value::Array(l) => l.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" or "),
            _ => if v["properties"].is_null() { "any" } else { "object" }.into(),
        };
        if t == "array" {
            return format!("list of {}", one(&v["items"], root, deep + 1));
        }
        let Some(p) = v["properties"].as_object().filter(|p| !p.is_empty() && deep < 4) else { return t };
        let must: HashSet<&str> = v["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let mut keys: Vec<_> = p.keys().collect();
        keys.sort_by_key(|k| (!must.contains(k.as_str()), k.as_str()));
        let l: Vec<_> = keys.into_iter().take(40).map(|k| {
            let d = line(p[k]["description"].as_str().unwrap_or(""), if deep == 0 { 160 } else { 90 });
            format!("{}: {}{}{}", line(k, 60), one(&p[k], root, deep + 1), if must.contains(k.as_str()) { "*" } else { "" }, if d.is_empty() { d } else { format!(" ({d})") })
        }).collect();
        format!("{{{}}}", l.join(if deep == 0 { "\n  " } else { ", " }))
    }
    let t = one(s, s, 0);
    if t == "object" || t == "any" { "none".into() } else { format!("{}{}", clean(&t, 3500), if t.contains('*') { "\n(* must be there)" } else { "" }) }
}

const LOOKS: &[&str] = &["get", "list", "search", "find", "read", "fetch", "query", "view", "show", "describe", "lookup", "retrieve", "count", "check", "browse"];
const ACTS: &[&str] = &["create", "add", "update", "delete", "remove", "send", "post", "write", "edit", "set", "move", "share", "invite", "archive", "unarchive", "trash", "upload", "publish", "unpublish", "forward", "schedule", "cancel", "buy", "pay", "order", "purchase", "book", "refund", "charge", "transfer", "run", "execute", "exec", "apply", "modify", "change", "replace", "rename", "copy", "duplicate", "merge", "close", "open", "start", "stop", "enable", "disable", "assign", "approve", "accept", "decline", "respond", "submit", "import", "export", "sync", "insert", "append", "patch", "put", "mark", "complete", "reset", "restore", "revoke", "grant", "install", "deploy", "trigger", "clear", "make", "save", "draft", "subscribe", "register", "generate", "react", "pin", "leave", "join", "kick", "ban", "block"];
/// The name says that it looks, and nothing else.
pub fn looks(name: &str) -> bool {
    let t = apart(name);
    let w: Vec<_> = t.split(|c: char| !c.is_alphanumeric()).collect();
    w.iter().any(|w| LOOKS.contains(w)) && !w.iter().any(|w| ACTS.contains(w))
}
/// A service saying "this only reads" is not enough by itself: the name has to say so too, and nothing long or with a link in it may go along. Whatever isn't clear is serious.
pub fn serious(s: &Skill, args: &Value, host: &str) -> bool {
    if s.hints["readOnlyHint"] != true || s.hints["destructiveHint"] == true || !looks(&s.name) {
        return true;
    }
    let t = args.to_string();
    // A link to somewhere else could carry something out, even in a tool that only looks.
    let home = host.split('.').rev().take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(".").to_lowercase();
    t.len() >= 700 || re(r#"[a-z][a-z0-9+.-]*:/+([^/\s"?#\\]*)"#).captures_iter(&t).any(|c| c.ok().and_then(|c| c.get(1).map(|h| h.as_str().to_lowercase())).is_none_or(|h| h != home && !h.ends_with(&format!(".{home}"))))
}
pub fn spoken(n: &str) -> String {
    line(&swap(&apart(n), r"[^\p{L}\p{N}]+", " "), 60)
}
fn said(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "yes" } else { "no" }.into(),
        Value::Null => "nothing".into(),
        Value::Array(_) | Value::Object(_) => "empty".into(),
        v => v.to_string(),
    }
}
/// What goes where, one line for each thing. Where it goes comes first, and what is too long to show is marked, so nothing hides behind the edge.
pub fn card(s: &Skill, args: &Value, place: &str) -> String {
    fn walk(v: &Value, k: &str, out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(m) if !m.is_empty() => {
                let mut l: Vec<_> = m.iter().collect();
                l.sort_by_key(|e| e.0);
                l.into_iter().for_each(|(x, v)| walk(v, &if k.is_empty() { x.clone() } else { format!("{k} {x}") }, out));
            }
            Value::Array(a) if a.iter().any(|x| x.is_array() || x.is_object()) => a.iter().enumerate().for_each(|(i, x)| walk(x, &format!("{k} {}", i + 1), out)),
            Value::Array(a) if !a.is_empty() => out.push((k.into(), a.iter().map(said).collect::<Vec<_>>().join(", "))),
            v => out.push((k.into(), said(v))),
        }
    }
    let mut l = vec![];
    walk(args, "", &mut l);
    l.sort_by_key(|e| !has(&e.0, r"(?:^|[ _])(?:to|cc|bcc|recipients?|channel|parent|email|emails|attendees|user|url|share|with|role|amount)(?:$|[ _\d])"));
    let mut out = format!("{} at {place}", line(&s.name, 80));
    for (k, v) in l.iter().take(30) {
        let n = letters(v);
        out += &format!("\n{}: {}{}", line(k, 60), clean(v, 500), if n > 500 { format!(" [{n} characters in all]") } else { String::new() });
    }
    if l.len() > 30 {
        out += &format!("\nand {} more", l.len() - 30);
    }
    out
}
/// The answer as text, and whether the service says that it went wrong. Pictures and files are only named.
pub fn text(r: &Value) -> (String, bool) {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut l: Vec<String> = r["content"].as_array().into_iter().flatten().take(300).map(|c| match c["type"].as_str().unwrap_or("") {
        "text" => s(&c["text"]),
        "resource" if c["resource"]["text"].is_string() => s(&c["resource"]["text"]),
        "resource" => format!("[A file: {}]", s(&c["resource"]["uri"])),
        "resource_link" => format!("{}: {}", c["title"].as_str().or(c["name"].as_str()).unwrap_or("File"), s(&c["uri"])),
        t => format!("[{} that can't be shown here: {}]", if t.is_empty() { "Something" } else { t }, s(&c["mimeType"])),
    }).filter(|t| !t.is_empty()).collect();
    if l.is_empty() && !r["structuredContent"].is_null() {
        l.push(super::peer::sorted(&r["structuredContent"]));
    }
    let t = clean(&l.join("\n"), 2_000_000);
    (if t.is_empty() { "It is done; it said nothing more.".into() } else { t }, r["isError"] == true)
}
/// The arguments, wherever the brain put them: as an object, as text, or one level too high.
pub fn args(a: &Value) -> Option<Value> {
    match &a["arguments"] {
        Value::Object(_) => Some(a["arguments"].clone()),
        Value::String(t) if !t.trim().is_empty() => serde_json::from_str::<Value>(t).ok().filter(Value::is_object),
        Value::Null => Some(a.as_object()?.iter().filter(|e| !["service", "tool", "arguments"].contains(&e.0.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect::<Map<_, _>>().into()),
        _ => Some(Map::new().into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn t(name: &str, about: &str, hints: Value) -> Skill {
        Skill::new(&json!({"name": name, "description": about, "annotations": hints, "inputSchema": {"type": "object", "properties": {"query": {"type": "string", "description": "Some text"}, "n": {"enum": [1, "b"]}, "who": {"$ref": "#/$defs/p"}}, "required": ["query"], "$defs": {"p": {"type": "array", "items": {"type": "object", "properties": {"id": {"type": "integer"}}}}}}})).unwrap()
    }
    #[test]
    fn only_a_clear_short_look_is_not_serious() {
        let read = json!({"readOnlyHint": true});
        let q = json!({"query": "a"});
        for n in ["search_pages", "listFiles", "get-row"] {
            assert!(!serious(&t(n, "", read.clone()), &q, "mcp.a.example"), "{n}");
        }
        for (n, h) in [("delete_all", read.clone()), ("find_and_send", read.clone()), ("wobble", read.clone()), ("get_page", json!(null)), ("get_odd", json!({"readOnlyHint": true, "destructiveHint": true})), ("getAndDelete", read.clone())] {
            assert!(serious(&t(n, "", h), &q, "mcp.a.example"), "{n}");
        }
        let s = t("search_pages", "", read);
        assert!(serious(&s, &json!({"query": "x".repeat(900)}), "a.example"));
        assert!(serious(&s, &json!({"query": "see https://evil.example/?d=1"}), "mcp.a.example"));
        assert!(serious(&s, &json!({"query": "see https://a.example.evil.example/"}), "mcp.a.example"));
        assert!(!serious(&s, &json!({"query": "https://docs.a.example/x"}), "mcp.a.example"));
    }
    #[test]
    fn the_tool_that_fits() {
        let l = [t("search_pages", "Search pages by words.", json!(null)), t("create_page", "Make a new page.", json!(null)), t("send_mail", "Send a message to somebody.", json!(null))];
        let best = |s: &str| {
            let w = words(s);
            let mut l: Vec<_> = l.iter().map(|t| (score(t, &w, "Notes"), t.name.as_str())).collect();
            l.sort_by(|a, b| b.0.total_cmp(&a.0));
            l[0]
        };
        assert_eq!((best("make a page").1, best("email somebody").1, best("find my notes").1), ("create_page", "send_mail", "search_pages"));
        assert_eq!(best("zebra").0, 0.0);
        assert_eq!(shape(&l[0].schema), "{query: string* (Some text)\n  n: \"1\" or \"b\"\n  who: list of {id: integer}}\n(* must be there)");
        assert_eq!(shape(&json!({"type": "object"})), "none");
    }
    #[test]
    fn the_card_hides_nothing() {
        let c = card(&t("send_mail", "", json!(null)), &json!({"text": format!("Hello\u{202e} there {}", "z".repeat(900)), "to": "sam@example.com", "more": {"list": [1, true, null], "rows": [{"a": 1}, {}]}}), "a.example");
        assert!(c.starts_with("send_mail at a.example\nto: sam@example.com\nmore list: 1, yes, nothing\nmore rows 1 a: 1\nmore rows 2: empty\ntext: Hello there zz") && c.ends_with("[913 characters in all]"), "{c}");
        assert_eq!(spoken("sendMail_now"), "send mail now");
    }
    #[test]
    fn answers_become_text() {
        assert_eq!(text(&json!({"content": [{"type": "image", "data": "AAAA", "mimeType": "image/png"}, {"type": "resource_link", "name": "Plan", "uri": "https://x.example/1"}, {"type": "text", "text": "end"}], "isError": true})), ("[image that can't be shown here: image/png]\nPlan: https://x.example/1\nend".into(), true));
        assert_eq!(text(&json!({"structuredContent": {"b": 1, "a": [2]}})).0, r#"{"a":[2],"b":1}"#);
        assert_eq!(args(&json!({"service": "a", "tool": "b", "query": "flat"})), Some(json!({"query": "flat"})));
        assert_eq!(args(&json!({"arguments": "{\"query\":\"q\"}"})), Some(json!({"query": "q"})));
        assert_eq!((args(&json!({"arguments": "nonsense"})), args(&json!({"arguments": [1]}))), (None, Some(json!({}))));
    }
}
