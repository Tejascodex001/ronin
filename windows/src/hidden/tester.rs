//! Tries out a web page the way a person does: opens it, clicks, types, and tells every mistake the page itself reports.
use super::{site, wall, Page, STOPPED};
use crate::text::{first, has, Args};
use crate::tools::{Hands, NO};
use crate::{paths, servers};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

/// So long an open page waits for the next step. A browser takes much memory.
const REST: Duration = Duration::from_secs(300);

/// What stays between two calls.
#[derive(Clone, Default)]
pub struct Tester {
    page: Arc<Mutex<(Option<Page>, u64)>>,
    /// Places inside your network that you said yes to.
    pub agreed: HashSet<String>,
}
impl Tester {
    pub fn close(&mut self) {
        self.agreed.clear();
        self.page.lock().unwrap_or_else(|e| e.into_inner()).0 = None;
    }
    fn put(&self, p: Page) {
        if p.stuck() {
            return;
        }
        let n = {
            let mut l = self.page.lock().unwrap();
            *l = (Some(p), l.1 + 1);
            l.1
        };
        let w = Arc::downgrade(&self.page);
        let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || {
            std::thread::sleep(REST);
            if let Some(l) = w.upgrade() {
                let mut l = l.lock().unwrap_or_else(|e| e.into_inner());
                if l.1 == n {
                    l.0 = None;
                }
            }
        });
    }
}

pub fn place(u: &Url) -> String {
    format!("{}:{}", u.host_str().unwrap_or("").to_lowercase(), u.port_or_known_default().unwrap_or(0))
}
fn home(u: &Url, agreed: &HashSet<String>) -> bool {
    u.scheme() == "file" || servers::mine(u) || agreed.contains(&place(u))
}
/// Where a page may go by itself.
fn way(p: &Page, u: &Url, form: bool) -> Result<(), String> {
    match u.scheme() {
        "about" | "blob" | "data" => return Ok(()),
        "file" => return if p.inside(u) { Ok(()) } else { Err(String::new()) },
        "http" | "https" => {}
        _ => return Err(String::new()),
    }
    let local = home(u, &p.rules().agreed.lock().unwrap());
    if !local {
        if form && p.url.as_ref().is_some_and(|u| u.scheme() == "file") {
            return Err(format!("The form sends what was typed to {}. Not sent from a page file.", u.host_str().unwrap_or("another computer")));
        }
        if wall::inside(u.host_str().unwrap_or(""), u.port_or_known_default().unwrap_or(80)) {
            return Err(format!("The page wanted to go to {}, inside the network. Not followed.", first(u.as_str(), 120)));
        }
    }
    p.rules().home.store(local, SeqCst);
    Ok(())
}
pub fn address(s: &str) -> Option<Url> {
    let file = |p: PathBuf| Url::from_file_path(paths::tidy(&p)).ok();
    if has(s, r"^(?:[~/\\%]|[a-z]:[/\\])") {
        return file(paths::path(s));
    }
    if has(s, "^file:") {
        return file(Url::parse(s).ok()?.to_file_path().ok()?);
    }
    if has(s, "^https?://") {
        return Url::parse(s).ok().filter(|u| u.host_str().is_some() && u.username().is_empty() && u.password().is_none());
    }
    if has(s, r"^(?:localhost|127\.0\.0\.1|\[::1\])(?::\d+)?(?:[/?#]|$)") {
        return Url::parse(&format!("http://{s}")).ok();
    }
    if s.contains('.') && !s.contains([' ', '\n']) { Url::parse(&format!("https://{s}")).ok() } else { None }
}
fn root(u: &Url) -> Option<PathBuf> {
    let p = (u.scheme() == "file").then(|| u.to_file_path().ok()).flatten()?;
    paths::project(&p).or_else(|| p.parent().map(Into::into))
}
/// Why this address can't be tested, or nothing. Asks you where it has to.
pub fn refuse(h: &mut Hands, u: &Url) -> Option<String> {
    if u.scheme() == "file" {
        let p = u.to_file_path().unwrap_or_default();
        return if crate::files::closed(&p) { Some(crate::tools::LOCKED.into()) } else if p.is_file() { None } else { Some("That file isn't there.".into()) };
    }
    if home(u, &h.tester.agreed) {
        return None;
    }
    if wall::inside(u.host_str().unwrap_or(""), u.port_or_known_default().unwrap_or(80)) {
        if !h.front.confirm("Test a page inside your network?", &format!("{u}\n\nI didn't start this server myself."), true) {
            return Some(NO.into());
        }
        h.tester.agreed.insert(place(u));
        return None;
    }
    (!h.may_open(u)).then(|| NO.into())
}
pub fn alone(u: &Url) -> &'static str {
    if servers::none() && ["localhost", "127.0.0.1", "[::1]"].contains(&u.host_str().unwrap_or("")) { " No server that I started is running." } else { "" }
}
impl Page {
    pub fn fresh(stop: &crate::wire::Stop, phone: bool, agreed: &HashSet<String>) -> Result<Page, String> {
        let p = Page::new(stop, phone, way)?;
        *p.rules().agreed.lock().unwrap() = agreed.clone();
        Ok(p)
    }
    pub fn is_home(&self) -> bool {
        self.url.as_ref().is_some_and(|u| home(u, &self.rules().agreed.lock().unwrap()))
    }
    pub fn start(&mut self, u: &Url) -> Result<(), String> {
        let local = home(u, &self.rules().agreed.lock().unwrap());
        self.visit(u, local, root(u))
    }
    pub fn title(&mut self) -> String {
        self.ask(&[], "return document.title").and_then(|t| t.as_str().map(String::from)).unwrap_or_default()
    }
    /// What the page says of itself: problems, controls, text.
    pub fn look(&mut self, fresh: bool) -> Option<(Vec<String>, Vec<String>, String)> {
        let small = self.phone;
        let r = self.ask(&[("small", json!(small)), ("fresh", json!(fresh))], "return __ronin.report(small,fresh)")?;
        let l = |k: &str| r[k].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect();
        Some((l("problems"), l("items"), r["text"].as_str().unwrap_or("").to_string()))
    }
    /// What would be different if something had happened.
    fn mark(&mut self) -> (Value, String) {
        self.ask(&[], "return __ronin.mark()").map_or((Value::Null, String::new()), |m| (m[0].clone(), m[1].as_str().unwrap_or("").to_string()))
    }
    fn has_words(&mut self, t: &str) -> bool {
        self.ask(&[("t", json!(t))], "return !!document.body&&document.body.innerText.toLowerCase().includes(t.toLowerCase())") == Some(json!(true))
    }
    /// One step of a person. `Err` only when all is over.
    pub fn step(&mut self, s: &Args) -> Result<(bool, String), String> {
        let (what, name, text) = (s.text("do").to_lowercase(), s.text("name"), s.body("text"));
        self.calm();
        if what == "wait" {
            let most = s.int("seconds").unwrap_or(if text.is_empty() { 2 } else { 10 }).clamp(1, 20) as u64;
            let t0 = Instant::now();
            while t0.elapsed().as_secs() < most {
                if !text.is_empty() && self.has_words(&text) {
                    return Ok((true, format!("\"{text}\" is on the page.")));
                }
                self.pump(Duration::from_millis(250))?;
            }
            return Ok(if text.is_empty() { (true, format!("Waited {most} seconds.")) } else { (false, format!("\"{text}\" did not come up within {most} seconds.")) });
        }
        if what == "back" {
            return Ok(if self.back()? { (true, "Went back.".into()) } else { (false, "There is no page to go back to.".into()) });
        }
        if !["click", "type", "select", "press", "scroll"].contains(&what.as_str()) {
            return Ok((false, format!("\"{what}\" is not a step. Use click, type, select, press, scroll, wait or back.")));
        }
        let or = |k: &str| Some(s.text(k)).filter(|t| !t.is_empty()).unwrap_or(text.clone());
        let text = match what.as_str() {
            "press" => or("keys"),
            "scroll" => or("direction"),
            _ => text,
        };
        let (before, _) = self.mark();
        let count: usize = self.notes.iter().map(|n| n.1).sum();
        let what_to = [("what", json!(what)), ("number", json!(s.int("number").unwrap_or(0))), ("name", json!(name)), ("text", json!(text))];
        const ACT: &str = "return __ronin.act(what,number,name,text)";
        let r = self.ask(&what_to, ACT);
        let Some(r) = r else {
            if self.halted() {
                return Err(STOPPED.into());
            }
            return Ok((false, format!("The page did not answer, so I can't say whether {what} worked.")));
        };
        let mut said = r["said"].as_str().unwrap_or("").to_string();
        if r["ok"] != true {
            return Ok((false, said));
        }
        match what.as_str() {
            "click" => {
                self.click(r["x"].as_f64().unwrap_or(0.0), r["y"].as_f64().unwrap_or(0.0))?;
            }
            "press" => {
                if let Err(e) = self.key(&text) {
                    return if self.halted() { Err(e) } else { Ok((false, e)) };
                }
                let on = if has(&text, r"^(?:shift\+)?tab$") { self.ask(&[], "return __ronin.now()").and_then(|n| n.as_str().map(String::from)).unwrap_or_default() } else { String::new() };
                said = format!("Pressed {text}{}.", if on.is_empty() { String::new() } else { format!(", now on \"{on}\"") });
            }
            _ => {}
        }
        let missed = self.ask(&[], "return __ronin.after()") == Some(json!(true));
        self.settle(8)?;
        if missed {
            if let Some(r) = self.ask(&what_to, ACT).filter(|r| r["ok"] == true) {
                self.click(r["x"].as_f64().unwrap_or(0.0), r["y"].as_f64().unwrap_or(0.0))?;
                self.ask(&[], "return __ronin.after()");
                self.settle(8)?;
                said += " (The page moved while it was clicked, so the first click missed. A person's click would too. The second one was tried where it is now.)";
            }
        }
        if ["click", "press", "select"].contains(&what.as_str()) {
            let (after, on) = self.mark();
            // A click into a text box puts the cursor there, and that is all it should do.
            if before == after && (what != "click" || on.is_empty()) && self.notes.iter().map(|n| n.1).sum::<usize>() == count && self.failed.is_empty() {
                said += " NOTHING on the page changed after it.";
            }
        }
        Ok((true, said))
    }
}

/// The tool: one page, some steps, and what it shows then.
pub fn page(h: &mut Hands, a: &Args) -> String {
    go(h, a).unwrap_or_else(|e| e)
}
fn go(h: &mut Hands, a: &Args) -> Result<String, String> {
    let t = h.tester.page.clone();
    let old = t.lock().unwrap_or_else(|e| e.into_inner()).0.take().filter(|p| !p.halted());
    let size = a.text("size").to_lowercase();
    let small = if size.is_empty() { old.as_ref().is_some_and(|p| p.phone) } else { has(&size, "^(?:ph|mob)") };
    let (to, mut steps, mut said) = (a.text("url"), a.list("steps"), String::new());
    let (mut p, fresh) = if !to.is_empty() {
        let u = address(&to).ok_or("That is not a web address or a page file.")?;
        if let Some(no) = refuse(h, &u) {
            return Err(no);
        }
        h.front.step(&format!("Testing {}{}", site::name(&u), if small { ", phone size" } else { "" }));
        let mut p = match old.and_then(|mut p| p.shape(small).ok().map(|_| p)) {
            Some(mut p) => {
                p.notes.clear();
                *p.rules().agreed.lock().unwrap() = h.tester.agreed.clone();
                p
            }
            None => Page::fresh(&h.stop, small, &h.tester.agreed)?,
        };
        p.start(&u)?;
        if !p.failed.is_empty() {
            return Err(format!("The page did not open: {}{}", p.failed, alone(&u)));
        }
        (p, true)
    } else {
        let mut p = old.ok_or("Give the url of the page to test. None is open now.")?;
        let turn = p.phone != small;
        if turn {
            h.front.step(&format!("Switching to {} size", if small { "phone" } else { "computer" }));
            p.notes.clear();
            p.shape(small)?;
            p.reload()?;
        } else {
            h.front.step(if steps.is_empty() { "Looking at the page" } else { "Trying the page" });
        }
        (p, turn)
    };
    h.talk.saw_outside = true;
    let local = p.is_home();
    let step = |v: &Value| Args(v.clone());
    if !local && h.talk.saw_private {
        let typed: Vec<String> = steps.iter().map(step).filter(|s| has(&s.text("do"), "^(?:type|select)$") || s.text("do").eq_ignore_ascii_case("press") && (s.text("keys") + &s.text("text")).chars().count() == 1)
            .map(|s| format!("{}: {}", if s.text("name").is_empty() { s.text("number") } else { s.text("name") }, first(&(s.body("text") + &s.body("keys")), 200))).collect();
        if !typed.is_empty() && !h.front.confirm("Fill in this page?", &format!("On {}:\n{}", p.url.as_ref().and_then(|u| u.host_str()).unwrap_or("the page"), typed.join("\n")), true) {
            h.tester.put(p);
            return Err(NO.into());
        }
    }
    h.talk.saw_private |= local;
    if steps.len() > 25 {
        steps.truncate(25);
        said += "(Only the first 25 steps.)\n";
    }
    for (i, s) in steps.iter().enumerate() {
        let (ok, r) = p.step(&step(s))?;
        said += &format!("{}. {r}\n", i + 1);
        if !ok {
            if i + 1 < steps.len() {
                said += &format!("Stopped there; {} steps not done.\n", steps.len() - i - 1);
            }
            break;
        }
    }
    let seen = p.look(fresh);
    if p.halted() {
        return Err(STOPPED.into());
    }
    if a.yes("picture") {
        if h.eyes {
            h.picture = p.picture();
        } else {
            said += "(No picture: you can't see pictures.)\n";
        }
    }
    let mut bad = p.told();
    p.notes.clear();
    let title = p.title();
    if p.status >= 400 {
        bad.insert(0, format!("The server answered with error {}.", p.status));
    }
    if !p.failed.is_empty() {
        bad.insert(0, format!("A page did not open: {}", std::mem::take(&mut p.failed)));
    }
    if p.open > 0 {
        bad.push(format!("{} still waiting for an answer.", if p.open == 1 { "1 request is".into() } else { format!("{} requests are", p.open) }));
    }
    let Some((more, items, text)) = seen else {
        let r = format!("{said}{}The page can't be read right now.", bad.iter().map(|b| format!("- {b}\n")).collect::<String>());
        h.tester.put(p);
        return Ok(r);
    };
    bad.extend(more);
    let r = format!(
        "{}Page: {title} {} ({})\n{}\nControls:\n{}\n\nText:\n{}",
        if said.is_empty() { String::new() } else { format!("Steps:\n{said}\n") },
        p.url.as_ref().map_or("", |u| u.as_str()),
        if p.phone { "phone, 390 by 844" } else { "computer, 1280 by 800" },
        if bad.is_empty() {
            format!("The page reported no errors{}, and nothing sticks out sideways. That says nothing about whether it does the right thing: compare what it shows with what it should show.\n", if steps.is_empty() { "" } else { " during these steps" })
        } else {
            format!("Problems seen:\n{}", bad.iter().take(25).map(|b| format!("- {b}\n")).collect::<String>())
        },
        if items.is_empty() { "(none)".into() } else { items.join("\n") },
        if text.is_empty() { "(The page shows no text.)" } else { &text }
    );
    h.tester.put(p);
    Ok(r)
}

impl Page {
    /// Looks again and again until it is so, or the time is over.
    fn until(&mut self, most: f64, mut ok: impl FnMut(&mut Page) -> bool) -> Result<bool, String> {
        let t0 = Instant::now();
        loop {
            if ok(self) {
                return Ok(true);
            }
            if t0.elapsed().as_secs_f64() > most {
                return Ok(false);
            }
            self.pump(Duration::from_millis(120))?;
        }
    }
    fn words(&mut self) -> String {
        even(self.ask(&[], "return document.body?document.body.innerText:''").as_ref().and_then(Value::as_str).unwrap_or(""))
    }
    /// A line of a plan: what a person does, and what must be true then. What must be true may take a moment to come.
    pub fn check(&mut self, s: &Args, base: &Url) -> Result<(bool, String), String> {
        let (what, text, name) = (s.text("do"), s.body("text"), s.text("name"));
        if what == "open" {
            let Some(u) = site::place(&s.text("url"), base) else { return Ok((false, "that is not an address.".into())) };
            self.start(&u)?;
            if !self.failed.is_empty() {
                return Ok((false, format!("it did not open: {}", self.failed)));
            }
            if self.status >= 400 {
                self.note(format!("The server answered {} with error {}.", site::name(&u), self.status));
            }
            return Ok((true, String::new()));
        }
        if self.url.is_none() {
            return Ok((false, "no page is open.".into()));
        }
        if what == "reload" {
            self.reload()?;
            return Ok((self.failed.is_empty(), self.failed.clone()));
        }
        let want = even(&text);
        Ok(match what.as_str() {
            "see" => {
                let n = s.int("seconds").unwrap_or(5);
                (self.until(n as f64, |p| p.words().contains(&want))?, format!("\"{}\" is not on the page, also not after {n} seconds.", first(&text, 200)))
            }
            // It may come a moment later, so its absence has to last.
            "gone" => (self.until(3.0, |p| !p.words().contains(&want))? && !self.until(1.2, |p| p.words().contains(&want))?, format!("\"{}\" is on the page.", first(&text, 200))),
            "count" => {
                let mut n = 0;
                let one = format!(r"((?<![\p{{L}}\p{{N}}]){}(?![\p{{L}}\p{{N}}]))", crate::text::safe(&even(&name)));
                let ok = self.until(4.0, |p| {
                    n = crate::text::every(&p.words(), &one).len();
                    Some(n) == text.trim().parse().ok()
                })?;
                (ok, format!("\"{}\" is there {n} times, not {text}.", first(&name, 200)))
            }
            "at" => {
                let t = s.text("url");
                let ok = self.until(5.0, |p| p.url.as_ref().is_some_and(|u| Some(u) == site::place(&t, base).as_ref() || site::name(u) == t || u.path() == t || u.as_str() == t))?;
                (ok, format!("the page is {}.", self.url.as_ref().map_or("none".into(), site::name)))
            }
            "value" => {
                let mut why = String::new();
                let ok = self.until(4.0, |p| {
                    let Some(j) = p.ask(&[("n", json!(name))], "return __ronin.get(n)") else {
                        why = "the page can't be read.".into();
                        return false;
                    };
                    if j["ok"] != true {
                        why = j["said"].as_str().unwrap_or("").into();
                        return false;
                    }
                    let (v, on, off) = (j["val"].as_str().unwrap_or(""), j["on"].as_str().unwrap_or(""), j["off"] == true);
                    why = format!("\"{name}\" holds \"{}\"{}{}", first(v, 200), if on.is_empty() { "" } else if on == "true" { ", on" } else { ", off" }, if off { ", disabled." } else if want == "disabled" { ", and can be used." } else { "." });
                    match want.as_str() {
                        "on" | "checked" if !on.is_empty() => on == "true",
                        "off" | "unchecked" if !on.is_empty() => on != "true",
                        "disabled" => off,
                        "enabled" => !off,
                        "" | "empty" => v.trim().is_empty(),
                        _ => even(v) == want,
                    }
                })?;
                (ok, why)
            }
            _ => return self.step(s),
        })
    }
}
/// The same words, however the page sets its letters and spaces.
pub fn even(s: &str) -> String {
    s.to_lowercase().replace('’', "'").split_whitespace().collect::<Vec<_>>().join(" ")
}
pub fn risky(t: &str) -> bool {
    has(t, "log-?out|sign-?out|delete|remove|unsubscribe|destroy|cancel")
}

/// With a real browser. On a PC without one there is nothing to try.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{TestDesk, TestShell};
    use crate::tools::{call, Front};
    use std::io::{Read, Write};
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct Yes(AtomicUsize);
    impl Front for Yes {
        fn step(&self, _: &str) {}
        fn words(&self, _: &str) {}
        fn confirm(&self, _: &str, _: &str, _: bool) -> bool {
            self.0.fetch_add(1, SeqCst);
            true
        }
        fn command(&self, _: &str) -> bool {
            true
        }
    }
    const SHOP: &str = r##"<!doctype html><title>Shop</title><meta name=viewport content="width=device-width"><style>#lid{position:fixed;left:20px;top:560px;width:200px;height:60px;background:#c00}#under{position:fixed;left:20px;top:560px}</style>
<nav><a href="/">Home</a> <a href="/about">About</a> <a href="/gone">Old page</a> <a href="/logout">Log out</a> <a href="mailto:a@b.co">Write</a> <a href="/frame" target="_blank">New window</a></nav>
<form id=f action="/thanks"><label>Email <input id=e type=email required></label><label>Country <select id=c><option>Norway<option>India</select></label><label><input type=checkbox id=n> News</label><button>Sign up</button></form>
<button id=go onclick="n++;out.textContent='Pressed '+n+' '+event.isTrusted">Press me</button><p id=out></p><button id=under>Under it</button><div id=lid>Lid</div>
<button onclick="alert('Hello there')">Say</button><button onclick="fetch('/broken')">Ask</button><button id=dead>Dead</button><button disabled>Later</button>
<input id=t placeholder=Tax onchange="tax.textContent='Tax is '+this.value"><p id=tax></p><dialog id=d><p>Inside the box</p></dialog><button onclick="d.showModal()">Open box</button>
<button onclick="location='http://192.168.77.1/x'">Inward</button><button onclick="new Worker(window.URL.createObjectURL(new Blob(['fetch(`http://192.168.77.1/w`).catch(()=>postMessage(`wall`))']))).onmessage=e=>out.textContent=e.data">Worker</button>
<script>let n=0;console.error('Boom',42);const h=document.createElement('div');document.body.append(h);h.attachShadow({mode:'open'}).innerHTML='<button onclick="this.textContent=`Shadow done`">Shadow</button>'</script>"##;
    /// A small site, and how often each page was asked for.
    fn serve() -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, seen) = (l.local_addr().unwrap().port(), Arc::new(Mutex::new(vec![])));
        let s = seen.clone();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let s = s.clone();
                std::thread::spawn(move || {
                    let mut b = [0u8; 8192];
                    let n = c.read(&mut b).unwrap_or(0);
                    let t = String::from_utf8_lossy(&b[..n]).into_owned();
                    let p = t.split(' ').nth(1).unwrap_or("").to_string();
                    s.lock().unwrap().push(p.clone());
                    let (code, body) = match p.split('?').next().unwrap() {
                        "/" => (200, SHOP.to_string()),
                        "/about" => (200, "<title>About</title><meta name=viewport content='width=device-width'><p>We sell tea.</p><div style='width:900px'>A wide thing</div>".into()),
                        "/thanks" => (200, format!("<title>Thanks</title><p>Welcome {}</p>", p)),
                        "/frame" => (200, "<title>Frame</title><p>The other window</p>".into()),
                        "/who" => (200, "<p id=a></p><script>a.textContent=innerWidth+' '+/Mobile/.test(navigator.userAgent)+' '+/Headless/.test(navigator.userAgent)+' '+document.cookie;document.cookie='x=1'</script>".into()),
                        "/loop" => (200, "<p>Loop</p><script>for(;;)alert('again')</script>".into()),
                        _ => (if p == "/broken" { 500 } else { 404 }, "<p>No such page</p>".into()),
                    };
                    let _ = c.write_all(format!("HTTP/1.1 {code} X\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes());
                });
            }
        });
        (port, seen)
    }
    fn hands() -> Hands {
        Hands::new(Default::default(), Arc::new(TestShell::default()), Arc::new(Yes::default()), Default::default(), Arc::new(|_| Ok(Box::new(TestDesk::default()))))
    }
    fn page(h: &mut Hands, v: Value) -> String {
        let r = call(h, "test_page", &Args(v));
        assert!(r.starts_with("[Outside text"), "{r}");
        r
    }
    fn here() -> bool {
        let ok = super::super::launch::browser().is_some();
        assert!(ok || !cfg!(windows), "Edge is part of Windows");
        ok
    }
    #[test]
    fn a_page_like_a_person() {
        if !here() {
            return;
        }
        let (port, _) = serve();
        let mut h = hands();
        h.hear("test my shop");
        let at = format!("localhost:{port}");
        let r = page(&mut h, json!({"url": at}));
        for x in ["Page: Shop", "computer, 1280", "Console error: Boom 42", "email box \"Email\" (empty)", "list \"Country\" = \"Norway\", choices: Norway / India", "button \"Later\" (disabled)", "\"Shadow\""] {
            assert!(r.contains(x), "{x} in {r}");
        }
        // Real clicks, keys and words.
        let r = page(&mut h, json!({"steps": [{"do": "click", "name": "Press me"}, {"do": "type", "name": "Tax", "text": "19"}, {"do": "click", "name": "Shadow"}, {"do": "click", "name": "Dead"}, {"do": "click", "name": "News"}, {"do": "click", "name": "Open box"}, {"do": "press", "keys": "escape"}, {"do": "click", "name": "Say"}, {"do": "click", "name": "Ask"}, {"do": "click", "name": "Worker"}, {"do": "wait", "text": "wall"}]}));
        for x in ["3. Clicked \"Shadow\". (The page moved while it was clicked", "4. Clicked \"Dead\". NOTHING on the page changed", "Tax is 19", "Shadow done", "checkbox \"News\" (on)", "\"Hello there\" (OK pressed)", "Failed request: GET /broken answered 500", "11. \"wall\" is on the page"] {
            assert!(r.contains(x), "{x} in {r}");
        }
        assert!(!r.contains("7. Pressed escape. NOTHING"), "{r}");
        assert!(page(&mut h, json!({"steps": [{"do": "click", "name": "Press me"}]})).contains("Pressed 2 true"));
        // What a person can't do, he can't either.
        for (n, why) in [("Under it", "covered by div#lid"), ("Later", "disabled"), ("Country", "Use select"), ("Nowhere", "There is no control named")] {
            let r = page(&mut h, json!({"steps": [{"do": "click", "name": n}, {"do": "click", "name": "Say"}]}));
            assert!(r.contains(why) && r.contains("1 steps not done"), "{why} in {r}");
        }
    }
    #[test]
    fn forms_and_ways_to_other_pages() {
        if !here() {
            return;
        }
        let (port, seen) = serve();
        let mut h = hands();
        h.hear("test my shop");
        let at = format!("localhost:{port}");
        page(&mut h, json!({"url": at}));
        // The browser's own check of a form, then the real thing.
        let r = page(&mut h, json!({"steps": [{"do": "click", "name": "Sign up"}]}));
        assert!(r.contains("The browser held the form back: Email"), "{r}");
        let r = page(&mut h, json!({"steps": [{"do": "type", "name": "Email", "text": "a@b.co"}, {"do": "select", "name": "Country", "text": "india"}, {"do": "press", "keys": "enter", "name": "Email"}], "picture": true}));
        assert!(r.contains("Page: Thanks") && r.contains("Welcome /thanks"), "{r}");
        assert!(h.picture.take().is_some_and(|p| p.starts_with(b"\x89PNG")));
        let r = page(&mut h, json!({"steps": [{"do": "back"}, {"do": "click", "name": "Write"}, {"do": "click", "name": "Inward"}, {"do": "click", "name": "New window"}]}));
        for x in ["opens another app (mailto:a@b.co)", "wanted to go to http://192.168.77.1/x, inside the network", "opened a new window", "Page: Frame"] {
            assert!(r.contains(x), "{x} in {r}");
        }
        assert!(seen.lock().unwrap().iter().any(|p| p.starts_with("/thanks")));
    }
    #[test]
    fn pages_that_go_wrong() {
        if !here() {
            return;
        }
        let (port, _) = serve();
        let mut h = hands();
        h.hear("test my shop");
        let at = format!("localhost:{port}");
        // A phone, a page that isn't there, and one that never lets go.
        let r = page(&mut h, json!({"url": format!("{at}/who"), "size": "phone"}));
        assert!(r.contains("390 true false") && r.contains("no viewport tag"), "{r}");
        assert!(page(&mut h, json!({"url": format!("{at}/none")})).contains("error 404"));
        assert!(page(&mut h, json!({"url": format!("{at}/loop")})).contains("never stops showing messages"));
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let r = page(&mut h, json!({"url": format!("localhost:{free}")}));
        assert!(r.contains(&format!("did not open: nothing answers at localhost:{free}.")), "{r}");
        // A stop ends it at once, and the next call begins anew.
        let stop = h.stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            stop.store(true, SeqCst);
        });
        let t = Instant::now();
        h.tester.agreed.insert(format!("localhost:{port}"));
        let r = page(&mut h, json!({"url": at, "steps": [{"do": "wait", "seconds": 20}]}));
        assert!(r.contains(STOPPED) && t.elapsed().as_secs() < 5, "{r}");
        h.stop.store(false, SeqCst);
        assert!(page(&mut h, json!({"steps": []})).contains("None is open now"));
    }
    #[test]
    fn a_site_in_one_go() {
        if !here() {
            return;
        }
        let (port, seen) = serve();
        let mut h = hands();
        h.hear("test my shop");
        let at = format!("http://localhost:{port}/");
        let site = |h: &mut Hands, v: Value| call(h, "test_site", &Args(v));
        let r = site(&mut h, json!({"url": at}));
        for x in ["/gone", "The server answered with error 404", "linked from", "The page is wider than the phone screen", "[phone size]", "Not opened, because opening may change something: /logout", "We sell tea."] {
            assert!(r.contains(x), "{x} in {r}");
        }
        assert!(!seen.lock().unwrap().iter().any(|p| p == "/logout"));
        let plan = "# Sign up works (both)\ntype Email = a@b.co\nclick Sign up\nsee Welcome\nat /thanks?\n# Pressing counts\nclick Press me\nclick Press me\nsee Pressed 2\nnot see Pressed 3\nvalue News = off\ncount Under it = 1\n# This one is wrong\nsee Coffee\n# About\nopen /about\nsee tea\nback\n# Odd\njump high";
        let r = site(&mut h, json!({"url": at, "plan": plan}));
        for x in ["6 checks in", "WRONG  This one is wrong", "\"Coffee\" is not on the page", "Not run:", "jump high", "Pressing counts", "Console error: Boom 42"] {
            assert!(r.contains(x), "{x} in {r}");
        }
        assert!(r.contains(": 3 right, 2 wrong, 1 not run."), "{r}");
        // Each has cookies of its own.
        let r = site(&mut h, json!({"url": at, "plan": "# One\nopen /who\nsee 1280 false false\nnot see x=1\n# Two\nopen /who\nnot see x=1\n# Three\nopen /who\nreload\nsee x=1"}));
        assert!(r.contains(": 3 right, 0 wrong"), "{r}");
    }
    #[test]
    fn a_page_file_stays_in_its_folder() {
        if !here() {
            return;
        }
        let d = std::env::temp_dir().join(format!("ronin-pages-{}", std::process::id()));
        std::fs::create_dir_all(d.join("in")).unwrap();
        std::fs::write(d.join("other.js"), "document.title='Reached out'").unwrap();
        std::fs::write(d.join("in/near.js"), "document.title='Near'").unwrap();
        std::fs::write(d.join("in/a b.html"), "<meta name=viewport content='width=device-width'><p>From a file</p><script src=near.js></script><script src=../other.js></script><form action='https://example.com/x'><input name=q placeholder=Word><button>Send</button></form>").unwrap();
        let mut h = hands();
        h.hear("test it");
        let r = page(&mut h, json!({"url": d.join("in/a b.html").to_string_lossy()}));
        assert!(r.contains("Page: Near") && r.contains("From a file") && r.contains("File not loaded"), "{r}");
        let r = page(&mut h, json!({"steps": [{"do": "type", "name": "Word", "text": "secret"}, {"do": "click", "name": "Send"}]}));
        assert!(r.contains("The form sends what was typed to example.com. Not sent from a page file."), "{r}");
        h.forget();
        std::fs::remove_dir_all(d).unwrap();
    }
}
