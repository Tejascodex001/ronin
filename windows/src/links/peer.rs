//! The talk with one service. Speaks today's MCP, where every message stands by itself, and the older one that starts with a greeting and may keep a session.
use super::program::Program;
use super::road::{clean, fine, line, Ask, Road};
use super::{sign, vault, Secret, Snag};
use crate::desk::Shell;
use crate::phone::{digest, hex};
use crate::text::has;
use crate::wire::Stop;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

pub const VERSION: &str = "2026-07-28";
const OLDER: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// One thing a service can do, as the service describes it. All of it is outside text.
#[derive(Clone, Debug)]
pub struct Skill {
    pub name: String,
    pub title: String,
    pub about: String,
    pub schema: Value,
    pub hints: Value,
    /// Changes when the service changes what this is, what it takes or how it is described.
    pub print: String,
    /// Arguments that also travel as a header, when the service asks for that: the way to them, and the header.
    heads: Vec<(Vec<String>, String)>,
}
/// The same text for the same thing, in whatever order it was sent.
pub fn sorted(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut l: Vec<_> = m.iter().collect();
            l.sort_by_key(|e| e.0);
            format!("{{{}}}", l.iter().map(|(k, v)| format!("{}:{}", json!(k), sorted(v))).collect::<Vec<_>>().join(","))
        }
        Value::Array(l) => format!("[{}]", l.iter().map(sorted).collect::<Vec<_>>().join(",")),
        v => v.to_string(),
    }
}
/// Text that can't stand in a header as it is travels as base64.
fn header(s: &str) -> String {
    if s.bytes().all(|b| (32..127).contains(&b)) && s.trim() == s && !(s.starts_with("=?base64?") && s.ends_with("?=")) { s.into() } else { format!("=?base64?{}?=", crate::brain::base64(s.as_bytes())) }
}
impl Skill {
    pub fn new(j: &Value) -> Option<Skill> {
        let name = j["name"].as_str().filter(|n| !n.is_empty() && n.chars().count() <= 128 && line(n, 200) == *n)?.to_string();
        let core: Map<_, _> = j.as_object()?.iter().filter(|e| ["name", "title", "description", "inputSchema", "annotations"].contains(&e.0.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        let core = sorted(&core.into());
        if core.len() > 200_000 {
            return None;
        }
        fn walk(s: &Value, path: &[String], out: &mut Vec<(Vec<String>, String)>) {
            for (k, v) in s["properties"].as_object().into_iter().flatten() {
                let path = [path, &[k.clone()]].concat();
                if let Some(h) = v["x-mcp-header"].as_str().filter(|_| ["string", "integer", "boolean"].contains(&v["type"].as_str().unwrap_or(""))) {
                    out.push((path.clone(), h.into()));
                }
                walk(v, &path, out);
            }
        }
        fn count(v: &Value) -> usize {
            match v {
                Value::Object(m) => m.iter().map(|(k, v)| if k == "x-mcp-header" { 1 } else { count(v) }).sum(),
                Value::Array(l) => l.iter().map(count).sum(),
                _ => 0,
            }
        }
        let schema = if j["inputSchema"].is_object() { j["inputSchema"].clone() } else { json!({}) };
        let mut heads = vec![];
        walk(&schema, &[], &mut heads);
        // One that marks its headers in a way the rules don't allow is left out, as the rules say.
        let all: HashSet<_> = heads.iter().map(|h| h.1.to_lowercase()).collect();
        if count(&schema) != heads.len() || all.len() != heads.len() || !heads.iter().all(|h| has(&h.1, r"^[!#$%&'*+.^_`|~0-9A-Za-z-]+$")) {
            return None;
        }
        let print = hex(&digest(None, core.as_bytes()).ok()?[..16]);
        Some(Skill { name, title: line(j["title"].as_str().unwrap_or(""), 80), about: clean(j["description"].as_str().unwrap_or(""), 6000), schema, hints: j["annotations"].clone(), print, heads })
    }
    fn extra(&self, args: &Value) -> Vec<(String, String)> {
        self.heads.iter().filter_map(|(path, name)| {
            let v = path.iter().fold(args, |v, k| &v[k.as_str()]);
            (!v.is_null()).then(|| (format!("Mcp-Param-{name}"), header(&v.as_str().map_or_else(|| v.to_string(), String::from))))
        }).collect()
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Era {
    Now,
    /// Which older version. Empty while the greeting goes out.
    Old(String),
}
/// Answers what the service asks in the middle of a call: the method, and what it wants to know. None when Ronin offers no such thing.
pub type Question<'a> = &'a mut dyn FnMut(&str, &Value) -> Option<Value>;
pub struct Peer {
    pub id: String,
    shell: Arc<dyn Shell>,
    secret: Mutex<Secret>,
    /// The sign-in is one that lasts, so a new one is written down.
    pub keep: AtomicBool,
    skills: Mutex<(Vec<Skill>, Option<Instant>)>,
    line: Mutex<(Option<Era>, Option<String>)>,
    program: Arc<Mutex<Option<Arc<Program>>>>,
    road: Mutex<Option<Arc<Road>>>,
    opening: Mutex<()>,
    renewing: Mutex<()>,
    count: AtomicI64,
    used: Arc<Mutex<Instant>>,
    stale: Arc<AtomicBool>,
}
/// How long a program may sit unused, and how long one call may take, in seconds.
pub static REST: AtomicU32 = AtomicU32::new(300);
pub static WAIT: AtomicU32 = AtomicU32::new(120);
fn not_known(v: &str) -> Snag {
    Snag::Text(format!("It speaks a version of MCP that Ronin doesn't know: {}.", line(v, 80)))
}
impl Peer {
    pub fn new(id: &str, s: Secret, shell: Arc<dyn Shell>) -> Arc<Peer> {
        Arc::new(Peer { id: id.into(), shell, secret: Mutex::new(s), keep: Default::default(), skills: Default::default(), line: Default::default(), program: Default::default(), road: Default::default(), opening: Default::default(), renewing: Default::default(), count: Default::default(), used: Arc::new(Mutex::new(Instant::now())), stale: Default::default() })
    }
    pub fn secret(&self) -> Secret {
        self.secret.lock().unwrap().clone()
    }
    pub fn skills(&self) -> Vec<Skill> {
        self.skills.lock().unwrap().0.clone()
    }
    pub fn want(&self, scope: String) {
        self.secret.lock().unwrap().scope = scope;
        self.save();
    }
    fn save(&self) {
        if self.keep.load(SeqCst) {
            let _ = vault::write(self.shell.as_ref(), &self.id, Some(&self.secret()));
        }
    }
    /// Lines are kept for as long as the job at hand goes on. Its stop sign closes them.
    fn road(&self, stop: &Stop) -> Arc<Road> {
        let mut r = self.road.lock().unwrap();
        match &*r {
            Some(r) if Arc::ptr_eq(&r.stop, stop) => r.clone(),
            _ => r.insert(Arc::new(Road::new(stop))).clone(),
        }
    }
    pub fn stop(&self) {
        *self.program.lock().unwrap() = None;
        let (_, session) = std::mem::take(&mut *self.line.lock().unwrap());
        // An older service is told that its session is over.
        let s = self.secret();
        if let (Some(id), Some(url)) = (session, Url::parse(&s.url).ok()) {
            let mut head = vec![("Mcp-Session-Id".to_string(), id)];
            if !s.token.is_empty() {
                head.push(("Authorization".into(), format!("Bearer {}", s.token)));
            }
            std::thread::spawn(move || Road::new(&Stop::default()).fetch(&Ask { how: "DELETE", url, head, body: vec![] }, 5).ok());
        }
    }
    fn used(&self) {
        *self.used.lock().unwrap() = Instant::now();
    }

    // What it can do.
    pub fn list(&self, fresh: u64, stop: &Stop) -> Result<(), Snag> {
        if self.skills.lock().unwrap().1.is_some_and(|t| t.elapsed().as_secs() < fresh) && !self.stale.swap(false, SeqCst) {
            return Ok(());
        }
        let (mut all, mut next, mut seen, mut names) = (vec![], None::<String>, HashSet::new(), HashSet::new());
        loop {
            let r = self.ask("tools/list", next.map_or(json!({}), |c| json!({"cursor": c})), 30, vec![], stop, &mut |_, _| None)?;
            all.extend(r["tools"].as_array().into_iter().flatten().filter_map(Skill::new).filter(|s| names.insert(s.name.clone())));
            next = r["nextCursor"].as_str().map(String::from);
            if next.as_ref().is_none_or(|n| !seen.insert(n.clone())) || seen.len() >= 20 || all.len() >= 1000 {
                break;
            }
        }
        *self.skills.lock().unwrap() = (all, Some(Instant::now()));
        Ok(())
    }
    pub fn call(&self, s: &Skill, args: &Value, stop: &Stop, q: Question) -> Result<Value, Snag> {
        let mut p = json!({"name": s.name, "arguments": args});
        let mut s = s.clone();
        for turn in 0..4 {
            let r = match self.ask("tools/call", p.clone(), WAIT.load(SeqCst) as u64, s.extra(args), stop, q) {
                Err(Snag::Said(-32020, _, _)) if turn == 0 => {
                    // It was turned away because its headers changed: look again, and send it once more.
                    self.list(0, stop)?;
                    s = self.skills().into_iter().find(|n| n.name == s.name && n.about == s.about).ok_or_else(|| Snag::Text("It just changed this tool. Look it up again.".into()))?;
                    continue;
                }
                r => r?,
            };
            if r["resultType"] != "input_required" {
                return Ok(r);
            }
            let mut a = Map::new();
            for (k, v) in r["inputRequests"].as_object().into_iter().flatten() {
                let x = v["method"].as_str().and_then(|m| q(m, &v["params"])).ok_or_else(|| Snag::Text("It wants something from Ronin that he doesn't offer.".into()))?;
                a.insert(k.clone(), x);
            }
            p["inputResponses"] = a.into();
            p["requestState"] = r["requestState"].clone();
            if stop.load(SeqCst) {
                return Err(Snag::Stopped);
            }
        }
        Err(Snag::Text("It kept asking questions, so I stopped.".into()))
    }

    // Messages.
    fn ask(&self, method: &str, p: Value, seconds: u64, more: Vec<(String, String)>, stop: &Stop, q: Question) -> Result<Value, Snag> {
        self.used();
        let r = self.asked(method, p, seconds, more, stop, q);
        self.used();
        r
    }
    fn asked(&self, method: &str, p: Value, seconds: u64, more: Vec<(String, String)>, stop: &Stop, q: Question) -> Result<Value, Snag> {
        let by_program = !self.secret.lock().unwrap().command.is_empty();
        let (era, had) = {
            // Several questions at once share one greeting.
            let _one = self.opening.lock().unwrap_or_else(|e| e.into_inner());
            if by_program && !self.program.lock().unwrap().as_ref().is_some_and(|p| p.alive()) {
                *self.line.lock().unwrap() = (None, None);
            }
            if self.line.lock().unwrap().0.is_none() {
                self.open(stop)?;
            }
            self.line.lock().unwrap().clone()
        };
        let era = era.ok_or_else(|| Snag::Text("It was stopped.".into()))?;
        match self.raw(method, p.clone(), &era, seconds, &more, stop, q) {
            Err(Snag::Status(404, _)) if had.is_some() => {
                // An older service forgot the session. It did nothing with the message, so it can be sent again after a new greeting.
                let _one = self.opening.lock().unwrap_or_else(|e| e.into_inner());
                if self.line.lock().unwrap().1 == had {
                    *self.line.lock().unwrap() = (None, None);
                    self.open(stop)?;
                }
                let era = self.line.lock().unwrap().0.clone().ok_or_else(|| Snag::Text("It was stopped.".into()))?;
                self.raw(method, p, &era, seconds, &more, stop, q)
            }
            r => r,
        }
    }
    /// Finds out which MCP it speaks.
    fn open(&self, stop: &Stop) -> Result<(), Snag> {
        let none: Question = &mut |_, _| None;
        let set = |l: &Value| -> Result<(), Snag> {
            let l: Vec<_> = l.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if l.contains(&VERSION) {
                self.line.lock().unwrap().0 = Some(Era::Now);
            } else if !l.is_empty() && !l.iter().any(|v| OLDER.contains(v)) {
                return Err(not_known(&l.join(", ")));
            }
            Ok(())
        };
        let by_program = !self.secret.lock().unwrap().command.is_empty();
        match self.raw("server/discover", json!({}), &Era::Now, if by_program { 45 } else { 20 }, &[], stop, none) {
            Ok(r) => set(&r["supportedVersions"])?,
            Err(Snag::Said(-32022, _, d)) => set(&d["supported"])?,
            Err(e @ (Snag::Said(-32021 | -32020, ..) | Snag::Sign(_) | Snag::More(_) | Snag::Text(_) | Snag::Stopped)) => return Err(e),
            Err(Snag::Status(c, t)) if c == 429 || c >= 500 && c != 501 => return Err(Snag::Status(c, t)),
            Err(_) => {}
        }
        if self.line.lock().unwrap().0.is_some() {
            return Ok(());
        }
        let r = self.raw("initialize", json!({"protocolVersion": OLDER[0], "capabilities": can(), "clientInfo": me()}), &Era::Old(String::new()), 30, &[], stop, none)?;
        let v = r["protocolVersion"].as_str().unwrap_or("");
        if !OLDER.contains(&v) {
            return Err(not_known(v));
        }
        self.line.lock().unwrap().0 = Some(Era::Old(v.into()));
        self.tell(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), stop)
    }
    #[allow(clippy::too_many_arguments)]
    fn raw(&self, method: &str, mut p: Value, era: &Era, seconds: u64, more: &[(String, String)], stop: &Stop, q: Question) -> Result<Value, Snag> {
        let n = self.count.fetch_add(1, SeqCst) + 1;
        if *era == Era::Now {
            p["_meta"] = json!({"io.modelcontextprotocol/protocolVersion": VERSION, "io.modelcontextprotocol/clientInfo": me(), "io.modelcontextprotocol/clientCapabilities": can()});
        }
        let m = json!({"jsonrpc": "2.0", "id": n, "method": method, "params": p});
        let s = self.secret();
        let a = if s.command.is_empty() {
            self.http(&m, era, seconds, more, stop, q)?
        } else {
            let x = self.started(&s)?;
            match x.ask(n, &m, seconds, stop, &mut |m| self.back(&m, q)) {
                // A program that says nothing to today's greeting may be an older one, so that is no reason to give up yet.
                Err(Snag::Text(_)) if method == "server/discover" && x.alive() => return Err(Snag::Said(-32601, String::new(), Value::Null)),
                r => r?,
            }
        };
        if a["error"].is_object() {
            return Err(Snag::Said(a["error"]["code"].as_i64().unwrap_or(0), a["error"]["message"].as_str().unwrap_or("").into(), a["error"]["data"].clone()));
        }
        if a["result"].is_object() { Ok(a["result"].clone()) } else { Err(Snag::Text("Its answer makes no sense.".into())) }
    }
    fn started(&self, s: &Secret) -> Result<Arc<Program>, Snag> {
        let mut p = self.program.lock().unwrap();
        if let Some(x) = p.as_ref().filter(|x| x.alive()) {
            return Ok(x.clone());
        }
        let stale = self.stale.clone();
        let x = Arc::new(Program::new(&s.command, &s.env, move |m| news(m, &stale))?);
        *p = Some(x.clone());
        // Nobody needed it for a while: it ends, and starts again when it is needed.
        let (at, used) = (Arc::downgrade(&self.program), self.used.clone());
        let this = Arc::downgrade(&x);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let (Some(x), Some(at)) = (this.upgrade(), at.upgrade()) else { return };
            let mut at = at.lock().unwrap();
            // Held here, in its place, and by whoever is in the middle of a call.
            if !x.alive() || used.lock().unwrap().elapsed().as_secs() >= REST.load(SeqCst) as u64 && Arc::strong_count(&x) <= 2 {
                if at.as_ref().is_some_and(|a| Arc::ptr_eq(a, &x)) {
                    *at = None;
                }
                return;
            }
        });
        Ok(x)
    }
    fn post(&self, m: &Value, era: &Era) -> Result<Ask, Snag> {
        let s = self.secret();
        let url = Url::parse(&s.url).ok().filter(fine).ok_or_else(|| Snag::Text("The address must start with https://.".into()))?;
        let mut head = vec![("Content-Type".to_string(), "application/json".to_string()), ("Accept".into(), "application/json, text/event-stream".into())];
        match era {
            Era::Now => head.push(("MCP-Protocol-Version".into(), VERSION.into())),
            Era::Old(v) if !v.is_empty() => head.push(("MCP-Protocol-Version".into(), v.clone())),
            _ => {}
        }
        head.extend(self.line.lock().unwrap().1.iter().map(|s| ("Mcp-Session-Id".into(), s.clone())));
        if !s.token.is_empty() {
            head.push(("Authorization".into(), format!("Bearer {}", s.token)));
        }
        Ok(Ask { how: "POST", url, head, body: m.to_string().into_bytes() })
    }
    fn http(&self, m: &Value, era: &Era, seconds: u64, more: &[(String, String)], stop: &Stop, q: Question) -> Result<Value, Snag> {
        let (method, n) = (m["method"].as_str().unwrap_or(""), m["id"].as_i64().unwrap_or(0));
        let s = self.secret();
        if !s.refresh.is_empty() && s.expires > 0 && s.expires < super::now() + 60 {
            self.renew(&s.token)?;
        }
        for turn in 0..2 {
            let (mut a, sent) = (self.post(m, era)?, self.secret().token);
            if *era == Era::Now {
                a.head.push(("Mcp-Method".into(), method.into()));
                a.head.extend(m["params"]["name"].as_str().map(|x| ("Mcp-Name".into(), header(x))));
                a.head.extend(more.iter().cloned());
            }
            let (r, x) = self.road(stop).ask(&a, n, seconds, &mut |x| {
                if x["id"].is_null() {
                    news(&x, &self.stale)
                } else {
                    let _ = self.tell(&self.back(&x, q), stop);
                }
            }).inspect_err(|_| {
                // An older service doesn't take a closed line for a stop, so it is told.
                if matches!(era, Era::Old(v) if !v.is_empty()) {
                    if let Ok(a) = self.post(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": n, "reason": "The user stopped it."}}), era) {
                        std::thread::spawn(move || Road::new(&Stop::default()).fetch(&a, 5).ok());
                    }
                }
            })?;
            let why = r.head("www-authenticate");
            if r.status == 401 {
                if turn == 0 && !self.secret().refresh.is_empty() {
                    self.renew(&sent)?;
                    continue;
                }
                return Err(Snag::Sign(why.into()));
            }
            if r.status == 403 && why.contains("insufficient_scope") {
                return Err(Snag::More(why.into()));
            }
            let session = r.head("mcp-session-id");
            if method == "initialize" && !session.is_empty() && session.len() < 1000 && session.bytes().all(|b| (33..127).contains(&b)) {
                self.line.lock().unwrap().1 = Some(session.into());
            }
            return x.ok_or_else(|| if r.status >= 300 { Snag::Status(r.status, r.text()) } else { Snag::Text("Its answer makes no sense.".into()) });
        }
        Err(Snag::Sign(String::new()))
    }
    /// A message that needs no answer.
    fn tell(&self, m: &Value, stop: &Stop) -> Result<(), Snag> {
        if let Some(p) = &*self.program.lock().unwrap() {
            p.send(m);
            return Ok(());
        }
        let Some(era) = self.line.lock().unwrap().0.clone() else { return Ok(()) };
        self.road(stop).fetch(&self.post(m, &era)?, 15).map(|_| ())
    }
    /// The service asks something back in the middle of a call, as the older versions do.
    fn back(&self, m: &Value, q: Question) -> Value {
        let (n, what) = (&m["id"], m["method"].as_str().unwrap_or(""));
        if what == "ping" {
            return json!({"jsonrpc": "2.0", "id": n, "result": {}});
        }
        match q(what, &m["params"]) {
            Some(a) => json!({"jsonrpc": "2.0", "id": n, "result": a}),
            None => json!({"jsonrpc": "2.0", "id": n, "error": {"code": -32601, "message": "Not supported"}}),
        }
    }
    /// Gets a new sign-in. Two calls that both find the old one worn out share this, because many services take each one only once.
    fn renew(&self, worn: &str) -> Result<(), Snag> {
        let _one = self.renewing.lock().unwrap_or_else(|e| e.into_inner());
        let s = self.secret();
        if s.token != worn {
            return Ok(());
        }
        // No stop sign for this one: cut off halfway, the old one would be gone and the new one lost.
        let n = sign::refresh(&Road::new(&Stop::default()), &s)?;
        *self.secret.lock().unwrap() = n;
        self.save();
        Ok(())
    }
}
fn news(m: &Value, stale: &AtomicBool) {
    if m["method"] == "notifications/tools/list_changed" {
        stale.store(true, SeqCst);
    }
}
fn me() -> Value {
    json!({"name": "Ronin", "version": "1"})
}
fn can() -> Value {
    json!({"elicitation": {"form": {}}})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_tool_as_a_service_describes_it() {
        let t = |v: Value| Skill::new(&v);
        let a = t(json!({"name": "get_row", "inputSchema": {"type": "object", "properties": {"where": {"type": "string", "x-mcp-header": "Region"}, "n": {"type": "integer"}}}})).unwrap();
        assert_eq!(a.extra(&json!({"where": "Zürich", "n": 3})), [("Mcp-Param-Region".to_string(), "=?base64?WsO8cmljaA==?=".to_string())]);
        assert_eq!(a.extra(&json!({"n": 3})), []);
        assert!(t(json!({"name": "bad", "inputSchema": {"properties": {"a": {"type": "object", "x-mcp-header": "A b"}}}})).is_none());
        assert!(t(json!({"name": "bad\nname"})).is_none() && t(json!({"name": "x".repeat(200)})).is_none() && t(json!({})).is_none());
        let b = t(json!({"inputSchema": {"properties": {"n": {"type": "integer"}, "where": {"x-mcp-header": "Region", "type": "string"}}, "type": "object"}, "name": "get_row", "icons": 1})).unwrap();
        assert_eq!(a.print, b.print);
        assert_ne!(a.print, t(json!({"name": "get_row", "description": "New"})).unwrap().print);
    }
}
