//! The line to a server: asks, listens while the answer comes in, and learns what this server does not like.
//! One line stays open between questions, so the second one starts at once, and a stop closes it within a tenth of a second:
//! a model on your own computer then really stops working.
use crate::address::{may_carry_key, place, REFUSED};
use crate::config::Mind;
use crate::{local, login};
use crate::quirks::{mine, Book, Quirks};
use crate::repair::{self, Call, Found, Sieve};
use crate::text::{first, groups, has, last};
use crate::tools::Tool;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport as t;
use ureq::unversioned::transport::Connector as _;

/// Set to stop: whoever waits for a server then lets go at once.
pub type Stop = Arc<AtomicBool>;
/// A server on your own computer may read for minutes before its first word.
const SILENCE: u64 = 240;
/// Some online brains think without a sign of life before their first word.
const THINKING: f64 = 120.0;

#[derive(Debug)]
struct Watch(Stop);
#[derive(Debug)]
struct Watched<T> {
    inner: T,
    stop: Stop,
}
fn stopped() -> ureq::Error {
    ureq::Error::Io(std::io::Error::other("stopped"))
}
impl<In: t::Transport> t::Connector<In> for Watch {
    type Out = Watched<In>;
    fn connect(&self, _: &t::ConnectionDetails, chained: Option<In>) -> Result<Option<Self::Out>, ureq::Error> {
        Ok(chained.map(|inner| Watched { inner, stop: self.0.clone() }))
    }
}
impl<T: t::Transport> t::Transport for Watched<T> {
    fn buffers(&mut self) -> &mut dyn t::Buffers {
        self.inner.buffers()
    }
    fn transmit_output(&mut self, n: usize, w: t::NextTimeout) -> Result<(), ureq::Error> {
        if self.stop.load(SeqCst) {
            return Err(stopped());
        }
        self.inner.transmit_output(n, w)
    }
    /// Waits in small pieces and looks at the stop sign in between.
    fn await_input(&mut self, w: t::NextTimeout) -> Result<bool, ureq::Error> {
        let (start, most) = (Instant::now(), (*w.after).min(w.per_read.map_or(Duration::from_secs(SILENCE), |d| *d)));
        loop {
            if self.stop.load(SeqCst) {
                return Err(stopped());
            }
            let left = most.saturating_sub(start.elapsed());
            let bit = t::NextTimeout { after: left.min(Duration::from_millis(100)).max(Duration::from_millis(1)).into(), ..w };
            match self.inner.await_input(bit) {
                Err(ureq::Error::Timeout(_)) if left > Duration::from_millis(100) => continue,
                r => return r,
            }
        }
    }
    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }
    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}

#[derive(Default, Debug, Clone)]
pub struct Reply {
    pub text: String,
    pub calls: Vec<Call>,
    /// Cut off, for whatever reason.
    pub long: bool,
    pub whole: bool,
    pub why: String,
    pub blocks: Vec<Value>,
    pub garbled: bool,
    pub lost: bool,
    pub markup: String,
    pub spent: u64,
    pub letters: usize,
    /// Seconds until the first piece came.
    pub wait: f64,
}
#[derive(Debug, Clone)]
pub enum Trouble {
    Stopped,
    /// The line itself: slow, unknown name, bad certificate, or something else.
    Line(&'static str, String),
    Status(u16, String, Mind),
    NoTools(Mind),
    NoKey(Mind),
    BadAddress(Mind),
    Small(Mind),
    Declined(Mind),
    /// Said in full already.
    Own(String),
}
impl Trouble {
    /// Plain words, and never the server's own text where that could hold a key.
    pub fn say(&self) -> String {
        match self {
            Trouble::Stopped => "Stopped.".into(),
            Trouble::Own(t) => t.clone(),
            Trouble::Line(k, _) => match *k {
                "slow" => "It didn't answer in time.",
                "name" => "There is no computer with that address.",
                "tls" => "The secure connection didn't work. If it is your own server, try http://.",
                _ => "Is the server running, and is the address right?",
            }
            .into(),
            Trouble::NoTools(m) => format!("The model {} can't use tools, so it can't be Ronin's brain. Pick another model for {} in Settings, Brain.", m.model, m.name),
            Trouble::NoKey(m) => format!("The key for {} is missing. Put it in again in Settings, Brain.", m.name),
            Trouble::BadAddress(m) if place(&m.url).is_none() => format!("The address of {} is not valid. Check it in Settings, Brain.", m.name),
            Trouble::BadAddress(_) => REFUSED.into(),
            Trouble::Small(m) => format!("The model {} can't hold enough text at once for Ronin. Give it a bigger context size, or pick another model in Settings, Brain.", m.model),
            Trouble::Declined(m) => format!("{} declined to answer that.", m.name),
            Trouble::Status(c, t, m) => match c {
                300..=399 => format!("{} sent me on to another address. I don't follow that, because your key and your words would go there too. Check the address in Settings, Brain.", m.name),
                401 | 403 => format!("{} didn't accept the key. Check it in Settings, Brain.", m.name),
                402 => format!("{} says there is no credit left.", m.name),
                404 => format!("{} doesn't know the model {}, or the address is wrong. Check both in Settings, Brain.", m.name, m.model),
                429 if spent(t) => format!("{} says your credit or limit is used up.", m.name),
                429 => format!("{} is getting too many requests right now. Try again in a moment.", m.name),
                500.. => format!("{} has a problem right now (error {c}).", m.name),
                _ => format!("{} answered with error {c}. {}", m.name, first(t, 160)),
            },
        }
    }
    /// Another brain may do better.
    pub fn pass_on(&self) -> bool {
        match self {
            Trouble::Status(c, ..) => *c >= 500 || [401, 402, 403, 404, 408, 429].contains(c) || (300..400).contains(c),
            Trouble::Stopped | Trouble::Declined(_) => false,
            _ => true,
        }
    }
}
fn spent(t: &str) -> bool {
    has(t, "credit|billing|insufficient|quota")
}
/// One question.
#[derive(Clone)]
pub struct Ask<'a> {
    pub system: &'a str,
    pub talk: &'a [Value],
    pub tools: &'a [&'a Tool],
    /// The tools stay in the question but may not be used.
    pub quiet: bool,
    pub words: u32,
    pub effort: &'a str,
    /// How often to try again when the line breaks.
    pub patience: u32,
    /// Seconds it may think without a word; 0 is no limit.
    pub ponder: f64,
}
enum Halt {
    Bad(Trouble),
    Lost(String),
}
impl From<Trouble> for Halt {
    fn from(t: Trouble) -> Self {
        Halt::Bad(t)
    }
}
type Keys = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;
pub struct Wire {
    agent: ureq::Agent,
    pub stop: Stop,
    pub keys: Keys,
    pub book: Book,
    /// The tests don't sit out the whole wait.
    haste: f64,
    pub dump: Option<Box<dyn Fn(&str) + Send + Sync>>,
    pub note: Box<dyn Fn(&str) + Send + Sync>,
    /// The company's own program, when a login is the brain.
    login: login::Kept,
}
/// All web traffic goes over lines like this one: no detours, and it lets go when told to stop.
pub fn agent(stop: &Stop, detours: u32) -> ureq::Agent {
    agent_with(stop, detours, DefaultResolver::default())
}
pub fn agent_with(stop: &Stop, detours: u32, names: impl ureq::unversioned::resolver::Resolver) -> ureq::Agent {
    let c = ureq::Agent::config_builder()
        .proxy(if detours == 0 { None } else { ureq::Proxy::try_from_env() })
        .http_status_as_error(false)
        .max_redirects(detours)
        .max_redirects_will_error(false)
        .timeout_resolve(Some(Duration::from_secs(10)))
        .timeout_per_write(Some(Duration::from_secs(30)))
        .timeout_send_request(Some(Duration::from_secs(30)))
        .timeout_send_body(Some(Duration::from_secs(SILENCE)))
        .timeout_recv_response(Some(Duration::from_secs(SILENCE)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .max_idle_connections(4)
        .max_idle_connections_per_host(2)
        .max_idle_age(Duration::from_secs(120))
        .user_agent("Ronin")
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build();
    let line = ().chain(t::ConnectProxyConnector::default()).chain(t::TcpConnector::default()).chain(Watch(stop.clone())).chain(t::NativeTlsConnector::default());
    ureq::Agent::with_parts(c, line, names)
}
pub fn line(e: &ureq::Error, stop: &Stop) -> Trouble {
    if stop.load(SeqCst) {
        return Trouble::Stopped;
    }
    let s = e.to_string();
    let k = match e {
        ureq::Error::Timeout(_) => "slow",
        ureq::Error::HostNotFound => "name",
        ureq::Error::Tls(_) | ureq::Error::NativeTls(_) => "tls",
        ureq::Error::Io(i) if i.kind() == std::io::ErrorKind::TimedOut => "slow",
        _ if has(&s, "lookup address|no such host|name or service") => "name",
        _ if has(&s, "certificate|\\btls\\b|\\bssl\\b") => "tls",
        _ => "",
    };
    Trouble::Line(k, s)
}
impl Wire {
    pub fn new(stop: Stop, keys: Keys, off: bool) -> Wire {
        let haste = config_haste();
        Wire { agent: agent(&stop, 0), stop, keys, book: Book::new(off), haste, dump: None, note: Box::new(|_| {}), login: Default::default() }
    }
    fn halted(&self) -> bool {
        self.stop.load(SeqCst)
    }
    /// Sleeps, but wakes up for a stop.
    fn rest(&self, s: f64) -> Result<(), Trouble> {
        let end = Instant::now() + Duration::from_secs_f64(s * self.haste);
        while Instant::now() < end {
            if self.halted() {
                return Err(Trouble::Stopped);
            }
            std::thread::sleep(Duration::from_millis(50).min(end - Instant::now().min(end)));
        }
        Ok(())
    }
    /// The address, and what must stand above the question. The brain on this computer is started here when it sleeps.
    fn door(&self, m: &Mind, ask: Option<&Value>) -> Result<(String, Vec<(&'static str, String)>), Trouble> {
        if !local::ours(m) {
            return Ok((m.url.clone(), self.headers(m)?));
        }
        let (url, key) = local::door(&self.stop, ask, &|t| (self.note)(&format!("  step: {t}")))?;
        Ok((url, vec![("authorization", format!("Bearer {key}"))]))
    }
    fn headers(&self, m: &Mind) -> Result<Vec<(&'static str, String)>, Trouble> {
        if place(&m.url).is_none() {
            return Err(Trouble::BadAddress(m.clone()));
        }
        let mut h = vec![];
        let claude = m.kind == "anthropic";
        if claude {
            h.push(("anthropic-version", "2026-10-21".to_string()));
        }
        match (self.keys)(&m.name).filter(|k| !k.is_empty()) {
            Some(_) if !may_carry_key(&m.url) => return Err(Trouble::BadAddress(m.clone())),
            Some(k) if claude => h.push(("x-api-key", k)),
            Some(k) => h.push(("authorization", format!("Bearer {k}"))),
            None if claude => return Err(Trouble::NoKey(m.clone())),
            None => {}
        }
        Ok(h)
    }
    /// The question as this kind of server wants it. The order of everything in it must stay the same from one question to the next, or the server reads it all again.
    fn body(&self, m: &Mind, q: &Quirks, a: &Ask, talk: &[Value], effort: &str, stream: bool) -> Value {
        let mut b = json!({"model": m.model, "stream": stream});
        let most = a.words.min(q.words.unwrap_or(u32::MAX));
        if m.kind == "anthropic" {
            b["max_tokens"] = json!((a.words * 2).min(q.words.unwrap_or(u32::MAX)));
            b["cache_control"] = json!({"type": "ephemeral"});
            b["system"] = json!(a.system);
            b["tools"] = a.tools.iter().map(|t| {
                let mut d = t.claude();
                if stream {
                    d["eager_input_streaming"] = json!(true);
                }
                d
            }).collect();
            if a.quiet {
                b["tool_choice"] = json!({"type": "none"});
            }
            if q.effort == "ask" {
                b["output_config"] = json!({"effort": effort});
            }
            // Old window lists are shortened during a long job. Thoughts that came before such a change are then dropped by the service, not refused.
            if q.think {
                b["thinking"] = json!({"type": "adaptive", "block_binding": {"prefix_mismatch_behavior": "drop_block"}});
            }
            b["messages"] = claude(talk, q);
        } else {
            if q.heat {
                b["temperature"] = json!(0.4);
            }
            if q.effort != "omit" {
                b["reasoning_effort"] = json!(if q.effort == "none" { "none" } else { effort });
            }
            b[&q.limit] = json!(most);
            // The list itself must stay, or some read everything again.
            b["tools"] = a.tools.iter().map(|t| t.openai()).collect();
            if a.quiet {
                b["tool_choice"] = json!("none");
            }
            let mut l = vec![json!({"role": "system", "content": a.system})];
            l.extend(plain(talk, q, crate::address::host(&m.url).ends_with("mistral.ai")));
            b["messages"] = json!(l);
        }
        b
    }
    // Keep configured proxies for remote HTTPS providers. Local and plaintext requests go directly.
    fn proxy(m: &Mind) -> Option<ureq::Proxy> {
        if place(&m.url) == Some(crate::address::Place::Outside) && m.url.to_ascii_lowercase().starts_with("https://") {
            ureq::Proxy::try_from_env()
        } else {
            None
        }
    }
    fn post(&self, m: &Mind, q: &Quirks, body: &Value) -> Result<ureq::http::Response<ureq::Body>, Trouble> {
        let (url, above) = self.door(m, Some(body))?;
        let silence = Duration::from_secs_f64((if mine(m) { SILENCE as f64 } else { THINKING } * self.haste).clamp(0.1, SILENCE as f64));
        let mut r = self.agent.post(format!("{url}{}", if m.kind == "anthropic" { "/messages" } else { "/chat/completions" }))
            .config().proxy(Self::proxy(m)).timeout_recv_response(Some(silence)).timeout_per_read(Some(silence)).build()
            .header("content-type", "application/json");
        for (k, v) in above {
            r = r.header(k, v);
        }
        if m.kind == "anthropic" && q.think {
            r = r.header("anthropic-beta", "thinking-binding-controls-2026-08-01");
        }
        let b = body.to_string();
        if let Some(d) = &self.dump {
            d(&b);
        }
        r.send(b).map_err(|e| line(&e, &self.stop))
    }
    /// Asks and listens. A refusal that says what was wrong is answered by asking again without that; nothing has happened yet at that point.
    pub fn say(&self, m: &Mind, a: &Ask, chunk: &mut dyn FnMut(&str)) -> Result<Reply, Trouble> {
        if login::who(m).is_some() {
            return login::say(&self.login, &self.stop, m, a, chunk);
        }
        let _slot = if local::ours(m) {
            loop {
                match local::SLOT.try_lock() {
                    Ok(g) => break Some(g),
                    Err(std::sync::TryLockError::Poisoned(e)) => break Some(e.into_inner()),
                    Err(_) if self.halted() => return Err(Trouble::Stopped),
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        } else {
            None
        };
        let (mut q, mut tries, mut waits) = (self.book.of(m), 0, 0u32);
        let (mut effort, mut ponder, mut lost, mut talk) = (a.effort.to_string(), a.ponder, false, std::borrow::Cow::Borrowed(a.talk));
        // In the middle of a job, or when there is no other brain, nobody else can take over from here, and an hour of work may hang on it.
        // So a line that breaks, or a server that stumbles or starts again, gets about three minutes. Not when part of the answer was already shown: it would come twice.
        let mut shown = false;
        let mut hold = |shown: bool, why: &str, s: Option<f64>, most: u32| -> Result<bool, Trouble> {
            if shown || waits >= most.min(a.patience) {
                return Ok(false);
            }
            waits += 1;
            (self.note)(&format!("  {} stumbled, trying again ({waits}): {}", m.name, first(why, 120)));
            self.rest(s.unwrap_or(1.5 * 2f64.powi(waits as i32)).min(30.0)).map(|_| true)
        };
        let mut again = true;
        loop {
            if self.halted() {
                return Err(Trouble::Stopped);
            }
            let body = self.body(m, &q, a, &talk, &effort, true);
            let r = self.post(m, &q, &body).map_err(Halt::Bad).and_then(|r| {
                self.listen(r, m, a, if q.effort == "omit" { 0.0 } else { ponder * self.haste }, &mut |s| {
                    shown = true;
                    chunk(s)
                })
            });
            match r {
                Ok(mut r) => {
                    if tries > 0 {
                        self.book.set(m, &q);
                    }
                    r.lost = lost;
                    return Ok(r);
                }
                // It only thinks and thinks: asked again without thinking, it acts. Nothing was said or done yet.
                // What it thought so far goes along, or it would act on nothing and make careless mistakes.
                Err(Halt::Lost(why)) => {
                    (self.note)(&format!("  {} thought for {} s without a word, asked again without thinking", m.name, ponder as i64));
                    (effort, ponder, lost) = ("none".into(), 0.0, true);
                    talk.to_mut().push(json!({"role": "user", "content": format!("(The app: you have thought long enough, the user is waiting. These were your thoughts so far, only you see them:\n{}\nGo on from there: call the next tool now, or give the answer if it is certain.)", last(&why, 5000))}));
                }
                Err(Halt::Bad(Trouble::Line(k, w))) => {
                    // A line kept open from before may have been closed by the server in the meantime. That says nothing about the server.
                    if !shown && std::mem::take(&mut again) && a.patience == 0 && k.is_empty() && !has(&w, "refused") {
                        continue;
                    }
                    if k == "slow" || !hold(shown, &format!("line {k} {w}"), None, 8)? {
                        return Err(Trouble::Line(k, w));
                    }
                }
                Err(Halt::Bad(Trouble::Status(c, t, _))) if [400, 404, 413, 422].contains(&c) => {
                    let l = t.to_lowercase();
                    // The question itself did not arrive whole. That is the line's fault, so the same question goes out again, also the first one of a job.
                    if c == 400 && has(&l, "incomplete|truncated|unexpected (?:end|eof)|premature|connection (?:reset|closed)|(?:reading|read) (?:the )?(?:request )?body") {
                        if hold(shown, &l, None, 8)? {
                            continue;
                        }
                        if a.patience == 0 && !shown && std::mem::take(&mut again) {
                            self.rest(0.5)?;
                            continue;
                        }
                        return Err(Trouble::Status(502, t, m.clone()));
                    }
                    if has(&l, "tool|function.?call") && has(&l, "(?:does ?n[o']t|not|no endpoints? found that|unable to|requires?).{0,40}(?:support|enable|--enable|tool use)") && !l.contains("effort") {
                        q.tools = Some(false);
                        self.book.set(m, &q);
                        return Err(Trouble::NoTools(m.clone()));
                    }
                    tries += 1;
                    let sent = a.words.min(q.words.unwrap_or(u32::MAX));
                    if c == 404 || tries >= 7 || !q.learn(&t, sent) {
                        return Err(if has(&l, "context.{0,10}(?:length|window|size)") { Trouble::Small(m.clone()) } else { Trouble::Status(c, t, m.clone()) });
                    }
                }
                Err(Halt::Bad(Trouble::Status(c, t, _))) if c == 408 || c == 429 && !spent(&t) || c >= 500 => {
                    let s = groups(&t, "^\\[wait (\\d+)\\]").and_then(|g| g[1].parse().ok());
                    if !hold(shown, &format!("error {c}"), s, 8)? {
                        return Err(Trouble::Status(c, t, m.clone()));
                    }
                }
                Err(Halt::Bad(t)) => return Err(t),
            }
        }
    }
    fn scrub(&self, t: &str, m: &Mind) -> String {
        match (self.keys)(&m.name) {
            Some(k) if !k.is_empty() => t.replace(&k, "…"),
            _ => t.to_string(),
        }
    }
    fn refused(&self, r: ureq::http::Response<ureq::Body>, m: &Mind) -> Trouble {
        let c = r.status().as_u16();
        let wait = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u32>().ok()).map_or(String::new(), |s| format!("[wait {s}] "));
        let mut b = vec![];
        let _ = r.into_body().into_reader().take(6000).read_to_end(&mut b);
        let t = String::from_utf8_lossy(&b).to_string();
        let t = serde_json::from_str::<Value>(&t).ok().and_then(|j| said(&j)).unwrap_or(t);
        Trouble::Status(c, wait + first(&self.scrub(&t, m), 1500), m.clone())
    }
    fn listen(&self, r: ureq::http::Response<ureq::Body>, m: &Mind, ask: &Ask, ponder: f64, chunk: &mut dyn FnMut(&str)) -> Result<Reply, Halt> {
        if r.status().as_u16() != 200 {
            return Err(self.refused(r, m).into());
        }
        let (t0, mut since, mut a, mut sieve) = (Instant::now(), None::<Instant>, Reply::default(), Sieve::default());
        let (mut calls, mut blocks) = (BTreeMap::<i64, Call>::new(), BTreeMap::<i64, Value>::new());
        let (mut got, mut raw, mut total) = (0u32, Vec::with_capacity(4096), 0usize);
        let mut lines = BufReader::with_capacity(16 * 1024, r.into_body().into_reader());
        loop {
            raw.clear();
            match lines.by_ref().take(16_000_000).read_until(b'\n', &mut raw) {
                Ok(0) => break,
                Ok(n) => {
                    // No answer is that long. A server that never ends must not fill the memory.
                    total += n;
                    if total > 64_000_000 {
                        return Err(Trouble::Line("", "it sent far too much".into()).into());
                    }
                }
                Err(_) if self.halted() => return Err(Trouble::Stopped.into()),
                // Any text already shown stays on screen. Never request it a second time.
                Err(e) if !a.text.is_empty() => {
                    (self.note)(&format!("  {} broke off in the middle of an answer: {e}", m.name));
                    break;
                }
                Err(e) => return Err(Trouble::Line(if e.kind() == std::io::ErrorKind::TimedOut || e.to_string().contains("timeout") { "slow" } else { "" }, e.to_string()).into()),
            }
            let Some(d) = raw.strip_prefix(b"data:").map(|d| d.trim_ascii()) else { continue };
            if d == b"[DONE]" {
                a.whole = true;
                break;
            }
            if d.is_empty() {
                continue;
            }
            let Ok(j) = serde_json::from_slice::<Value>(d) else {
                return Err(Trouble::Own("The brain sent invalid JSON. I stopped before using the incomplete answer.".into()).into());
            };
            if a.wait == 0.0 {
                a.wait = t0.elapsed().as_secs_f64();
            }
            if !j["error"].is_null() {
                let c = j["error"]["code"].as_u64().filter(|c| (300..600).contains(c)).unwrap_or(500) as u16;
                return Err(Trouble::Status(c, self.scrub(&said(&j).unwrap_or_default(), m), m.clone()).into());
            }
            if let Some(n) = j["usage"]["prompt_tokens"].as_u64() {
                a.spent = n;
            }
            let mut say = |a: &mut Reply, s: &str| {
                let w = sieve.add(s);
                if !w.is_empty() {
                    a.text.push_str(&w);
                    chunk(&w);
                }
            };
            if m.kind == "anthropic" {
                let w = piece(&j, &mut a, &mut blocks, m)?;
                if !w.is_empty() {
                    say(&mut a, &w);
                }
                continue;
            }
            let one = &j["choices"][0];
            if let Some(f) = one["finish_reason"].as_str() {
                a.whole = true;
                a.long |= f == "length";
            }
            let delta = &one["delta"];
            if let Some(w) = delta["reasoning_content"].as_str().or(delta["reasoning"].as_str()) {
                a.why.push_str(w);
                if !w.is_empty() {
                    since.get_or_insert_with(Instant::now);
                }
                if ponder > 0.0 && a.text.is_empty() && calls.is_empty() && since.is_some_and(|s| s.elapsed().as_secs_f64() > if a.why.len() > 4000 { ponder } else { ponder * 3.0 }) {
                    return Err(Halt::Lost(a.why));
                }
            }
            if let Some(c) = delta["content"].as_str().filter(|c| !c.is_empty()) {
                say(&mut a, c);
            }
            for t in delta["tool_calls"].as_array().into_iter().flatten() {
                let c = calls.entry(t["index"].as_i64().unwrap_or(calls.len() as i64)).or_default();
                if let Some(s) = t["id"].as_str().filter(|s| !s.is_empty()) {
                    c.id = s.into();
                }
                if t["extra_content"].is_object() {
                    c.extra = Some(t["extra_content"].clone());
                }
                c.name.push_str(t["function"]["name"].as_str().unwrap_or(""));
                c.args.push_str(t["function"]["arguments"].as_str().unwrap_or(""));
            }
            // Now and then a model falls into saying the same lines over and over, for minutes. Then what came so far is taken as cut off.
            got += 1;
            if got % 400 == 0 && (circles(&a.text) || calls.values().any(|c| circles(&c.args)) || a.text.is_empty() && calls.is_empty() && circles(&a.why)) {
                (self.note)(&format!("  {} went round in circles after {got} pieces and was cut off", m.name));
                // Cut off here on purpose, so it is no broken line: what came stays, and half a call is never run.
                (a.whole, a.long) = (true, true);
                break;
            }
        }
        // Only a confirmed length limit is a request to continue. A lost delta can change a tool call.
        if !a.whole {
            return Err(Trouble::Own("The answer was cut off. I stopped before using the incomplete reply.".into()).into());
        }
        a.letters = a.text.len() + a.why.len() + calls.values().map(|c| c.args.len()).sum::<usize>();
        for (i, mut c) in calls {
            if c.id.is_empty() {
                c.id = format!("call_{i}");
            }
            a.calls.push(c);
        }
        for (i, mut b) in blocks {
            if b["type"] == "tool_use" {
                let args = b.as_object_mut().and_then(|o| o.remove("json"));
                a.calls.push(Call { id: b["id"].as_str().map_or(format!("call_{i}"), String::from), name: b["name"].as_str().unwrap_or("").into(), args: args.as_ref().and_then(|a| a.as_str()).unwrap_or("").into(), extra: None });
            }
            if b["type"] == "text" && b["text"].as_str().unwrap_or("").trim().is_empty() {
                continue;
            }
            a.blocks.push(b);
        }
        let mut more = |a: &mut Reply, s: String| {
            if !s.is_empty() {
                a.text.push_str(&s);
                chunk(&s);
            }
        };
        more(&mut a, sieve.end());
        let names: Vec<&str> = ask.tools.iter().map(|t| t.name).collect();
        if !sieve.held.is_empty() {
            let kind = |t: &str, n: &str| ask.tools.iter().find(|x| x.name == t)?.needs.iter().find(|x| x.0 == n).map(|x| x.1.to_string());
            match if a.long { Found::Garbled } else { repair::markup(&sieve.held, &names, &kind) } {
                Found::Prose => {
                    let p = sieve.release();
                    more(&mut a, p)
                }
                Found::Calls(l) if !ask.quiet && a.calls.is_empty() => {
                    a.calls = l;
                    a.markup = sieve.held.clone();
                }
                _ => a.garbled = a.calls.is_empty(),
            }
        }
        // What is only half there is never mended.
        if !a.long {
            for c in &mut a.calls {
                c.name = repair::name(&c.name, &names);
                if let Some(x) = repair::json(&c.args) {
                    c.args = x;
                }
            }
        }
        Ok(a)
    }

    /// What the server says it can run: the name, and whether it can see and use tools where that is known.
    pub fn models(&self, m: &Mind, wait: f64) -> Result<Vec<Model>, Trouble> {
        if login::who(m).is_some() {
            login::there(m)?;
            return Ok(vec![Model { id: m.model.clone(), eyes: Some(true), tools: Some(true) }]);
        }
        let (url, above) = self.door(m, None)?;
        let mut r = self.agent.get(format!("{url}/models{}", if m.kind == "anthropic" { "?limit=200" } else { "" })).config().proxy(Self::proxy(m)).timeout_global(Some(Duration::from_secs_f64(wait))).build();
        for (k, v) in above {
            r = r.header(k, v);
        }
        let r = r.call().map_err(|e| line(&e, &self.stop))?;
        if r.status().as_u16() != 200 {
            return Err(Trouble::Status(r.status().as_u16(), String::new(), m.clone()));
        }
        let mut b = vec![];
        r.into_body().into_reader().take(8_000_000).read_to_end(&mut b).map_err(|e| Trouble::Line("", e.to_string()))?;
        let j: Value = serde_json::from_slice(&b).unwrap_or_default();
        let l = j["data"].as_array().or(j.as_array()).cloned().unwrap_or_default();
        Ok(l.iter()
            .filter_map(|x| {
                let id = x["id"].as_str()?;
                Some(Model { id: id.strip_prefix("models/").unwrap_or(id).into(), eyes: sees(x), tools: x["supported_parameters"].as_array().map(|l| l.iter().any(|v| v == "tools")).or(x["capabilities"]["function_calling"].as_bool()) })
            })
            .collect())
    }
    /// Gets everything ready while you still type. The line is opened, and a model on your own computer is loaded and reads its instructions,
    /// so the first answer doesn't wait for that. A service that costs money is only greeted.
    pub fn warm(&self, m: &Mind, a: &Ask) {
        if login::who(m).is_some() {
            login::warm(&self.login, m, a);
            return;
        }
        if !mine(m) || m.model.is_empty() {
            let _ = self.models(m, 6.0);
            return;
        }
        let q = self.book.of(m);
        if local::ours(m) {
            local::warm(&self.stop, &self.body(m, &q, a, a.talk, a.effort, false));
            return;
        }
        let mut b = self.body(m, &q, a, &[json!({"role": "user", "content": "Hi"})], a.effort, false);
        b[&q.limit] = json!(1);
        if let Ok(r) = self.post(m, &q, &b) {
            let _ = r.into_body().into_reader().take(1_000_000).read_to_end(&mut vec![]);
        }
    }
    /// Whether the server takes its own thoughts back: with them, the question must have become longer.
    pub fn thoughts(&self, m: &Mind) {
        let mut q = self.book.of(m);
        if m.kind == "anthropic" || q.why.is_some() {
            return;
        }
        let _slot = if local::ours(m) {
            let Ok(slot) = local::SLOT.try_lock() else { return };
            Some(slot)
        } else {
            None
        };
        let size = |f: &str| -> Option<u64> {
            let mut c = json!({"role": "assistant", "content": "", "tool_calls": [{"id": "call00001", "type": "function", "function": {"name": "ready", "arguments": "{}"}}]});
            if !f.is_empty() {
                c[f] = json!("I am thinking about seven different cities and the weather in each of them. ".repeat(6));
            }
            let mut x = q.clone();
            x.why = None;
            let a = Ask { system: "Be brief.", talk: &[], tools: &[&READY], quiet: false, words: 16, effort: "low", patience: 0, ponder: 0.0 };
            let talk = [json!({"role": "user", "content": "Are you ready?"}), c, json!({"role": "tool", "tool_call_id": "call00001", "content": "Yes."})];
            let r = self.post(m, &x, &self.body(m, &x, &a, &talk, "low", false)).ok()?;
            if r.status().as_u16() != 200 {
                return None;
            }
            let mut b = vec![];
            r.into_body().into_reader().take(1_000_000).read_to_end(&mut b).ok()?;
            serde_json::from_slice::<Value>(&b).ok()?["usage"]["prompt_tokens"].as_u64()
        };
        let Some(bare) = size("") else { return };
        let f = ["reasoning_content", "reasoning"].into_iter().find(|f| size(f).is_some_and(|n| n > bare + 30)).unwrap_or("");
        if !self.halted() {
            q = self.book.of(m);
            q.why = Some(f.into());
            self.book.set(m, &q);
        }
    }
    /// Tries a brain out the way Ronin will use it: is it there, does it take the key, can it use a tool, can it see.
    pub fn check(&self, m: &Mind) -> (bool, String) {
        if login::who(m).is_some() {
            match login::signed_in(m) {
                Err(e) => return (false, e),
                Ok((false, _)) => return (false, "Nobody is signed in there yet. Press Sign in.".into()),
                _ => {}
            }
        }
        let t = Instant::now();
        let list = match self.models(m, 5.0) {
            Ok(l) => Some(l),
            Err(Trouble::Status(404 | 405 | 501, ..)) => None,
            Err(e @ Trouble::Line(..)) => return (false, format!("Can't be reached. {}", e.say())),
            Err(e) => return (false, e.say()),
        };
        let ms = t.elapsed().as_millis();
        if m.model.trim().is_empty() && login::who(m).is_none() {
            return (false, if list.is_some() { "Connected. Now pick a model." } else { "Connected, but it has no list of models. Type the name of one." }.into());
        }
        let about = list.unwrap_or_default().into_iter().find(|x| x.id == m.model);
        if about.as_ref().is_some_and(|a| a.tools == Some(false)) {
            return (false, Trouble::NoTools(m.clone()).say());
        }
        let ask = Ask { system: "You are a helper that works with tools.", talk: &[json!({"role": "user", "content": "Call the tool \"ready\" now. Say nothing else."})], tools: &[&READY], quiet: false, words: 2000, effort: "low", patience: 8, ponder: 0.0 };
        let mut a = Reply::default();
        for _ in 0..2 {
            match self.say(m, &ask, &mut |_| {}) {
                Ok(r) => a = r,
                Err(Trouble::Line("slow", _)) => return (false, "Connected, but no answer came in time.".into()),
                Err(Trouble::Line(..)) => return (false, "The connection broke off.".into()),
                Err(e) => return (false, e.say()),
            }
            if !a.calls.is_empty() {
                break;
            }
        }
        let mut q = self.book.of(m);
        q.tools = Some(a.calls.first().is_some_and(|c| c.name == "ready"));
        if q.tools == Some(false) {
            self.book.set(m, &q);
            return (false, "It answers, but it didn't use the tool I gave it, so it can't be Ronin's brain. Pick another model.".into());
        }
        let eyes = about.and_then(|a| a.eyes).unwrap_or_else(|| {
            let red = "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAS0lEQVR42u3PQQkAAAgAsetfWiP4FgYrsKZeS0BAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEDgsqnc8OJg6Ln3AAAAAElFTkSuQmCC";
            let talk = [json!({"role": "user", "content": [{"type": "text", "text": "Which colour fills this picture? Answer with one word."}, {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{red}")}}]})];
            self.say(m, &Ask { system: "Be brief.", talk: &talk, quiet: true, patience: 0, ..ask.clone() }, &mut |_| {}).is_ok_and(|r| r.text.to_lowercase().contains("red"))
        });
        // Asking may have taught it something new.
        q = self.book.of(m);
        (q.eyes, q.tools) = (Some(eyes), Some(true));
        self.book.set(m, &q);
        let mut t = format!("Works{}. {}", if login::who(m).is_some() { String::new() } else { format!(", answers in {ms} ms") }, if eyes { "It can see pictures." } else { "It can't see pictures, so he works from the words on the screen." });
        if let Some(n) = self.room(m).filter(|n| *n < 16_000) {
            t += &format!(" Ollama gives this model room for only {n} tokens, and quietly forgets the rest. Set the context length to 16,000 or more in Ollama's settings.");
        }
        (true, t)
    }
    /// Ollama cuts off a long talk without a word, so its room is worth a look.
    fn room(&self, m: &Mind) -> Option<u64> {
        let u = url::Url::parse(&m.url).ok().filter(|u| u.port() == Some(11434) && mine(m))?.join("/api/ps").ok()?;
        let r = self.agent.get(u.as_str()).config().timeout_global(Some(Duration::from_secs(3))).build().call().ok()?;
        let mut b = vec![];
        r.into_body().into_reader().take(1_000_000).read_to_end(&mut b).ok()?;
        let j: Value = serde_json::from_slice(&b).ok()?;
        let bare = |s: &str| s.trim_end_matches(":latest").to_string();
        j["models"].as_array()?.iter().find(|x| bare(x["model"].as_str().or(x["name"].as_str()).unwrap_or("")) == bare(&m.model))?["context_length"].as_u64()
    }
}
fn config_haste() -> f64 {
    std::env::var("RONIN_HASTE").ok().filter(|_| crate::config::testing()).and_then(|h| h.parse().ok()).unwrap_or(1.0)
}
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub eyes: Option<bool>,
    pub tools: Option<bool>,
}
pub const READY: Tool = Tool { name: "ready", about: "Tells the app that you are ready.", needs: &[], slim: true };

/// The same words again and again.
fn circles(s: &str) -> bool {
    // By letters, not bytes: other scripts take up to four bytes for one.
    let tail = |n: usize| s.char_indices().nth_back(n - 1).map(|(i, _)| &s[i..]);
    let (Some(t), Some(end)) = (tail(5000), tail(150)) else { return false };
    end.chars().collect::<std::collections::HashSet<_>>().len() > 6 && t.matches(end).count() > 5
}
/// The model's thoughts ride along under a name of our own; here they get the name this server knows, or are left out.
fn plain(talk: &[Value], q: &Quirks, short: bool) -> Vec<Value> {
    // Mistral takes only names of nine letters for calls, also for those another brain made earlier.
    let nine = |s: &str| {
        if s.len() == 9 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
            return s.to_string();
        }
        let mut h = s.bytes().fold(14695981039346656037u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
        let mut out = [b'0'; 9];
        for o in out.iter_mut().rev() {
            *o = b"0123456789abcdefghijklmnopqrstuvwxyz"[(h % 36) as usize];
            h /= 36;
        }
        String::from_utf8_lossy(&out).to_string()
    };
    talk.iter()
        .map(|m| {
            let mut m: Map<String, Value> = m.as_object().cloned().unwrap_or_default();
            m.shift_remove("blocks");
            let w = m.shift_remove("why");
            if let (Some(w), Some(f)) = (w, q.why.as_ref().filter(|f| !f.is_empty())) {
                m.insert(f.clone(), w);
            }
            if short {
                if let Some(i) = m.get("tool_call_id").and_then(|i| i.as_str()).map(nine) {
                    m.insert("tool_call_id".into(), json!(i));
                }
                for c in m.get_mut("tool_calls").and_then(|l| l.as_array_mut()).into_iter().flatten() {
                    c["id"] = json!(nine(c["id"].as_str().unwrap_or("")));
                }
            }
            Value::Object(m)
        })
        .collect()
}
/// The same talk in Anthropic's form: tool results belong to the user, and two messages of one side become one.
fn claude(talk: &[Value], q: &Quirks) -> Value {
    let mut out: Vec<(&str, Vec<Value>)> = vec![];
    for m in talk {
        let (role, text) = (m["role"].as_str().unwrap_or("user"), m["content"].as_str().unwrap_or(""));
        let l: Vec<Value> = if role == "tool" {
            vec![json!({"type": "tool_result", "tool_use_id": m["tool_call_id"], "content": if text.is_empty() { "(nothing)" } else { text }})]
        } else if let Some(parts) = m["content"].as_array() {
            parts
                .iter()
                .filter_map(|p| {
                    if let Some(t) = p["text"].as_str() {
                        return Some(json!({"type": "text", "text": t}));
                    }
                    let (kind, data) = p["image_url"]["url"].as_str()?.split_once(";base64,")?;
                    Some(json!({"type": "image", "source": {"type": "base64", "media_type": kind.trim_start_matches("data:"), "data": data}}))
                })
                .collect()
        } else {
            let calls: Vec<Value> = m["tool_calls"].as_array().into_iter().flatten().map(|c| {
                let f = &c["function"];
                let args: Value = serde_json::from_str(f["arguments"].as_str().unwrap_or("")).ok().filter(Value::is_object).unwrap_or(json!({}));
                json!({"type": "tool_use", "id": c["id"], "name": f["name"], "input": args})
            }).collect();
            // Its own pieces go back in the order they came, or it can't use its thoughts again.
            if let Some(b) = m["blocks"].as_array().filter(|_| q.think) {
                b.iter().filter_map(|x| if x["type"] == "tool_use" { calls.iter().find(|c| c["id"] == x["id"]).cloned() } else { Some(x.clone()) }).collect()
            } else {
                let mut l = if text.trim().is_empty() { vec![] } else { vec![json!({"type": "text", "text": text})] };
                l.extend(calls);
                l
            }
        };
        if l.is_empty() {
            continue;
        }
        let side = if role == "assistant" { role } else { "user" };
        match out.last_mut() {
            Some((s, x)) if *s == side => x.extend(l),
            _ => out.push((side, l)),
        }
    }
    out.into_iter().map(|(r, c)| json!({"role": r, "content": c})).collect()
}
fn said(j: &Value) -> Option<String> {
    let o = if j.is_array() { &j[0] } else { j };
    let e = &o["error"];
    let t = e["message"].as_str().or(e.as_str()).or(o["message"].as_str()).map(String::from).or_else(|| (!o["detail"].is_null()).then(|| o["detail"].to_string()))?;
    // OpenRouter keeps what the real company said one level deeper.
    Some(e["metadata"]["raw"].as_str().map_or(t.clone(), |r| format!("{t} {r}")))
}
/// Takes in one piece of an answer in Anthropic's form and gives back the words in it.
fn piece(j: &Value, a: &mut Reply, blocks: &mut BTreeMap<i64, Value>, m: &Mind) -> Result<String, Trouble> {
    let (i, d) = (j["index"].as_i64().unwrap_or(0), &j["delta"]);
    match j["type"].as_str().unwrap_or("") {
        "message_start" => {
            let u = &j["message"]["usage"];
            a.spent = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].iter().filter_map(|k| u[*k].as_u64()).sum();
        }
        "content_block_start" if j["content_block"].is_object() => {
            let mut b = j["content_block"].clone();
            if b["type"] == "tool_use" {
                b["json"] = json!("");
            }
            blocks.insert(i, b);
        }
        "content_block_delta" => {
            let (k, from) = match d["type"].as_str().unwrap_or("") {
                "text_delta" => ("text", "text"),
                "input_json_delta" => ("json", "partial_json"),
                "thinking_delta" => ("thinking", "thinking"),
                "signature_delta" => ("signature", "signature"),
                _ => return Ok(String::new()),
            };
            let s = d[from].as_str().unwrap_or("");
            let b = blocks.entry(i).or_insert_with(|| json!({}));
            match &mut b[k] {
                Value::String(x) => x.push_str(s),
                x => *x = json!(s),
            }
            if k == "text" {
                return Ok(s.into());
            }
        }
        "message_delta" => {
            if let Some(s) = d["stop_reason"].as_str() {
                a.whole = true;
                if s == "refusal" {
                    return Err(Trouble::Declined(m.clone()));
                }
                a.long |= s == "max_tokens" || s == "model_context_window_exceeded";
            }
        }
        _ => {}
    }
    Ok(String::new())
}
/// Every service writes it down in its own way.
fn sees(x: &Value) -> Option<bool> {
    let c = &x["capabilities"];
    if let Some(v) = x["vision"].as_bool().or(c["vision"].as_bool()).or(c["pictures"].as_bool()).or(c["image_input"]["supported"].as_bool()) {
        return Some(v);
    }
    if let Some(l) = x["architecture"]["input_modalities"].as_array().or(x["input_modalities"].as_array()) {
        return Some(l.iter().any(|v| v == "image"));
    }
    x["type"].as_str().filter(|t| ["vlm", "llm"].contains(t)).map(|t| t == "vlm")
}

#[cfg(test)]
mod review {
    use super::*;

    #[test]
    fn requests_have_deadlines() {
        let a = agent(&Stop::default(), 0);
        let t = a.config().timeouts();
        assert!(t.resolve.is_some() && t.send_body.is_some() && t.send_request.is_some());
        assert!(a.config().timeout_per_write().is_some());
    }

    #[test]
    fn broken_events_never_dispatch() {
        let w = Wire::new(Stop::default(), Box::new(|_| None), true);
        let ask = Ask { system: "", talk: &[], tools: &[&READY], quiet: false, words: 20, effort: "", patience: 0, ponder: 0.0 };
        let call = json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"name":"ready","arguments":"{}"}}]}}]});
        for tail in ["data: {\"choices\":", "data: {broken\n\ndata: [DONE]\n\n", "data: [DONE]\n\n"] {
            let r = ureq::http::Response::new(ureq::Body::builder().data(format!("data: {call}\n\n{tail}")));
            let result = w.listen(r, &local::mind(), &ask, 0.0, &mut |_| {});
            if tail.starts_with("data: [DONE]") {
                assert_eq!(result.ok().unwrap().calls.len(), 1);
            } else {
                assert!(result.is_err());
            }
        }
    }

    #[test]
    fn errors_hide_short_keys() {
        let w = Wire::new(Stop::default(), Box::new(|_| Some("abc12".into())), true);
        assert!(!w.scrub("invalid abc12", &local::mind()).contains("abc12"));
    }

    #[test]
    fn headers_status_and_stream_guards() {
        let w = Wire::new(Stop::default(), Box::new(|_| Some("secret".into())), true);
        let http_m = Mind { name: "x".into(), url: "http://example.com/v1".into(), model: "m".into(), kind: "openai".into(), ..Default::default() };
        let ftp_m = Mind { url: "ftp://example.com/v1".into(), ..http_m.clone() };
        let w_nokey = Wire::new(Stop::default(), Box::new(|_| None), true);
        assert!(matches!(w.headers(&http_m), Err(Trouble::BadAddress(_))));
        assert!(matches!(w_nokey.headers(&ftp_m), Err(Trouble::BadAddress(_))));
        assert!(!Trouble::Declined(http_m.clone()).pass_on());
        assert!(spent("quota exceeded"));
        assert!(Trouble::Status(429, "quota exceeded".into(), http_m).say().contains("used up"));

        let ask = Ask { system: "", talk: &[], tools: &[&READY], quiet: false, words: 20, effort: "", patience: 0, ponder: 0.0 };
        // Error object inside SSE stream fails with Trouble::Status.
        let err_sse = "data: {\"error\":{\"code\":429,\"message\":\"slow down\"}}\n\ndata: [DONE]\n\n";
        let r = ureq::http::Response::new(ureq::Body::builder().data(err_sse));
        assert!(matches!(w.listen(r, &local::mind(), &ask, 0.0, &mut |_| {}), Err(Halt::Bad(Trouble::Status(429, _, _)))));

        // Truncated (finish_reason=length) tool call args are not mended.
        let trunc = format!("data: {}\n\n", json!({"choices":[{"finish_reason":"length","delta":{"tool_calls":[{"index":0,"function":{"name":"ready","arguments":"{\"a\":1"}}]}}]}));
        let r = ureq::http::Response::new(ureq::Body::builder().data(trunc));
        let rep = w.listen(r, &local::mind(), &ask, 0.0, &mut |_| {}).ok().unwrap();
        assert_eq!(rep.calls[0].args, "{\"a\":1");

        // Markup tool call is ignored when ask.quiet is true.
        let quiet_ask = Ask { quiet: true, ..ask.clone() };
        let mu = format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"content":"<tool_call>{\"name\":\"ready\",\"arguments\":{}}</tool_call>"}}]}));
        let r = ureq::http::Response::new(ureq::Body::builder().data(mu));
        let rep = w.listen(r, &local::mind(), &quiet_ask, 0.0, &mut |_| {}).ok().unwrap();
        assert!(rep.calls.is_empty());

        // Stream over 64 MB is aborted.
        struct Flood(usize);
        impl std::io::Read for Flood {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0 == 0 { return Ok(0); }
                let n = buf.len().min(self.0);
                buf[..n].fill(b'\n');
                self.0 -= n;
                Ok(n)
            }
        }
        let r = ureq::http::Response::new(ureq::Body::builder().reader(Flood(65_000_000)));
        assert!(matches!(w.listen(r, &local::mind(), &ask, 0.0, &mut |_| {}), Err(Halt::Bad(Trouble::Line(_, msg))) if msg.contains("far too much")));
    }

    #[test]
    fn proxy_only_for_remote_https() {
        if std::env::var_os("RONIN_TEST_WIRE_PROXY").is_none() {
            let ok = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "wire::review::proxy_only_for_remote_https"])
                .env("RONIN_TEST_WIRE_PROXY", "1")
                .env("HTTPS_PROXY", "http://127.0.0.1:9")
                .env("HTTP_PROXY", "http://127.0.0.1:9")
                .env_remove("NO_PROXY").env_remove("no_proxy")
                .status().unwrap().success();
            assert!(ok);
            return;
        }
        let m = |url: &str| Mind { name: "x".into(), url: url.into(), model: "m".into(), kind: "openai".into(), ..Default::default() };
        assert!(Wire::proxy(&m("http://api.example.com/v1")).is_none());
        assert!(Wire::proxy(&m("https://127.0.0.1:8443/v1")).is_none());
        assert!(Wire::proxy(&m("https://api.example.com/v1")).is_some());
    }
}

#[test]
fn review_proxy_cannot_receive_local_requests() {
    if std::env::var_os("RONIN_TEST_PROXY").is_none() {
        assert!(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "wire::review_proxy_cannot_receive_local_requests"])
            .env("RONIN_TEST_PROXY", "1").env("ALL_PROXY", "http://127.0.0.1:9")
            .env("HTTP_PROXY", "http://127.0.0.1:9").env_remove("NO_PROXY").env_remove("no_proxy")
            .status().unwrap().success());
        return;
    }
    let a = agent(&Stop::default(), 0);
    assert!(a.config().proxy().is_none_or(|p| p.is_no_proxy(&"http://127.0.0.1:9999".parse().unwrap())));
}

#[test]
fn review_stop_is_terminal() {
    // read_until and read_to_end silently retry Interrupted forever.
    assert_ne!(stopped().into_io().kind(), std::io::ErrorKind::Interrupted);
}

#[test]
fn review_cut_and_invalid_are_errors() {
    let w = Wire::new(Stop::default(), Box::new(|_| None), true);
    let ask = Ask { system: "", talk: &[], tools: &[], quiet: false, words: 20, effort: "", patience: 0, ponder: 0.0 };
    for (data, expected, reason) in [
        ("data: {\"choices\":[{\"delta\":{\"content\":\"Half\"}}]}\n\n", "Half", "cut"),
        ("data: {not valid json\n\ndata: [DONE]\n\n", "", "invalid"),
    ] {
        let mut shown = String::new();
        let r = ureq::http::Response::new(ureq::Body::builder().data(data));
        let result = w.listen(r, &local::mind(), &ask, 0.0, &mut |s| shown.push_str(s));
        assert_eq!(shown, expected);
        assert!(matches!(result, Err(Halt::Bad(e)) if e.say().contains(reason)), "{reason}");
    }
}

#[test]
fn review_silent_chat_has_one_wait() {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut m = local::mind();
    m.url = format!("http://{}/v1", socket.local_addr().unwrap());
    let mut w = Wire::new(Stop::default(), Box::new(|_| None), true);
    w.haste = 0.0005;
    let server = std::thread::spawn(move || {
        let (_conn, _) = socket.accept().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        socket.set_nonblocking(true).unwrap();
        assert!(socket.accept().is_err(), "a silent chat was repeated");
    });
    let ask = Ask { system: "", talk: &[], tools: &[], quiet: false, words: 20, effort: "", patience: 2, ponder: 0.0 };
    let result = w.say(&m, &ask, &mut |_| {});
    server.join().unwrap();
    assert!(matches!(result, Err(Trouble::Line("slow", _))));
}

#[test]
fn review_busy_slot_wait_is_cancellable() {
    let _busy = local::SLOT.lock().unwrap();
    let stop = Stop::default();
    let w = Wire::new(stop.clone(), Box::new(|_| None), true);
    let timer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        stop.store(true, SeqCst);
    });
    let ask = Ask { system: "", talk: &[], tools: &[], quiet: false, words: 20, effort: "", patience: 0, ponder: 0.0 };
    let result = w.say(&local::mind(), &ask, &mut |_| {});
    timer.join().unwrap();
    assert!(matches!(result, Err(Trouble::Stopped)));
}

#[test]
fn review_circles_are_kept_as_cut_off() {
    let w = Wire::new(Stop::default(), Box::new(|_| None), true);
    let ask = Ask { system: "", talk: &[], tools: &[], quiet: false, words: 20, effort: "", patience: 0, ponder: 0.0 };
    let one = "data: {\"choices\":[{\"delta\":{\"content\":\"the same line again and again\\n\"}}]}\n\n";
    let r = ureq::http::Response::new(ureq::Body::builder().data(one.repeat(900)));
    let a = w.listen(r, &local::mind(), &ask, 0.0, &mut |_| {}).ok().expect("an answer that is kept");
    assert!(a.long && !a.text.is_empty() && a.text.len() < one.len() * 900);
}
#[test]
fn circles_in_any_script() {
    for line in ["the same line again and again\n", "वही पंक्ति बार बार आती है\n", "同じ行が何度も続くだけです。\n", "🙂🙃 noch einmal ja\n"] {
        assert!(circles(&line.repeat(600)), "{line}");
        assert!(!circles(&line.repeat(20)), "{line}");
    }
    assert!(!circles(&(0..3000).map(|i| format!("{i} पंक्ति ")).collect::<String>()));
}
