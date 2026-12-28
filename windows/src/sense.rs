//! The quick model: a small model that guesses what a short sentence means when the fixed rules don't know it: "the screen hurts my eyes", "let the third Claude answer". Nothing comes with the app: everybody picks one, or none.
//! It may only do things that are undone with one word: sound, music, screen light, and which brain answers. Everything else goes to the brain as always, and nothing about safety is decided here.
use crate::{address, brain::Brain, config::{Mind, Small}, desk::{Res, Shell}, everyday::Level, fetch, local, quick, served::Served, text::{groups, has, safe, swap}, trail, wire::{self, Stop}};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Ronin Quick, Qwen3 0.6B trained for Ronin, Apache-2.0. Pinned: another file under this name is never used.
const OURS: fetch::File = fetch::File {
    url: "https://huggingface.co/Tejascodex001/ronin-quick-0.6b-GGUF/resolve/4f7dbf13356225f554ce73b37d237164e5a27b10/ronin-quick-0.6b-q8_0.gguf",
    size: 639_446_944,
    sha256: "dce4e1c1fdc06cba9f812c2d2d7cd74405d386af85b7e55a246e6dba1226c965",
};
/// What the settings can ask for.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    Get,
    Leave,
    /// Leave off trying one.
    Stop,
    Remove,
    /// Try this one. The key is for its server.
    Check(Box<Small>, String),
}
/// What the settings hear.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Getting(f64),
    /// It is here, or why not. Empty when you left it off.
    Got(Res<()>),
    Trying(f64),
    /// How it went, and which models the server has. No words: you stopped it.
    Tried(Box<Small>, Option<(bool, String)>, Vec<String>),
}
fn folder() -> PathBuf {
    local::beside("understand")
}
fn ours() -> PathBuf {
    folder().join("ronin-quick.gguf")
}
pub fn here() -> bool {
    std::fs::metadata(ours()).is_ok_and(|m| m.len() == OURS.size)
}
/// The model file it uses. None: a server, or nothing.
fn file(p: &Small) -> Option<PathBuf> {
    match p.from.as_str() {
        "ours" => Some(ours()),
        "file" if !p.file.is_empty() => Some(p.file.clone().into()),
        _ => None,
    }
}
pub fn ready(p: &Small) -> bool {
    match p.from.as_str() {
        "ours" => here() && local::engine_here(),
        "file" => p.sure > 0.0 && local::engine_here() && file(p).is_some_and(|f| f.is_file()),
        "server" => p.sure > 0.0,
        _ => false,
    }
}

// The helper: one program with one model in it.

struct Live {
    served: Served,
    file: PathBuf,
    port: u16,
    key: String,
    used: Instant,
    up: bool,
}
static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// One is being tried out, so none works.
static TRYING: AtomicBool = AtomicBool::new(false);
fn live() -> std::sync::MutexGuard<'static, Option<Live>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn quit() {
    *live() = None;
}
/// After ten quiet minutes it ends and gives its memory back.
fn start(f: &PathBuf) -> Res<()> {
    let mut g = live();
    if let Some(l) = g.as_mut().filter(|l| l.file == *f) {
        if l.served.alive() {
            l.used = Instant::now();
            return Ok(());
        }
    }
    *g = None;
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let key = local::secret();
    let mut a: Vec<String> = ["-m", &f.to_string_lossy(), "--host", "127.0.0.1", "--port", &port.to_string(), "-b", "2048", "-ub", "512", "-np", "1", "-c", "4096", "--offline", "--no-ui", "--no-slots"].map(String::from).into();
    a.extend(local::sums());
    let served = Served::start(&local::server(), &a, &[("LLAMA_API_KEY", &key)])?;
    *g = Some(Live { served, file: f.clone(), port, key: key.clone(), used: Instant::now(), up: false });
    let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));
        let mut g = live();
        match g.as_ref() {
            Some(l) if l.key == key && l.used.elapsed().as_secs() < 600 => {}
            Some(l) if l.key == key => {
                *g = None;
                return;
            }
            _ => return,
        }
    });
    Ok(())
}
fn awake(wait: f64, stop: &Stop) -> bool {
    let t = Instant::now();
    loop {
        let (port, key) = {
            let mut g = live();
            let Some(l) = g.as_mut() else { return false };
            if l.up {
                return true;
            }
            if !l.served.alive() {
                return false;
            }
            (l.port, l.key.clone())
        };
        if post(&format!("http://127.0.0.1:{port}/health"), None, &key, 1.0, stop).1["status"] == "ok" {
            let mut g = live();
            let Some(l) = g.as_mut().filter(|l| l.key == key) else { return false };
            // Another program could have taken the port.
            l.up = l.served.listens(port);
            return l.up;
        }
        if t.elapsed().as_secs_f64() > wait || stop.load(SeqCst) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}
/// 0 instead of a number: no answer came.
fn post(to: &str, b: Option<&Value>, key: &str, wait: f64, stop: &Stop) -> (u16, Value) {
    let a = wire::agent(stop, 0);
    let (auth, wait) = (format!("Bearer {key}"), Some(Duration::from_secs_f64(wait)));
    let r = match b {
        Some(b) => {
            let q = a.post(to).header("content-type", "application/json");
            if key.is_empty() { q } else { q.header("authorization", auth) }.config().timeout_global(wait).build().send(b.to_string())
        }
        None => {
            let q = a.get(to);
            if key.is_empty() { q } else { q.header("authorization", auth) }.config().timeout_global(wait).build().call()
        }
    };
    let Ok(r) = r else { return (0, Value::Null) };
    let code = r.status().as_u16();
    let t = r.into_body().into_with_config().limit(4_000_000).read_to_string();
    t.map_or((0, Value::Null), |t| (code, serde_json::from_str(&t).unwrap_or_default()))
}
/// Where the questions go: the helper on this PC, or your server.
struct To<'a> {
    pick: &'a Small,
    key: &'a str,
    stop: &'a Stop,
}
impl To<'_> {
    fn send(&self, path: &str, b: Option<&Value>, wait: f64) -> (u16, Value) {
        if file(self.pick).is_none() {
            return post(&format!("{}{path}", self.pick.url), b, self.key, wait, self.stop);
        }
        let Some((port, key)) = live().as_mut().map(|l| {
            l.used = Instant::now();
            (l.port, l.key.clone())
        }) else {
            return (0, Value::Null);
        };
        post(&format!("http://127.0.0.1:{port}/v1{path}"), b, &key, wait, self.stop)
    }
    fn start(&self) -> bool {
        file(self.pick).is_none_or(|f| start(&f).map_err(|e| trail::add(&format!("  the small model didn't start: {e}"))).is_ok())
    }
    fn awake(&self, wait: f64) -> bool {
        file(self.pick).is_none() || awake(wait, self.stop)
    }
}
/// Starts the helper, so it is ready when you have finished speaking. What every question begins with is read then too.
pub fn wake(p: &Small, minds: &[Mind]) {
    if TRYING.load(SeqCst) || !ready(p) || file(p).is_none() {
        return;
    }
    let (p, all) = (p.clone(), choices(minds));
    let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
        let fresh = live().is_none();
        let to = To { pick: &p, key: "", stop: &Stop::default() };
        if to.start() && fresh && to.awake(90.0) {
            to.odds("hello", &all, 60.0);
        }
    });
}

// What it means.

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Level(String),
    Media(String),
    Brain(String),
    Brains,
    Usual,
}
impl Act {
    /// The words don't say that the music or the screen is meant.
    fn loose(&self, t: &str) -> bool {
        match self {
            Act::Media(_) => !has(t, r"\b(?:music|songs?|tracks?|tunes?|playlist|podcasts?|album)\b"),
            Act::Level(l) if ["brighter", "dimmer"].contains(&&**l) => !has(t, r"\b(?:screen|display|monitor|brightness|mac|pc|computer|laptop|eyes|room|in here)\b"),
            _ => false,
        }
    }
}
type List = Vec<(String, String)>;
type Fixed = &'static [(&'static str, &'static str)];
// Always in this order, so the same sentence always gets the same answer. The words are those it was trained with.
const LEVELS: Fixed = &[("louder", "turn the sound of the Mac up"), ("quieter", "turn the sound of the Mac down"), ("mute", "no sound at all"), ("unmute", "sound on again"), ("brighter", "the screen brighter"), ("dimmer", "the screen darker")];
const MEDIAS: Fixed = &[("play", "play or go on with the music or video that is on"), ("pause", "pause the music or video that is on"), ("next", "skip to the next song"), ("previous", "back to the song before")];
const LEAVE: Fixed = &[("question", "asks something, or wants to know or compare something, also about songs, sound, screens, Claude or DeepSeek"), ("thing", "change something in a photo, design, web page, project, file or app, not the Mac itself"), ("job", "work to do: find, buy, write, read, send, open, stop, fix, move or mark something"), ("talk", "small talk, thanks, or a sentence that is cut off")];
const NTH: [&str; 5] = ["first", "second", "third", "fourth", "fifth"];
/// The least for any model. For ours it is more: the surest wrong guess on the 94 known sentences was at 86%.
const SURE: f64 = 0.84;
const OURS_SURE: f64 = 0.88;
/// The brains by the names people use for them, with what is written when the name is misheard.
fn brains(minds: &[Mind]) -> List {
    let mut out: List = vec![];
    if minds.len() < 2 {
        return out;
    }
    let mut n = 0;
    let mut add = |k: String, v: String| {
        if !out.iter().any(|o| o.0 == k) {
            out.push((k, v))
        }
    };
    for m in minds {
        if m.kind == "claude" {
            n += 1;
            let k = groups(&m.name, r"\b(\d)\b").and_then(|g| g[1].parse().ok()).unwrap_or(n);
            if (1..=NTH.len()).contains(&k) {
                add(format!("Claude {k}"), format!("the {} Claude answers from now on{}", NTH[k - 1], if n == 1 { ". Claude may be written as \"clot\" or \"cloud\"" } else { "" }))
            }
        } else if has(&format!("{}{}", m.name, m.model), "deep ?seek") {
            add("DeepSeek".into(), "DeepSeek answers from now on. Speech recognition writes it as \"deep sick\", \"dipsik\" or \"deep sea\"".into())
        } else {
            add(m.name.clone(), format!("{} answers from now on", m.name))
        }
    }
    add("list".into(), "another AI model or brain should answer, not said which".into());
    add("usual".into(), "back to the usual, normal brain".into());
    out
}
fn own(l: Fixed) -> impl Iterator<Item = (String, String)> {
    l.iter().map(|x| (x.0.to_string(), x.1.to_string()))
}
/// More than 26 choices is more than some servers take, and there are 26 letters.
fn choices(minds: &[Mind]) -> List {
    let room = 26 - LEVELS.len() - MEDIAS.len() - LEAVE.len();
    own(LEVELS).chain(own(MEDIAS)).chain(brains(minds).into_iter().take(room)).chain(own(LEAVE)).collect()
}
impl To<'_> {
    /// How likely each choice is. Decision models answer that directly, and llama.cpp, vLLM and Ollama all take the same question. A chat model picks a letter, and the server says how likely each letter was.
    fn odds(&self, t: &str, all: &List, wait: f64) -> (Option<Vec<(String, f64)>>, u16) {
        let name = |mut b: Value| {
            if !self.pick.model.is_empty() {
                b["model"] = json!(self.pick.model);
            }
            b
        };
        if !self.pick.chat && self.pick.from != "ours" {
            let l: serde_json::Map<String, Value> = all.iter().map(|x| (x.0.clone(), json!(x.1))).collect();
            let (code, r) = self.send("/systemone", Some(&name(json!({"state": {"user said": t}, "questions": {"a": {"type": "choice", "instructions": "What does the user want the assistant on their Mac to do right now?", "criteria": l}}}))), wait);
            let p = r["answers"]["a"]["probabilities"].as_object().map(|p| p.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect());
            return (p, code);
        }
        let letter = |i: usize| ((b'A' + i as u8) as char).to_string();
        let l: Vec<String> = all.iter().enumerate().map(|(i, x)| format!("{}: {} - {}", letter(i), x.0, x.1)).collect();
        let ask = format!("Somebody says one sentence to the assistant on their Mac. What should the assistant do?\nA complaint asks for the opposite: too loud means quieter, too dark means brighter.\nA question, or work on a file, a page or a message, is none of the quick things.\n\n{}\n\nThe sentence: \"{t}\"\n\nAnswer with one letter only.", l.join("\n"));
        let (code, r) = self.send("/chat/completions", Some(&name(json!({"messages": [{"role": "user", "content": ask}], "max_tokens": 1, "temperature": 0, "logprobs": true, "top_logprobs": 20, "chat_template_kwargs": {"enable_thinking": false}}))), wait);
        let Some(first) = r["choices"][0]["logprobs"]["content"][0]["top_logprobs"].as_array() else { return (None, code) };
        let mut p: Vec<(String, f64)> = all.iter().map(|x| (x.0.clone(), 0.0)).collect();
        for x in first {
            let k = x["token"].as_str().unwrap_or("").trim();
            if let (Some(i), Some(l)) = ((0..all.len()).find(|&i| letter(i) == k), x["logprob"].as_f64()) {
                p[i].1 += l.exp();
            }
        }
        (Some(p), code)
    }
    /// What it takes the sentence for, however sure it is. None when that is nothing quick, or no answer came.
    fn guess(&self, raw: &str, minds: &[Mind], wait: f64) -> Option<(Act, f64)> {
        let t = swap(&swap(&raw.to_lowercase(), "[.!?,]+", " "), r"\s+", " ");
        let t = t.trim();
        let p = self.odds(t, &choices(minds), wait).0?;
        // The first of the best, as the list has it.
        let c = p.iter().fold(None, |a: Option<&(String, f64)>, x| if a.is_some_and(|a| a.1 >= x.1) { a } else { Some(x) })?;
        if LEAVE.iter().any(|l| l.0 == c.0) {
            return None;
        }
        stands(&c.0, t, self.pick.from == "ours").map(|a| (a, c.1))
    }
}
/// None when it is anything else, when it isn't sure, or when the model isn't ready: then the brain takes it as always.
fn read(raw: &str, minds: &[Mind], p: &Small, key: &str, stop: &Stop, wait: f64) -> Option<(Act, f64)> {
    let n = raw.split_whitespace().count();
    if TRYING.load(SeqCst) || !ready(p) || !(2..16).contains(&n) || raw.contains('\n') {
        return None;
    }
    let to = To { pick: p, key, stop };
    let a = if to.start() && to.awake(wait) { to.guess(raw, minds, 2.0)? } else { return None };
    (a.1 >= if p.from == "ours" { OURS_SURE } else { p.sure.max(SURE) }).then_some(a)
}
const PLAIN: &str = "a an the this that these it its is my me i im you we us he to on off of for from in at with and or but so not no dont do does did can could would will want wanna like liked love let lets please ok okay hey ronin now again more another other one ones different next previous last before first back then here there just only really go going get give put turn keep make start stop hold pause halt freeze play playing plays run resume continue skip jump change switch hear second moment minute while bit little sec music song songs track tracks video videos movie film playlist audio sound man bro dude yeah yes";
/// The model is quick to see a brightness in every "bright". These plain checks on the words catch that. Ours learned from thousands of sentences what is not meant for the PC, so it needs fewer of them.
fn stands(c: &str, t: &str, trained: bool) -> Option<Act> {
    if has(t, r"^(?:what|which|who|whose|when|where|how|why (?!is it (?:muted|so (?:loud|quiet|dark|bright)))|is|are|was|were|did|does|do you|compare|find|buy|write|explain|open|tell|read|add|fix|send|translate|log)\b") {
        return None;
    }
    let (sound, media) = (LEVELS.iter().any(|l| l.0 == c), MEDIAS.iter().any(|l| l.0 == c));
    let done = || Some(if media { Act::Media(c.into()) } else { Act::Level(c.into()) });
    if (sound || media) && trained {
        // Not now, or on some other thing than this PC: the brain takes it.
        if has(t, r"\b(?:later|tomorrow|tonight|next time|from next|eventually|some ?day|usually|always|until|till|unless|if|remind|every|schedule|timer|at (?:\d|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|noon|midnight)|in (?:\w+ ){1,3}(?:minutes?|hours?|seconds?)|(?:when|once|after|before|as soon as) (?:i|we|he|she|they|you|my|the|it) (?!(?:one|song|track|tune|last|previous)\b))\b")
            || has(t, r"\b(?:photos?|pictures?|images?|logo|design|figma|pages?|site|website|tabs?|apps?|projects?|files?|folder|documents?|slides?|deck|title|header|heading|hero|section|buttons?|slider|toggle|icon|theme|css|code|config|repo|commit|tests?|server|container|build|download|upload|recording|recoding|record|zoom|teams|slack|meetings?|notifications?|reminders?|alarms?|phone|tv|television|radio|lamps?|lights|bulb|fan|keyboard|mail|emails?|messages?|subscription|named|called|spotify|youtube|netflix|apple|browser|window)\b")
            || media && has(t, r"\b(?:close|quit|open|launch|install|find|search|look for|add|delete|remove|save|send|share|buy|by|some|any|new|make|create|write|loop|shuffle)\b")
        {
            return None;
        }
        return done();
    }
    if sound || media {
        // "The brightness of the photo", "the volume in the design": that is some other thing.
        if has(t, r"\b(?:of|in|on|from|for|at) (?:the |my |a |our |this |that )?(?!(?:\w+ )?(?:screen|display|mac|pc|computer|sound|volume|music|song|track|video|playlist|audio|light|brightness|bit|little|moment|second|while|now|minute)\b|(?:here|now|from|it|again|the last|before)\b)\w+") {
            return None;
        }
        // One word more than these, such as "recording", "close", "Apple" or a name, and something else is meant.
        let plain: Vec<&str> = PLAIN.split(' ').collect();
        if media && !(has(t, r"\b(?:music|songs?|tracks?|videos?|movie|film|playlist|audio|sound|playing|it|that|this)\b") && t.split_whitespace().all(|w| plain.contains(&w))) {
            return None;
        }
        return done();
    }
    match c {
        "list" => return Some(Act::Brains),
        "usual" => return Some(Act::Usual),
        _ => {}
    }
    // A name it did not hear is a guess, so you get the list.
    let nth = [("Claude 1", "1|one|won|first"), ("Claude 2", "2|two|to|too|second"), ("Claude 3", "3|three|tree|third"), ("Claude 4", "4|four|for|fourth"), ("Claude 5", "5|five|fifth")];
    let name = match nth.iter().find(|n| n.0 == c) {
        Some(n) => format!(r"\b(?:{})\b", n.1),
        None if c == "DeepSeek" => r"\b(?:deep|dip|deap)".into(),
        None => format!(r"\b{}", safe(c.split_whitespace().next().unwrap_or(""))),
    };
    Some(if has(t, &name) { Act::Brain(c.into()) } else { Act::Brains })
}

// What comes of it.

static GUESSED: Mutex<Option<Instant>> = Mutex::new(None);
/// Wrong guesses are written down, so they can be found later.
pub fn doubt(t: &str) {
    let mut g = GUESSED.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_some_and(|g| g.elapsed().as_secs() < 20) && has(t, r"^(?:no|not|wrong|undo|i (?:said|did ?n.?t|meant?)|that.?s not|why did)\b") {
        trail::add(&format!("  the small model may have guessed wrong: {}", crate::text::first(t, 100)));
        *g = None;
    }
}
/// What the small model understood, done at once.
pub fn act(b: &mut Brain, t: &str) -> Option<String> {
    let (p, minds) = (b.hands.config.small.clone(), b.hands.config.minds.clone());
    if !ready(&p) {
        return None;
    }
    let key = key(&*b.hands.shell, &p.url).filter(|_| p.from == "server").unwrap_or_default();
    let (a, sure) = read(t, &minds, &p, &key, &b.hands.stop.clone(), if crate::config::testing() { 20.0 } else { 1.0 })?;
    if b.hands.stop.load(SeqCst) {
        return None;
    }
    // The small model hears one sentence and not the talk before it. What "it" is, only the brain knows.
    if b.in_hand() && a.loose(t) {
        trail::add(&format!("  the small model took it for {a:?}, but it may mean the work just done, so the brain takes it"));
        return None;
    }
    trail::add(&format!("  understood by the small model ({}%): {a:?}", (sure * 100.0) as u32));
    *GUESSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    let mut deed = |d| quick::does(&mut b.hands, d);
    match &a {
        Act::Level(w) => match w.as_str() {
            "mute" | "unmute" => deed(quick::Deed::Tool("set_volume", json!({"mute": w == "mute"}))),
            _ => deed(quick::Deed::Level(["brighter", "dimmer"].contains(&&**w), Level::By(if ["brighter", "louder"].contains(&&**w) { 15 } else { -15 }))),
        },
        Act::Media(w) => deed(quick::Deed::Media(MEDIAS.iter().find(|m| m.0 == w)?.0)),
        // The first Claude is often called only Claude.
        Act::Brain(n) => {
            let n = minds.iter().find(|m| m.name.eq_ignore_ascii_case(n)).or_else(|| minds.iter().find(|m| n == "Claude 1" && m.kind == "claude")).map_or(n, |m| &m.name);
            b.turn(&format!("switch to {n}")).0
        }
        Act::Brains => b.turn("switch the model").0,
        Act::Usual => b.turn("switch back").0,
    }
}

// Trying one.

/// The key for a server with a small model. It belongs to that address and goes nowhere else.
fn lock(u: &str) -> Option<String> {
    address::tidy(u).filter(|u| address::may_carry_key(u)).map(|u| format!("small model server {}", address::host(&u)))
}
pub fn key(s: &dyn Shell, u: &str) -> Option<String> {
    lock(u).and_then(|n| s.key(&n)).filter(|k| !k.is_empty())
}
/// An empty one takes the old key away.
pub fn set_key(s: &dyn Shell, u: &str, k: &str) -> Res<()> {
    address::tidy(u).ok_or("That is not an address I can use.")?;
    s.set_key(&lock(u).ok_or(address::REFUSED)?, Some(k.trim()).filter(|k| !k.is_empty()))
}
/// Whether a model of yours is good enough. It gets sentences whose meaning is known. One that is surely wrong is worse than none, so how sure it must be comes from its own mistakes.
pub fn check(p: &Small, key: &str, stop: &Stop, tell: &dyn Fn(f64)) -> (Small, Option<(bool, String)>, Vec<String>) {
    if TRYING.swap(true, SeqCst) {
        return (p.clone(), None, vec![]);
    }
    let (mut q, mut models) = (Small { sure: 0.0, chat: false, ..p.clone() }, vec![]);
    let r = attempt(&mut q, key, stop, tell, &mut models);
    quit();
    TRYING.store(false, SeqCst);
    if stop.load(SeqCst) {
        return (p.clone(), None, models);
    }
    if r.is_err() {
        q.sure = 0.0;
    }
    (q, Some(r.map_or_else(|e| (false, e), |t| (true, t))), models)
}
fn attempt(p: &mut Small, key: &str, stop: &Stop, tell: &dyn Fn(f64), models: &mut Vec<String>) -> Res<String> {
    if p.from == "file" {
        use std::io::Read;
        let mut f = std::fs::File::open(&p.file).map_err(|_| "I can't open that file.")?;
        let mut head = [0; 4];
        if f.read_exact(&mut head).is_err() || head != *b"GGUF" {
            return Err("That is not a GGUF file, the kind I can open.".into());
        }
        let all = crate::pc::now().memory;
        if all > 0 && f.metadata().map_or(0, |m| m.len()) >= all / 2 {
            return Err("That model is too big for this PC. It would take more than half of the memory.".into());
        }
        local::get_engine(stop)?;
    } else {
        p.url = address::tidy(&p.url).ok_or("That is not an address I can use.")?;
        if !address::may_carry_key(&p.url) {
            return Err("What you say would travel there unprotected. Use an https address, or a computer in your own network or Tailscale.".into());
        }
    }
    let to = |p: &Small, f: &mut dyn FnMut(&To)| f(&To { pick: p, key, stop });
    let up = |p: &Small, no: &str| {
        let mut ok = false;
        to(p, &mut |t| ok = t.start() && t.awake(90.0));
        ok.then_some(()).ok_or(no.to_string())
    };
    up(p, "The helper can't open this model. Maybe it is damaged, only a part, or of a kind it doesn't know.")?;
    if p.from == "server" {
        let mut l = (0, Value::Null);
        to(p, &mut |t| l = t.send("/models", None, 8.0));
        *models = l.1["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(String::from)).collect();
        if l.0 == 401 || l.0 == 403 {
            return Err("The server wants a key, or doesn't accept this one.".into());
        }
        if p.model.is_empty() {
            match &models[..] {
                [] => {}
                [one] => p.model = one.clone(),
                l => return Err(format!("There are {} models on that server. Pick one.", l.len())),
            }
        }
    }
    let few: List = [("yes", "it is a greeting"), ("no", "it is not a greeting")].map(|x| (x.0.into(), x.1.into())).into();
    let mut a = (None, 0);
    to(p, &mut |t| a = t.odds("good morning", &few, 60.0));
    if a.0.is_none() && a.1 != 401 && a.1 != 403 {
        p.chat = true;
        up(p, "The helper stopped.")?;
        to(p, &mut |t| a = t.odds("good morning", &few, 60.0));
    }
    if a.0.is_none() {
        return Err(match a.1 {
            0 => "Nobody answers at that address.".into(),
            401 | 403 => "The server wants a key, or doesn't accept this one.".into(),
            200 => "This server doesn't say how sure its model is, so I can't rely on it. llama.cpp, vLLM and Ollama do.".into(),
            300..=399 => "The server sends me on to another address. Type that one instead.".into(),
            404 => "That server doesn't have this model, or no model service at that address.".into(),
            429 => "The server is busy, or your limit there is reached.".into(),
            n => format!("The server answered with error {n}."),
        });
    }
    let minds = pretend();
    let mut l: Vec<(&str, &str)> = KNOWN.iter().flat_map(|k| k.1.iter().map(|t| (k.0, *t))).collect();
    l.sort_by_key(|x| x.1);
    let (mut times, mut good, mut bad) = (vec![], vec![], 0f64);
    let middle = |t: &[f64]| {
        let mut t = t.to_vec();
        t.sort_by(f64::total_cmp);
        t[t.len() / 2]
    };
    for (i, (want, t)) in l.iter().enumerate() {
        if stop.load(SeqCst) {
            return Err(String::new());
        }
        let (t0, mut r) = (Instant::now(), None);
        to(p, &mut |x| r = x.guess(t, &minds, 5.0));
        times.push(t0.elapsed().as_secs_f64());
        tell((i + 1) as f64 / l.len() as f64);
        if let Some((a, sure)) = r {
            let n = match &a {
                Act::Level(x) | Act::Media(x) | Act::Brain(x) => x,
                Act::Brains => "list",
                Act::Usual => "usual",
            };
            if n == *want {
                good.push(sure)
            } else if n != "list" || *want == "other" {
                // The list instead of a name only asks once more.
                bad = bad.max(sure)
            }
        }
        if i == 9 && middle(&times) > 1.5 {
            return Err(format!("It works, but takes {:.1} seconds for a sentence. That is no quicker than asking a brain.", middle(&times)));
        }
    }
    let all = l.iter().filter(|x| x.0 != "other").count();
    p.sure = SURE.max(bad + 0.02);
    let n = good.iter().filter(|g| **g >= p.sure).count();
    if p.sure > 0.97 {
        return Err(format!("It isn't good enough: it was {}% sure of a wrong answer. Everything goes to the brain, as before.", (bad * 100.0) as u32));
    }
    if n * 4 < all {
        return Err(format!("It isn't good enough: it was sure of only {n} of {all} quick sentences. Everything goes to the brain, as before."));
    }
    Ok(format!("Good enough. It understood {n} of {all} quick sentences and got none wrong, in about {:.1} seconds each. The others go to the brain.", middle(&times).max(0.1)))
}
/// Made-up brains, so the test is the same everywhere.
fn pretend() -> Vec<Mind> {
    let m = |n: &str, k: &str| Mind { name: n.into(), url: "http://localhost:1/v1".into(), kind: k.into(), ..Default::default() };
    vec![m("DeepSeek", "openai"), m("Claude 1", "claude"), m("Claude 2", "claude"), m("Claude 3", "claude")]
}
/// The known sentences as ours reads them now, for the tests: right, wrong, the surest wrong one and the seconds in the middle.
pub fn exam(p: &Small, tell: &dyn Fn(&str)) -> (usize, usize) {
    let (stop, minds) = (Stop::default(), pretend());
    let to = To { pick: p, key: "", stop: &stop };
    let up = to.start() && to.awake(90.0);
    tell(&format!("ready: {} up: {up}", ready(p)));
    to.odds("hello", &choices(&minds), 60.0);
    let (mut right, mut wrong) = (0, 0);
    for (want, l) in KNOWN {
        for t in *l {
            let t0 = Instant::now();
            let r = read(t, &minds, p, "", &stop, 20.0);
            let n = r.as_ref().map(|r| match &r.0 { Act::Level(x) | Act::Media(x) | Act::Brain(x) => x.clone(), Act::Brains => "list".into(), Act::Usual => "usual".into() });
            let ok = n.as_deref() == Some(want) || n.is_none() && *want == "other";
            right += ok as usize;
            wrong += (n.is_some() && !ok) as usize;
            tell(&format!("{}\t{want}\t{}\t{}\t{t}", t0.elapsed().as_millis(), n.unwrap_or("-".into()), r.map_or(0, |r| (r.1 * 100.0) as u32)));
        }
    }
    quit();
    (right, wrong)
}
/// The same as on the Mac. Only for trying a model, not for training one.
const KNOWN: &[(&str, &[&str])] = &[
        ("louder", &["make it a bit louder", "i cant hear anything turn it up", "pump up the sound", "the video is too quiet"]),
        ("quieter", &["its too loud", "bring the sound down a little", "make it softer", "my ears hurt turn that down"]),
        ("mute", &["kill the sound", "make the mac silent", "no sound please", "shut the audio off"]),
        ("unmute", &["bring the sound back", "turn the sound on again", "take it off mute"]),
        ("brighter", &["i can hardly see the screen its so dark", "make the screen brighter", "more light on the display"]),
        ("dimmer", &["its too bright man", "the screen is hurting my eyes", "make the display darker"]),
        ("play", &["go on with the music", "start the song again", "resume the music"]),
        ("pause", &["hold the music", "stop the song for a second", "can you pause that video"]),
        ("next", &["skip this song", "i dont like this track give me another", "jump to the next one in the playlist"]),
        ("previous", &["play the last song again", "go one song back", "the track before this one please"]),
        ("DeepSeek", &["go to dipsik", "i dont want claude any more give me deep sick", "from here on i want to talk with deep seek", "not claude two the deep seek one", "deep seek should answer now"]),
        ("Claude 1", &["the first claude please", "let claude number one answer", "i want claude one back"]),
        ("Claude 2", &["let clot two do it from now on", "use the second claude account", "clawed two should take over"]),
        ("Claude 3", &["put me on cloud three", "i dont want deep seek use claude three", "get me the third claude"]),
        ("list", &["i told you to use the other model right", "no not this one the other brain", "some other brain please", "i want a different model"]),
        ("usual", &["back to the normal model please", "go back to the brain we had before", "your normal brain is fine again"]),
        ("other", &["which model are you", "what does claude cost per month", "open the claude website", "is deep seek better than claude at rust", "what do you think of deep seek", "how loud is a jet engine", "write a song about rain", "which song is this", "find me a brighter lamp under two thousand rupees", "add dark mode to the dashboard project", "the login page crashes when the password is empty fix it", "go through my mails and tell me which ones need a reply", "open whats app", "whats the time now", "how are you doing today", "tell me a joke", "wake me in twenty minutes", "mute the notifications from the team channel for a day", "pause the download", "stop the docker container", "play chess with me", "skip the intro of my talk and read the second part", "go back to the last page", "the next meeting is when", "able try", "hmm", "and then the", "can you please", "take the notes of todays meeting and make a list", "ask claude code in my terminal what it is doing", "compare claude two and claude three on speed", "turn the brightness of the photo up a little", "make the title louder in the design", "how do i change the model in t3 code", "change the model in the config file to sonnet", "did you switch", "send the deep seek paper to ravi", "summarise the deep seek paper", "pause my subscription", "make the background darker on the home page"]),
];

// Getting it.

pub fn get(stop: &Stop, tell: &dyn Fn(f64)) -> Res<()> {
    local::get_engine(stop)?;
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    let mut last = Instant::now() - Duration::from_secs(9);
    fetch::get(&OURS, &ours(), stop, &mut |n| {
        if last.elapsed().as_millis() > 400 {
            last = Instant::now();
            tell(n as f64 / OURS.size as f64);
        }
    })
}
pub fn remove() {
    quit();
    let _ = std::fs::remove_dir_all(folder());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_the_words_allow() {
        let s = |c: &str, t: &str, ours| stands(c, t, ours);
        assert_eq!(s("dimmer", "the screen is hurting my eyes", true), Some(Act::Level("dimmer".into())));
        for (c, t) in [("brighter", "turn the brightness of the photo up a little"), ("pause", "pause the download"), ("louder", "make the title louder in the design"), ("next", "what is the next song"), ("mute", "mute it in ten minutes"), ("play", "play some music by queen")] {
            assert_eq!(s(c, t, true), None, "{t}");
        }
        assert_eq!(s("pause", "hold the music", false), Some(Act::Media("pause".into())));
        assert_eq!(s("pause", "pause the recording", false), None);
        assert_eq!(s("Claude 2", "let clot two do it from now on", true), Some(Act::Brain("Claude 2".into())));
        assert_eq!(s("Claude 2", "let the other one do it", true), Some(Act::Brains));
        assert_eq!((s("list", "some other brain please", true), s("usual", "back to normal", true)), (Some(Act::Brains), Some(Act::Usual)));
    }
    #[test]
    fn every_known_sentence_may_stand() {
        // The checks on the words must not stand in the way of what a model gets right.
        let n: Vec<_> = KNOWN.iter().filter(|k| k.0 != "other").flat_map(|k| k.1.iter().map(|t| (k.0, *t))).filter(|(c, t)| stands(c, t, true).is_none()).collect();
        assert!(n.is_empty(), "{n:?}");
        assert_eq!(KNOWN.iter().map(|k| k.1.len()).sum::<usize>(), 94);
    }
    #[test]
    fn who_can_answer() {
        let l = brains(&pretend());
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["DeepSeek", "Claude 1", "Claude 2", "Claude 3", "list", "usual"]);
        assert!(brains(&pretend()[..1]).is_empty() && l[1].1.contains("clot") && !l[2].1.contains("clot"));
        let many: Vec<Mind> = (0..40).map(|i| Mind { name: format!("B{i}"), ..Default::default() }).collect();
        assert!(choices(&many).len() == 26 && choices(&many)[25].0 == "talk");
        assert!(Act::Media("next".into()).loose("next one") && !Act::Media("next".into()).loose("next song") && !Act::Level("louder".into()).loose("more"));
    }
    #[test]
    fn a_server_is_tried_and_used() {
        use std::io::{BufRead, BufReader, Read, Write};
        let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = sock.local_addr().unwrap().port();
        // It knows the letter for every known sentence, but answers only as a chat model.
        std::thread::spawn(move || for c in sock.incoming().flatten() {
            std::thread::spawn(move || {
                let mut r = BufReader::new(c.try_clone().unwrap());
                let (mut c, mut len, mut line, mut head) = (c, 0usize, String::new(), String::new());
                while r.read_line(&mut line).unwrap_or(0) > 2 {
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") { len = v.trim().parse().unwrap_or(0) }
                    if head.is_empty() { head = line.clone() }
                    line.clear();
                }
                let mut b = vec![0; len];
                let _ = r.read_exact(&mut b);
                let ask = serde_json::from_slice::<Value>(&b).unwrap_or_default()["messages"][0]["content"].as_str().unwrap_or("").to_string();
                let said = groups(&ask, "The sentence: \"(.*)\"").map_or(String::new(), |g| g[1].clone());
                let want = KNOWN.iter().find(|k| k.1.contains(&&*said)).map_or("other", |k| k.0);
                let letter = groups(&ask, &format!("(?m)^([A-Z]): {} - ", if want == "other" { "talk" } else { want })).map_or("A".into(), |g| g[1].clone());
                let (code, out) = if head.contains("/models") { (200, json!({"data": [{"id": "tiny"}]})) } else if head.contains("/chat/") { (200, json!({"choices": [{"logprobs": {"content": [{"top_logprobs": [{"token": letter, "logprob": -0.01}]}]}}]})) } else { (404, json!({})) };
                let out = out.to_string();
                let _ = c.write_all(format!("HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()).as_bytes());
            });
        });
        let p = Small { from: "server".into(), url: format!("http://127.0.0.1:{port}"), ..Default::default() };
        let (q, v, models) = check(&p, "", &Stop::default(), &|_| {});
        let v = v.unwrap();
        assert!(v.0 && v.1.starts_with("Good enough.") && q.chat && q.sure == SURE && q.model == "tiny" && q.url.ends_with("/v1") && models == ["tiny"], "{v:?} {q:?}");
        assert_eq!(read("the screen is hurting my eyes", &pretend(), &q, "", &Stop::default(), 1.0).unwrap().0, Act::Level("dimmer".into()));
        assert_eq!(read("tell me a joke", &pretend(), &q, "", &Stop::default(), 1.0), None);
        let (q, v, _) = check(&Small { from: "server".into(), url: "http://127.0.0.1:1".into(), ..Default::default() }, "", &Stop::default(), &|_| {});
        assert_eq!((q.sure, v), (0.0, Some((false, "Nobody answers at that address.".into()))));
    }
}
