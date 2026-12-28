//! What a server turned out to be like. Learned from its own answers and kept, so each surprise costs one try only once.
use crate::address::{place, Place};
use crate::config::Mind;
use crate::text::{groups, has};
use serde_json::{json, Map, Value};
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub struct Quirks {
    pub limit: String,
    pub words: Option<u32>,
    pub heat: bool,
    pub think: bool,
    /// How hard to think: "ask" sends it, "omit" leaves it out, "none" is what some need to use tools at all.
    pub effort: String,
    /// The field in which it takes back its own thoughts; empty when it has no use for them, none when nobody asked yet.
    pub why: Option<String>,
    pub eyes: Option<bool>,
    pub tools: Option<bool>,
}
impl Default for Quirks {
    fn default() -> Self {
        Quirks { limit: "max_tokens".into(), words: None, heat: true, think: true, effort: "ask".into(), why: None, eyes: None, tools: None }
    }
}
impl Quirks {
    fn from(v: &Value) -> Quirks {
        let d = Quirks::default();
        let s = |k: &str, d: String| v[k].as_str().map_or(d, String::from);
        Quirks { limit: s("limit", d.limit), words: v["words"].as_u64().map(|n| n as u32), heat: v["heat"] != false, think: v["think"] != false, effort: s("effort", d.effort), why: v["why"].as_str().map(String::from), eyes: v["eyes"].as_bool(), tools: v["tools"].as_bool() }
    }
    fn json(&self) -> Value {
        json!({"limit": self.limit, "words": self.words, "heat": self.heat, "think": self.think, "effort": self.effort, "why": self.why, "eyes": self.eyes, "tools": self.tools})
    }
    /// Reads a refusal and changes what caused it. False when it says nothing I know. `sent` is how many words were asked for.
    pub fn learn(&mut self, t: &str, sent: u32) -> bool {
        let (was, l) = (self.clone(), t.to_lowercase());
        if l.contains("max_completion_tokens") && self.limit == "max_tokens" && has(&l, "unsupported|not supported|instead|use '?max_completion") {
            self.limit = "max_completion_tokens".into();
        } else if l.contains("effort") {
            self.effort = if self.effort == "ask" { "omit" } else { "none" }.into();
        } else if has(&l, "thinking|adaptive|anthropic-beta") {
            if self.think {
                self.think = false
            } else {
                self.effort = "omit".into()
            }
        } else if has(&l, "reasoning_content|\\breasoning\\b") {
            let wants = self.why.as_deref().unwrap_or("").is_empty() && has(&l, "must|missing|required");
            self.why = Some(if wants { "reasoning_content" } else { "" }.into());
        } else if l.contains("temperature") {
            self.heat = false;
        } else if has(&l, "max_(?:completion_)?tokens|max_output_tokens|completion tokens|context length|context window|context size|context_length") {
            let most = groups(&l, "(?:at most|less than or equal to|<=|maximum (?:value )?(?:for .{0,40} )?is|up to|\\bto) ?`?([0-9][0-9,]{2,})(?! ?(?:tokens? )?(?:context|in the))").and_then(|g| g[1].replace(',', "").parse::<u32>().ok());
            let next = most.filter(|m| *m < sent).unwrap_or(sent / 2);
            if next >= 1000 {
                self.words = Some(next);
            }
        }
        *self != was
    }
}
/// All of them, kept in brains.json. `off` in the tests: neither read nor written.
pub struct Book {
    all: Mutex<Option<Map<String, Value>>>,
    pub off: bool,
}
impl Book {
    pub fn new(off: bool) -> Book {
        Book { all: Mutex::new(None), off }
    }
    fn file() -> std::path::PathBuf {
        crate::config::dir().join("brains.json")
    }
    fn key(m: &Mind) -> String {
        format!("{}|{}|{}", m.kind, m.url, m.model)
    }
    fn with<T>(&self, f: impl FnOnce(&mut Map<String, Value>) -> T) -> T {
        let mut a = self.all.lock().unwrap();
        f(a.get_or_insert_with(|| if self.off { None } else { std::fs::read(Self::file()).ok().and_then(|d| serde_json::from_slice(&d).ok()) }.unwrap_or_default()))
    }
    pub fn of(&self, m: &Mind) -> Quirks {
        if let Some(q) = self.with(|a| a.get(&Self::key(m)).map(Quirks::from)) {
            return q;
        }
        let mut q = Quirks::default();
        if crate::address::host(&m.url) == "api.openai.com" {
            q.limit = "max_completion_tokens".into();
        }
        // DeepSeek reads its thoughts back while a job is going on. Measured, so there is no need to try it out.
        if m.model.to_lowercase().contains("deepseek") && m.kind != "anthropic" {
            q.why = Some("reasoning_content".into());
        }
        q.heat = mine(m);
        q
    }
    pub fn set(&self, m: &Mind, q: &Quirks) {
        if self.of(m) == *q {
            return;
        }
        self.with(|a| {
            a.insert(Self::key(m), q.json());
            if !self.off {
                let _ = std::fs::create_dir_all(crate::config::dir());
                let _ = std::fs::write(Self::file(), Value::Object(a.clone()).to_string());
            }
        })
    }
}
/// Runs on something of yours, so nothing you say reaches a company. Ollama's cloud models only look local.
pub fn mine(m: &Mind) -> bool {
    m.kind != "anthropic" && !has(&m.model, "[:-]cloud$") && place(&m.url).is_some_and(|p| p != Place::Outside)
}
/// The same for what he tells you: you may know better than the address.
pub fn yours(m: &Mind) -> bool {
    m.own.unwrap_or_else(|| mine(m))
}
/// It thinks on this very computer, so every word it has to read costs time here.
pub fn here(m: &Mind) -> bool {
    mine(m) && place(&m.url) == Some(Place::Here)
}
