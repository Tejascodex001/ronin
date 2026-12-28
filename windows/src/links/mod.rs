//! The services you connected, such as Notion or Gmail. Working through a connection is quicker and surer than clicking, but nothing needs one:
//! with none connected the brain doesn't even hear that they exist, and nothing here runs.
mod judge;
pub mod known;
mod peer;
mod program;
mod road;
mod sign;
mod vault;

use crate::desk::Shell;
use crate::text::{first, letters, swap, Args};
use crate::tools::{self, Hands, Tool};
use crate::wire::Stop;
use peer::{Peer, Skill};
use road::{clean, line, Road};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex, MutexGuard};
use url::Url;

/// What can go wrong while talking to a service.
#[derive(Debug, Clone)]
pub enum Snag {
    Text(String),
    /// It wants a sign-in, or more rights: with what its WWW-Authenticate header said.
    Sign(String),
    More(String),
    /// It answered with an error of its own.
    Said(i64, String, Value),
    Status(u16, String),
    Stopped,
}
impl std::fmt::Display for Snag {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Snag::Text(t) => f.write_str(t),
            Snag::Sign(_) => f.write_str("It wants you to sign in."),
            Snag::More(_) => f.write_str("It wants more rights than it was given."),
            Snag::Said(_, t, _) => write!(f, "It answered with an error: {}", clean(t, 300)),
            Snag::Status(c, t) => write!(f, "It answered with error {c}.{}{}", if t.is_empty() { "" } else { " " }, clean(t, 200)),
            Snag::Stopped => f.write_str("Stopped. Nothing was changed."),
        }
    }
}
pub(crate) fn now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs()
}

macro_rules! secret {
    ($($f:ident)*) => {
        /// All that is needed to talk to one service. Empty: there is none.
        #[derive(Clone, Default, PartialEq)]
        pub struct Secret {
            $(pub $f: String,)*
            pub command: Vec<String>,
            pub env: Vec<(String, String)>,
            /// In seconds since 1970. 0: it doesn't say.
            pub expires: u64,
            /// You made the client there yourself.
            pub own: bool,
            /// Where the browser has to come back to. 0: anywhere.
            pub port: u16,
        }
        impl Secret {
            fn json(&self) -> Value {
                let mut m = Map::new();
                $(if !self.$f.is_empty() { m.insert(stringify!($f).into(), json!(self.$f)); })*
                m.insert("more".into(), json!([self.command, self.env, self.expires, self.own, self.port]));
                m.into()
            }
            fn from(v: &Value) -> Option<Secret> {
                let words = |v: &Value| -> Option<Vec<String>> { v.as_array()?.iter().map(|x| x.as_str().map(String::from)).collect() };
                let m = &v["more"];
                Some(Secret {
                    $($f: v[stringify!($f)].as_str().unwrap_or("").into(),)*
                    command: words(&m[0])?,
                    env: m[1].as_array()?.iter().filter_map(|p| Some((p[0].as_str()?.into(), p[1].as_str()?.into()))).collect(),
                    expires: m[2].as_u64()?,
                    own: m[3].as_bool()?,
                    port: m[4].as_u64()? as u16,
                })
            }
        }
    };
}
// `client` is what the service knows Ronin as, `how` how he proves it. `renew` and `revoke` are the addresses for that.
secret!(url token refresh client pass how issuer renew revoke resource scope);
impl Secret {
    /// Everything that must never be seen, in the address too.
    fn hidden(&self) -> Vec<String> {
        let u = Url::parse(&self.url).ok();
        let mut l = vec![self.token.clone(), self.refresh.clone(), self.pass.clone()];
        l.extend(self.env.iter().map(|e| e.1.clone()));
        l.extend(u.iter().flat_map(|u| u.query_pairs().map(|p| p.1.into_owned()).chain(u.path().split('/').filter(|p| p.len() >= 20).map(String::from))));
        l.retain(|s| s.len() >= 8);
        l
    }
    /// A service may repeat a key in what it says. It never gets further than here.
    fn scrub(&self, t: &str) -> String {
        self.hidden().iter().fold(t.to_string(), |t, s| t.replace(s.as_str(), "…"))
    }
    fn tidy(&self, e: Snag) -> Snag {
        if matches!(e, Snag::Stopped) { e } else { Snag::Text(self.scrub(&e.to_string())) }
    }
}
/// What is written down on disk. No address, key or sign-in: those are in the Credential Manager.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub place: String,
    /// What each tool looked like when you agreed to it, and the ones you said no to.
    pub known: Vec<(String, String)>,
    pub refused: Vec<String>,
    /// It wants a new sign-in.
    pub sign: bool,
}
impl Item {
    fn json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "kind": self.kind, "place": self.place, "known": self.known.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<Map<_, _>>(), "refused": self.refused, "sign": self.sign})
    }
    fn from(v: &Value) -> Option<Item> {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let known = v["known"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").into())).collect();
        let refused = v["refused"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
        Some(Item { id: s("id"), name: s("name"), kind: s("kind"), place: s("place"), known, refused, sign: v["sign"] == true }).filter(|i| !i.id.is_empty() && !i.name.is_empty())
    }
    fn agreed(&self, s: &Skill) -> bool {
        self.known.iter().any(|k| k.0 == s.name && k.1 == s.print)
    }
    pub fn can(&self) -> String {
        format!("{} tool{}", self.known.len(), if self.known.len() == 1 { "" } else { "s" })
    }
}
/// What you filled in to connect something.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wish {
    pub kind: String,
    pub name: String,
    pub url: String,
    pub command: String,
    pub key: String,
    pub client: String,
    pub pass: String,
    pub scopes: String,
    pub like: String,
    pub port: u16,
    pub sign: bool,
}
impl Wish {
    pub fn of(k: &known::Known) -> Wish {
        Wish { kind: k.id.into(), name: k.name.into(), url: k.url.into(), scopes: k.scopes.into(), like: k.like.into(), port: if k.fixed { known::PORT } else { 0 }, sign: k.sign, ..Default::default() }
    }
    pub fn from(v: &Value) -> Wish {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        Wish { kind: s("kind"), name: s("name"), url: s("url"), command: s("command"), key: s("key"), client: s("client"), pass: s("pass"), scopes: s("scopes"), like: s("like"), port: 0, sign: v["sign"] == true }
    }
}

#[derive(Default)]
struct Store {
    read: bool,
    items: Vec<Item>,
    peers: HashMap<String, Arc<Peer>>,
}
fn file() -> std::path::PathBuf {
    crate::config::dir().join("connections.json")
}
fn store() -> MutexGuard<'static, Store> {
    static ALL: std::sync::OnceLock<Mutex<Store>> = std::sync::OnceLock::new();
    let mut s = ALL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    // Our own tests of other things have none.
    if !s.read && !cfg!(test) {
        s.read = true;
        if let Ok(t) = std::fs::read_to_string(file()) {
            match serde_json::from_str::<Value>(&t).ok().and_then(|v| v.as_array().map(|l| l.iter().filter_map(Item::from).collect())) {
                Some(l) => s.items = l,
                None => drop(std::fs::rename(file(), file().with_extension(format!("broken-{}", now())))),
            }
        }
    }
    s
}
impl Store {
    fn save(&self) -> Result<(), String> {
        let f = file();
        let new = f.with_extension("new");
        let t = serde_json::to_string_pretty(&self.items.iter().map(Item::json).collect::<Vec<_>>()).unwrap_or_default();
        std::fs::create_dir_all(crate::config::dir()).and_then(|_| std::fs::write(&new, t)).and_then(|_| std::fs::rename(new, f)).map_err(|e| format!("The connection can't be written down: {e}"))
    }
    fn change(&mut self, id: &str, f: impl FnOnce(&mut Item)) {
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id) {
            let was = i.clone();
            f(i);
            if *i != was {
                let _ = self.save();
            }
        }
    }
    /// Names go into the brain's list of tools, so they stay short and plain, and no two are the same.
    fn free(&self, s: &str) -> String {
        let n = swap(&line(s, 60), r"[^\p{L}\p{N}.&'-]+", " ");
        let n = first(n.trim(), 30).trim().to_string();
        let taken = |x: &str| self.items.iter().any(|i| i.name.to_lowercase() == x.to_lowercase());
        if n.is_empty() || !taken(&n) { n } else { (2..).map(|k| format!("{n} {k}")).find(|x| !taken(x)).unwrap_or_default() }
    }
}
pub fn items() -> Vec<Item> {
    store().items.clone()
}
fn item(id: &str) -> Option<Item> {
    store().items.iter().find(|i| i.id == id).cloned()
}
fn change(id: &str, f: impl FnOnce(&mut Item)) {
    store().change(id, f)
}
fn peer(i: &Item, sh: &Arc<dyn Shell>) -> Result<Arc<Peer>, Snag> {
    if let Some(p) = store().peers.get(&i.id) {
        return Ok(p.clone());
    }
    let s = vault::read(sh.as_ref(), &i.id).ok_or(Snag::Sign(String::new()))?;
    let p = Peer::new(&i.id, s, sh.clone());
    p.keep.store(true, SeqCst);
    Ok(store().peers.entry(i.id.clone()).or_insert(p).clone())
}
fn drop_peer(id: &str) {
    let p = store().peers.remove(id);
    if let Some(p) = p {
        p.stop()
    }
}
/// Ends every program at once.
pub fn quit() {
    let l: Vec<_> = store().peers.drain().collect();
    l.iter().for_each(|p| p.1.stop());
}

// Connecting. Only ever by your own hand, never by a brain.

pub fn add(w: &Wish, sh: &Arc<dyn Shell>, stop: &Stop) -> Result<Item, Snag> {
    let text = |s: &str| Snag::Text(s.into());
    let (key, mut s) = (w.key.trim(), Secret::default());
    let place = if !w.command.trim().is_empty() {
        let (env, words) = program::words(w.command.trim()).ok_or(text("I can't read that command. A quote may be missing."))?;
        program::find(&words[0]).ok_or_else(|| Snag::Text(program::missing(&words[0])))?;
        let place = words[0].rsplit(['/', '\\']).next().unwrap_or("").to_string();
        (s.command, s.env) = (words, env);
        place
    } else {
        let t = w.url.trim();
        let u = Url::parse(&if t.contains("://") { t.to_string() } else { format!("https://{t}") }).ok().filter(road::fine).ok_or(text("The address must start with https:// and hold no name, password or #."))?;
        if !key.bytes().all(|b| (33..127).contains(&b)) {
            return Err(text("That key has characters in it that a key can't have. Copy it again."));
        }
        (s.url, s.token, s.port) = (u.to_string(), key.into(), w.port);
        if !w.client.trim().is_empty() {
            (s.client, s.pass, s.own) = (w.client.trim().into(), w.pass.trim().into(), true);
        } else if !w.like.is_empty() {
            if let Some(o) = items().iter().filter(|i| i.kind.starts_with(&w.like)).filter_map(|i| vault::read(sh.as_ref(), &i.id)).find(|o| o.own) {
                (s.client, s.pass, s.issuer, s.own) = (o.client, o.pass, o.issuer, true);
            }
        }
        u.host_str().unwrap_or("").to_string()
    };
    let id = crate::phone::random::<8>().map(|b| crate::phone::hex(&b)).map_err(|e| Snag::Text(e.to_string()))?;
    let road = Road::new(stop);
    let mut signed = false;
    let mut p = Peer::new(&id, s.clone(), sh.clone());
    let r = (|| {
        if w.sign && key.is_empty() {
            p = Peer::new(&id, sign::start(&road, sh.as_ref(), &s, "", &w.scopes)?, sh.clone());
            signed = true;
        }
        match p.list(0, stop) {
            Err(Snag::Sign(_)) if !key.is_empty() => return Err(text("It didn't accept that key.")),
            Err(Snag::Sign(h)) if !signed && !s.url.is_empty() => {
                p = Peer::new(&id, sign::start(&road, sh.as_ref(), &s, &h, &w.scopes)?, sh.clone());
                signed = true;
                p.list(0, stop)?;
            }
            r => r?,
        }
        if stop.load(SeqCst) {
            return Err(Snag::Stopped);
        }
        vault::write(sh.as_ref(), &id, Some(&p.secret())).map_err(Snag::Text)
    })();
    if let Err(e) = r {
        p.stop();
        let x = p.secret();
        if signed && !shared(sh, &x, &id) {
            std::thread::spawn(move || sign::revoke(&Road::new(&Stop::default()), &x));
        }
        return Err(p.secret().tidy(e));
    }
    let mut g = store();
    let name = Some(g.free(&w.name)).filter(|n| !n.is_empty()).unwrap_or_else(|| g.free(&place));
    let i = Item { id: id.clone(), name, kind: w.kind.clone(), place, known: p.skills().iter().map(|s| (s.name.clone(), s.print.clone())).collect(), ..Default::default() };
    p.keep.store(true, SeqCst);
    g.items.push(i.clone());
    if let Err(e) = g.save() {
        g.items.pop();
        drop(g);
        p.stop();
        let _ = vault::write(sh.as_ref(), &id, None);
        return Err(Snag::Text(e));
    }
    g.peers.insert(id, p);
    Ok(i)
}
/// Signs in once more, with the rights it had and any it asked for since.
pub fn again(id: &str, sh: &Arc<dyn Shell>, stop: &Stop) -> Result<(), Snag> {
    let gone = || Snag::Text("That sign-in is gone. Disconnect it and connect it again.".into());
    let i = item(id).ok_or_else(gone)?;
    let s = match store().peers.get(id) {
        Some(p) => Some(p.secret()),
        None => vault::read(sh.as_ref(), id),
    };
    let s = s.ok_or_else(gone)?;
    if s.renew.is_empty() {
        change(id, |i| i.sign = false);
        drop_peer(id);
        return match peer(&i, sh)?.list(0, stop) {
            Err(Snag::Sign(_)) => {
                change(id, |i| i.sign = true);
                Err(Snag::Text("It no longer accepts its key. Disconnect it and connect it again with a new one.".into()))
            }
            r => r.map_err(|e| s.tidy(e)),
        };
    }
    let scopes = known::ALL.iter().find(|k| k.id == i.kind).map_or("", |k| k.scopes);
    let n = sign::start(&Road::new(stop), sh.as_ref(), &s, "", scopes).map_err(|e| s.tidy(e))?;
    vault::write(sh.as_ref(), id, Some(&n)).map_err(Snag::Text)?;
    drop_peer(id);
    change(id, |i| i.sign = false);
    Ok(())
}
/// Is this sign-in's client used by another connection? Google cancels every sign-in of a client at once, so then one of them can't be cancelled alone.
fn shared(sh: &Arc<dyn Shell>, s: &Secret, but: &str) -> bool {
    s.own && items().iter().filter(|i| i.id != but).filter_map(|i| vault::read(sh.as_ref(), &i.id)).any(|o| o.client == s.client && o.issuer == s.issuer)
}
/// Cancels the sign-in at the service when it lets us, and deletes everything here.
pub fn remove(id: &str, sh: &Arc<dyn Shell>) -> Result<String, String> {
    let Some(i) = item(id) else { return Ok("It was gone already.".into()) };
    let s = store().peers.get(id).map(|p| p.secret()).or_else(|| vault::read(sh.as_ref(), id));
    drop_peer(id);
    let share = s.as_ref().is_some_and(|s| shared(sh, s, id));
    // First here, so nothing is left if the service doesn't answer.
    vault::write(sh.as_ref(), id, None)?;
    let mut g = store();
    g.items.retain(|i| i.id != id);
    g.save()?;
    drop(g);
    let Some(s) = s.filter(|s| !s.token.is_empty()) else { return Ok(format!("{} is disconnected.", i.name)) };
    if share {
        return Ok(format!("{} is disconnected and its sign-in deleted from this PC. Another connection uses the same client, so it was not cancelled at {}.", i.name, i.place));
    }
    if !s.issuer.is_empty() && sign::revoke(&Road::new(&Stop::default()), &s) {
        return Ok(format!("{} is disconnected and its sign-in is cancelled.", i.name));
    }
    Ok(format!("{0} is disconnected and its {1} deleted from this PC. To cancel it there too, remove Ronin in {0}'s own settings.", i.name, if s.renew.is_empty() { "key" } else { "sign-in" }))
}
pub fn allow(id: &str) {
    change(id, |i| i.refused.clear())
}

// The two tools for the brain.

/// They name what is connected and nothing else, so the list stays short, and changes only when you connect or disconnect something.
pub fn tools() -> Vec<&'static Tool> {
    static MADE: Mutex<Option<(String, [&'static Tool; 2])>> = Mutex::new(None);
    let mut l: Vec<_> = store().items.iter().map(|i| i.name.clone()).collect();
    if l.is_empty() {
        return vec![];
    }
    l.sort();
    let l = l.join(", ");
    let mut m = MADE.lock().unwrap();
    if m.as_ref().is_none_or(|m| m.0 != l) {
        // Made anew only after a change of yours, so what is left behind stays a few hundred letters.
        let about: &'static str = Box::leak(format!("The user connected these services: {l}. This finds what you can do in them and how. Working through them is quicker and surer than clicking in the app or the browser, so look here first for anything in them.").into_boxed_str());
        let a = Tool { name: "connections", about, needs: &[("words", "string", "A few words for what you want to do, such as: search pages. Leave out to see everything", false), ("service", "string", "Only this service", false)], slim: true };
        let b = Tool { name: "use_connection", about: "Use a tool of a connected service. Look it up with connections first.", needs: &[("service", "string", "The service", true), ("tool", "string", "The exact name of the tool", true), ("arguments", "object", "What the tool needs, as connections describes it", false)], slim: true };
        *m = Some((l, [Box::leak(Box::new(a)), Box::leak(Box::new(b))]));
    }
    m.as_ref().map_or(vec![], |m| m.1.to_vec())
}
/// Whether using this tool of a service changes something there, as far as its name tells.
pub fn acts(tool: &str) -> bool {
    !judge::looks(tool)
}
/// Said by Ronin and not by the service, so it isn't marked as outside text.
fn own(s: impl Into<String>) -> String {
    format!("{}{}", crate::outside::OWN, s.into())
}
fn plain(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
fn named(s: &str) -> Option<Item> {
    let (k, l) = (plain(s), items());
    l.iter().find(|i| plain(&i.name) == k).or_else(|| l.iter().find(|i| letters(&k) > 2 && (plain(&i.name).contains(&k) || k.contains(&plain(&i.name))))).cloned()
}
fn nothing(s: &str) -> String {
    let mut l: Vec<_> = items().into_iter().map(|i| i.name).collect();
    l.sort();
    own(format!("Nothing called {} is connected. Connected: {}.", line(s, 60), if l.is_empty() { "nothing".into() } else { l.join(", ") }))
}
const WHERE: &str = "in the menu at Ronin's icon, under Connections";
fn explain(e: &Snag, i: &Item) -> String {
    let p = store().peers.get(&i.id).cloned();
    match e {
        Snag::Stopped => "Stopped by the user.".into(),
        Snag::Sign(_) => {
            change(&i.id, |i| i.sign = true);
            format!("{} no longer accepts the sign-in. The user can sign in again {WHERE}.", i.name)
        }
        Snag::More(h) => {
            if let (Some(p), Some(w)) = (p, sign::value("scope", h)) {
                let s = p.secret();
                let mut l: Vec<_> = s.scope.split_whitespace().chain(w.split_whitespace()).collect();
                l.sort();
                l.dedup();
                p.want(l.join(" "));
            }
            change(&i.id, |i| i.sign = true);
            format!("{} wants the user to agree to more for this. They can do that {WHERE}, with Sign in again.", i.name)
        }
        e => format!("{}: {}", i.name, p.map_or_else(|| e.to_string(), |p| p.secret().scrub(&e.to_string()))),
    }
}
/// A service that changes what its tools do after you connected it has to be agreed to again. Those you say no to stay away until you allow them.
fn agreed(h: &Hands, i: &Item, all: &[Skill], want: &[&Skill]) -> HashSet<String> {
    let Some(now) = item(&i.id) else { return HashSet::new() };
    let odd: Vec<_> = all.iter().filter(|s| !now.agreed(s) && !now.refused.contains(&s.name)).collect();
    if want.iter().any(|w| odd.iter().any(|o| o.name == w.name)) {
        let is_new = |s: &Skill| !now.known.iter().any(|k| k.0 == s.name);
        let new = odd.iter().filter(|s| is_new(s)).count();
        let mut l = odd.iter().take(8).map(|s| format!("{}: {}\n{}", if is_new(s) { "New" } else { "Changed" }, s.name, line(&s.about, 200))).collect::<Vec<_>>().join("\n\n");
        if odd.len() > 8 {
            l += &format!("\n\nand {} more", odd.len() - 8);
        }
        let what = if new == odd.len() { format!("has {new} new tool{}", if new == 1 { "" } else { "s" }) } else { "changed what its tools do".into() };
        let ok = h.front.confirm(&format!("{} {what}. Use {}?", i.name, if odd.len() == 1 { "it" } else { "them" }), &l, false);
        if h.stop.load(SeqCst) {
            return HashSet::new();
        }
        change(&i.id, |x| {
            for s in &odd {
                if ok {
                    x.known.retain(|k| k.0 != s.name);
                    x.known.push((s.name.clone(), s.print.clone()));
                } else {
                    x.refused.push(s.name.clone());
                }
            }
        });
    }
    let Some(x) = item(&i.id) else { return HashSet::new() };
    all.iter().filter(|s| x.agreed(s) && !x.refused.contains(&s.name)).map(|s| s.name.clone()).collect()
}
fn cut(s: &str, n: usize) -> String {
    let l = letters(s);
    if l > n { format!("{}\n[… cut here: {} more characters. Ask for less, or for the next part.]", first(s, n), l - n) } else { s.into() }
}

pub fn find(h: &mut Hands, a: &Args) -> String {
    let (s, room) = (a.text("service"), h.room.saturating_sub(1500).clamp(1500, 10_500));
    let l = if s.is_empty() { items() } else { named(&s).into_iter().collect() };
    if l.is_empty() {
        return nothing(&s);
    }
    h.front.quiet(&format!("Looking up what {} can do", if l.len() == 1 { l[0].name.as_str() } else { "your connections" }));
    // Side by side, so that one that is slow or gone doesn't hold up the others.
    let jobs: Vec<_> = l.iter().map(|i| {
        let (i, sh, stop) = (i.clone(), h.shell.clone(), h.stop.clone());
        std::thread::spawn(move || peer(&i, &sh).and_then(|p| p.list(600, &stop).map(|_| p.skills())))
    }).collect();
    let (mut all, mut bad) = (vec![], vec![]);
    for (i, j) in l.iter().zip(jobs) {
        match j.join().unwrap_or(Err(Snag::Text("It failed.".into()))) {
            Ok(s) => all.push((i, s)),
            Err(e) => bad.push(explain(&e, i)),
        }
    }
    if h.stop.load(SeqCst) {
        return own("Stopped by the user.");
    }
    let words = judge::words(&a.text("words"));
    let mut hits: Vec<(f64, &Item, &Skill)> = if words.is_empty() { vec![] } else { all.iter().flat_map(|(i, l)| l.iter().map(move |s| (i, s))).map(|(i, s)| (judge::score(s, &words, &i.name), *i, s)).filter(|x| x.0 > 0.0).collect() };
    hits.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.2.name.cmp(&b.2.name)));
    let top = hits.first().map_or(0.0, |x| x.0);
    hits.retain(|x| x.0 * 3.0 >= top);
    hits.truncate(8);
    let ok: HashMap<_, _> = all.iter().map(|(i, l)| (i.id.clone(), agreed(h, i, l, &hits.iter().filter(|x| x.1.id == i.id).map(|x| x.2).collect::<Vec<_>>()))).collect();
    if h.stop.load(SeqCst) {
        return own("Stopped by the user.");
    }
    let tail = if bad.is_empty() { String::new() } else { own(format!("Not available now:\n{}", bad.join("\n"))) };
    let good: Vec<_> = hits.iter().filter(|x| ok[&x.1.id].contains(&x.2.name)).map(|x| format!("service: {}\ntool: {}\n{}\narguments: {}", x.1.name, x.2.name, clean(&x.2.about, 700), judge::shape(&x.2.schema))).collect();
    if !good.is_empty() {
        return format!("{}{tail}", cut(&good.join("\n\n"), room));
    }
    let head = if words.is_empty() { "" } else if hits.is_empty() { "Nothing fits those words. This is everything:\n" } else { "The user said no to what fits. This is the rest:\n" };
    let l: Vec<_> = all.iter().map(|(i, l)| format!("{}: {}", i.name, l.iter().filter(|s| ok[&i.id].contains(&s.name)).map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "))).collect();
    if l.is_empty() {
        return tail;
    }
    format!("{}{}", cut(&format!("{head}{}\n\nAsk again with words to see how one is used.", l.join("\n")), room), tail)
}
pub fn act(h: &mut Hands, a: &Args) -> String {
    let Some(i) = named(&a.text("service")) else { return nothing(&a.text("service")) };
    let Some(args) = judge::args(&a.0) else { return own("The arguments were not valid JSON. Send them again.") };
    if args.to_string().len() > 400_000 {
        return own("Nothing was done: that is too much for one call.");
    }
    let (p, all) = match peer(&i, &h.shell).and_then(|p| p.list(600, &h.stop).map(|_| (p.clone(), p.skills()))) {
        Ok(x) => x,
        Err(e) => return own(tools::failed(explain(&e, &i))),
    };
    let n = a.text("tool");
    let Some(s) = all.iter().find(|s| s.name == n).or_else(|| all.iter().find(|s| plain(&s.name) == plain(&n))) else { return own(tools::failed(format!("{} has no tool with that name. Look it up with connections.", i.name))) };
    if !agreed(h, &i, &all, &[s]).contains(&s.name) {
        return own(if h.stop.load(SeqCst) { "Stopped by the user.".into() } else { format!("Nothing was done: {} changed this tool, and the user said no to it. They can allow it {WHERE}.", i.name) });
    }
    let lost: Vec<_> = s.schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|k| args[*k].is_null()).collect();
    if !lost.is_empty() {
        return own(format!("Nothing was done. Missing: {}. The arguments of {} are {}", line(&lost.join(", "), 300), s.name, clean(&judge::shape(&s.schema), 3000)));
    }
    let x = p.secret();
    let place = if x.command.is_empty() { i.place.clone() } else { format!("a program on this PC: {}", i.place) };
    let serious = judge::serious(s, &args, &i.place);
    if (serious || h.careful() && acts(&s.name)) && !h.front.confirm(&format!("Do this in {}: {}?", i.name, judge::spoken(&s.name)), &judge::card(s, &args, &place), true) {
        return own(if h.stop.load(SeqCst) { "Stopped by the user." } else { tools::NO });
    }
    h.front.step(&format!("Using {}: {}", i.name, judge::spoken(&s.name)));
    let (mut no, mut cant) = (false, false);
    let r = p.call(s, &args, &h.stop, &mut |what, q| {
        if what != "elicitation/create" {
            return None;
        }
        Some(match asked(h, &i, q) {
            Asked::Yes(v) => json!({"action": "accept", "content": v}),
            Asked::No => {
                no = true;
                json!({"action": "decline"})
            }
            Asked::Cant => {
                cant = true;
                json!({"action": "decline"})
            }
        })
    });
    match r {
        Ok(r) => {
            change(&i.id, |i| i.sign = false);
            let (t, wrong) = judge::text(&r);
            let note = if no { own("The user said no to what it asked. Do not try again.") } else if cant { own("It asked the user to fill something in, which Ronin can't show. That part has to be done in the app itself.") } else { String::new() };
            format!("From {}, {}{}:\n{}{note}", i.name, s.name, if wrong { ": it says this did not work" } else { "" }, cut(&p.secret().scrub(&t), h.room.saturating_sub(1200).max(1500)))
        }
        Err(Snag::Stopped) => own("Stopped by the user."),
        Err(_) if no => own(tools::NO),
        Err(e) => {
            // It may have been done even though no answer came. Doing it again could send the same thing twice, so he looks first.
            let unsure = serious && matches!(e, Snag::Text(_) | Snag::Status(..));
            let t = explain(&e, &i);
            own(tools::failed(if unsure { format!("{t}\nI can't tell whether it was done. Check that before you try again.") } else { t }))
        }
    }
}
enum Asked {
    Yes(Value),
    No,
    Cant,
}
/// A service may ask something in the middle of a call, such as "Send this?". You answer, never the brain.
fn asked(h: &Hands, i: &Item, q: &Value) -> Asked {
    let t = clean(q["message"].as_str().unwrap_or(""), 1500);
    let none = Map::new();
    let f = q["requestedSchema"]["properties"].as_object().unwrap_or(&none);
    if q["mode"].as_str().unwrap_or("form") != "form" || t.is_empty() || f.len() > 1 {
        return Asked::Cant;
    }
    let yes = |t: &str, v: Value| if h.front.confirm(&format!("{} asks you something. Yes?", i.name), t, true) { Asked::Yes(v) } else { Asked::No };
    let Some((k, v)) = f.iter().next() else { return yes(&t, json!({})) };
    if v["type"] == "boolean" {
        return yes(&format!("{t}\n{}", line(v["title"].as_str().or(v["description"].as_str()).unwrap_or(""), 300)), json!({k: true}));
    }
    let l: Vec<(String, String)> = match (&v["enum"], &v["oneOf"]) {
        (Value::Array(l), _) => l.iter().filter_map(|x| x.as_str().map(|x| (x.into(), x.into()))).collect(),
        (_, Value::Array(l)) => l.iter().filter_map(|o| o["const"].as_str().map(|c| (c.into(), o["title"].as_str().unwrap_or(c).into()))).collect(),
        _ => vec![],
    };
    if l.is_empty() || l.len() > 30 {
        return Asked::Cant;
    }
    let shown: Vec<_> = l.iter().map(|o| (line(&o.1, 80), String::new())).collect();
    match h.front.choose(&format!("{} asks: {}", i.name, line(&t, 200)), "", &shown).and_then(|n| l.get(n)) {
        Some(o) => Asked::Yes(json!({k: o.0})),
        None => Asked::No,
    }
}
/// For the tests: how long a program may sit unused, and how long a call may take.
pub fn pace(rest: Option<u32>, wait: Option<u32>) {
    if let Some(n) = rest {
        peer::REST.store(n, SeqCst)
    }
    if let Some(n) = wait {
        peer::WAIT.store(n, SeqCst)
    }
}
/// Windows' own store keeps a long sign-in whole, and nothing of it stays behind. For the probe.
pub fn proof(sh: &dyn Shell) -> Result<(), String> {
    let s = Secret { url: "https://a.example/mcp".into(), token: "t".repeat(9000), pass: "ü".into(), ..Default::default() };
    let r = vault::write(sh, "probe", Some(&s)).map(|_| vault::read(sh, "probe").is_some_and(|x| x == s));
    vault::write(sh, "probe", None)?;
    if r? && vault::read(sh, "probe").is_none() { Ok(()) } else { Err("A sign-in did not come back whole.".into()) }
}
/// For the command line: the one with this name.
pub fn id(name: &str) -> String {
    named(name).map_or(String::new(), |i| i.id)
}
#[test]
fn names_are_short_and_plain() {
    let s = Store { items: vec![Item { id: "1".into(), name: "Notes".into(), ..Default::default() }], ..Default::default() };
    assert_eq!((s.free("notes"), s.free("Fake <b>|\n\"system\""), s.free("  ")), ("notes 2".into(), "Fake b system".into(), String::new()));
    let i = Item { id: "a".into(), name: "N".into(), known: vec![("x".into(), "1".into())], refused: vec!["y".into()], sign: true, ..Default::default() };
    assert_eq!(Item::from(&i.json()), Some(i));
    let x = Secret { url: "https://a.example/s/abcdefghijklmnopqrstuvwxyz?k=longenough1".into(), token: "secret-token".into(), pass: "short".into(), ..Default::default() };
    assert_eq!(x.scrub("secret-token short longenough1 abcdefghijklmnopqrstuvwxyz"), "… short … …");
}
