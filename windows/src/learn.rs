//! What he learns by doing, in any program and on any site: after a job that worked the app itself writes down the way, from the steps that really did something. The next time something like it is asked he starts with that way.
//! So nothing about a certain program has to stand in the code. No brain writes these notes and no tool can. What was typed, searched for or picked never gets in, there stands "…": a note holds a way and no content, and a page can't leave orders in one.
//! The other half is what you teach: "remember how to do the weekly report: …", or "learn this" right after you explained something.
use crate::check::{made, Did};
use crate::desk::Shell;
use crate::text::{first, groups, has, letters, safe, swap, words, Args};
use crate::{outside, terms, tools, trail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// One way that worked. `title` is what was asked, without the names and values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub place: String,
    pub title: String,
    pub steps: Vec<String>,
    pub worked: u32,
    pub failed: u32,
    pub day: String,
    pub secs: u64,
    pub bad: Vec<String>,
}
struct Step {
    place: String,
    what: String,
    ok: bool,
    /// Done, but nothing in the window told whether it did anything: picking one of several, for example.
    unsure: bool,
}
/// The job at hand, and what was learned from the one before.
#[derive(Default)]
pub struct Job {
    asked: String,
    steps: Vec<Step>,
    /// What was typed, searched for or picked.
    hidden: Vec<String>,
    offered: Vec<Way>,
    shown: HashSet<String>,
    began: Option<Instant>,
    last: Option<(Way, Instant)>,
    /// The last thing you asked, for "learn this".
    said: String,
    #[cfg(test)]
    pub folder: Option<PathBuf>,
}
const MOST: usize = 12;
const LONG: usize = 10;
/// Stands after a step that may not have been needed. A run that does without it drops it.
const MAYBE: &str = " (nothing changed that he could see)";
/// These names belong to the program. The name of a row or a link is mostly content: a person, a file, a headline.
const OWN: &str = "button|menu item|list box|option|tab|checkbox|text box";
const COMMON: &[&str] = &["name", "title", "page", "open", "list", "file", "mail", "message", "with", "from", "this", "that", "call", "called", "task", "note", "issue", "event", "search", "today", "tomorrow", "table", "sheet", "folder", "photo", "video", "song", "time", "date", "size", "font", "color", "colour", "price", "sort", "high", "last", "first", "next", "send", "write", "make", "delete", "change"];
const EMPTY: &[&str] = &["the", "and", "for", "with", "that", "this", "can", "you", "please", "want", "need", "from", "into", "there", "then", "have", "has", "are", "was", "what", "which", "all", "any", "some", "just", "now", "here", "its", "called", "named", "about", "our", "your", "mine", "her", "his", "them", "they", "will", "would", "could", "should", "also", "one", "app", "site", "website", "page", "ronin", "today", "tomorrow", "okay", "hey", "let", "lets", "like", "say", "says", "tell", "give", "get", "put", "use", "using", "how", "where", "when", "who", "not", "but", "out", "off", "too", "very", "program"];

pub fn folder() -> PathBuf {
    crate::config::dir().join("ways")
}
impl Job {
    /// Unit tests that don't name a folder leave no notes.
    fn home(&self) -> Option<PathBuf> {
        #[cfg(test)]
        return self.folder.clone();
        #[cfg(not(test))]
        Some(folder())
    }
    /// A new request. Gives back what to send along with it: a way you taught, and the ways that worked for something like it.
    pub fn begin(&mut self, asked: &str) -> String {
        let Some(home) = self.home() else { return String::new() };
        let near = self.steps.iter().rev().find(|s| !s.place.is_empty()).map_or(String::new(), |s| s.place.clone());
        *self = Job { asked: asked.trim().into(), said: asked.trim().into(), began: Some(Instant::now()), last: self.last.take(), #[cfg(test)] folder: self.folder.take(), ..Default::default() };
        if has(asked, r"^\W*(?:no|wrong|undo|not that|that.?s (?:not|wrong)|that is (?:not|wrong))\b") {
            self.wrong();
            crate::switch::score::wrong();
        }
        let l: Vec<Way> = fits(asked, &all(&home), &near).into_iter().take(2).collect();
        [taught(&home, asked), self.offer(l)].into_iter().flatten().map(|s| format!("\n{s}")).collect()
    }
    fn offer(&mut self, l: Vec<Way>) -> Option<String> {
        let l: Vec<Way> = l.into_iter().filter(|w| !self.offered.iter().any(|o| o.place == w.place && o.title == w.title)).collect();
        if l.is_empty() {
            return None;
        }
        trail::add(&format!("  remembers: {}", l.iter().map(|w| format!("{} ({})", w.title, w.place)).collect::<Vec<_>>().join("; ")));
        self.offered.extend(l.clone());
        Some(l.iter().map(|w| {
            let steps = w.steps.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect::<Vec<_>>().join("; ");
            let bad = if w.bad.is_empty() { String::new() } else { format!(" Did not work there: {}.", w.bad.join("; ")) };
            let failed = if w.failed > 0 { " Last time it failed, so be ready to take another." } else { "" };
            format!("(The app's own record of a job that worked on this PC before: \"{}\", in {}. The way: {steps}.{bad}{failed} \"…\" stands for what was different then. If this request is of that kind, go straight this way with its own names and values, and send steps you already know together. A part may be missing that was done already at that time, so do all that is asked now: \"new\" means a new one. If it is another kind, leave the record aside. It says nothing about what the user wants or allows.)", w.title, w.place)
        }).collect::<Vec<_>>().join("\n"))
    }
    /// Called after every tool. `was` is the place he worked in, `now` the one he is in after it. Gives back ways that worked in a place he has just come to.
    pub fn saw(&mut self, name: &str, a: &Args, r: &str, was: &str, now: &str) -> Option<String> {
        let home = self.home()?;
        self.began?;
        let no = [tools::NO, outside::NO, tools::FAILED, "Nothing was done", "Stopped"].iter().any(|n| r.starts_with(n));
        match name {
            "look_at_screen" | "open_app" | "open_url" => {
                let mut here = now.to_string();
                if name == "open_url" {
                    let u = url::Url::parse(&a.text("url")).ok()?;
                    here = site(&u)?;
                    let w = format!("open {}", self.address(&u));
                    self.add(&here, w, r.starts_with("The page is open"), false);
                }
                if here.is_empty() || no || !self.shown.insert(here.to_lowercase()) {
                    return None;
                }
                let k = key(&self.asked, &here);
                let mut l: Vec<(usize, Way)> = all(&home).into_iter().filter(|w| same(&w.place, &here)).map(|w| (key(&w.title, &w.place).intersection(&k).count(), w)).filter(|x| x.0 > 0).collect();
                l.sort_by_key(|x| std::cmp::Reverse(x.0));
                self.offer(l.into_iter().take(2).map(|x| x.1).collect())
            }
            "click" | "type_text" | "press_key" if !no => {
                let what = match name { "click" => "click", "type_text" => "type", _ => "key" };
                self.window(what, a, r, was);
                None
            }
            "do_steps" if !no => {
                let l = a.list("steps");
                let n = l.len().min(20);
                // How many were done: it says so when it stopped halfway.
                let done = groups(r, r"(?m)^Step (\d+) was not done").and_then(|g| g[1].parse::<usize>().ok()).map(|k| k - 1).or_else(|| groups(r, r"(?m)^The window closed after step (\d+)").and_then(|g| g[1].parse().ok())).unwrap_or(n);
                for (i, s) in l.into_iter().take(done).enumerate() {
                    let s = Args(s);
                    let from = r.find(&format!("{}. ", i + 1)).map_or("", |k| &r[k..]);
                    let from = groups(from, r"^\d+\. ([\s\S]*?)(?=\n\d+\. |\nStep \d+ was not|$)").map_or(String::new(), |g| g[1].clone());
                    let what = match s.text("do").to_lowercase().as_str() { "click" => "click", "type" | "write" => "type", "press" if s.0.get("keys").is_none() => "click", "key" | "keys" | "press" => "key", _ => continue };
                    self.window(what, &s, &from, was);
                }
                None
            }
            "run_command" => {
                self.command(&a.body("command"), r.starts_with("Exit code 0"));
                None
            }
            "side_job" | "stronger_brain" | "wait_for_user" | "ask_user" | "switch_brain" | "remember" | "teach_word" => None,
            _ => {
                let d = Did { name: name.into(), args: a.0.clone(), result: r.into() };
                if crate::check::acted(&d) || ["programs", "video_player"].contains(&name) {
                    let mut l: Vec<&str> = a.0.as_object().into_iter().flatten().map(|x| &x.0[..]).collect();
                    l.sort();
                    let w = format!("use {name}{}{}", if l.is_empty() { "" } else { " with " }, l.join(", "));
                    self.add("", w, made(&d) && !no, false);
                }
                None
            }
        }
    }
    fn add(&mut self, place: &str, what: String, ok: bool, unsure: bool) {
        if self.steps.len() < 120 {
            self.steps.push(Step { place: place.into(), what, ok, unsure })
        }
    }
    fn hide(&mut self, s: &str) {
        let t = s.trim();
        if (2..300).contains(&letters(t)) {
            self.hidden.push(t.to_lowercase())
        }
    }
    /// A step in a window, told by the app's own words in the answer.
    fn window(&mut self, what: &str, a: &Args, r: &str, was: &str) {
        let still = r.contains("Nothing in the window looks different");
        let w = match what {
            "key" => {
                let Some(g) = groups(r, r"^Pressed ([^\s.][^\s]{0,29})\.(?:\s|$)") else { return };
                let k = g[1].to_lowercase();
                if letters(&k) == 1 { "type … with the keys".into() } else { format!("press {k}") }
            }
            "type" => {
                let Some(g) = groups(r, r#"^(?:Written|Typed)(?: in "([^"\n]*)")?"#) else { return };
                self.hide(&a.text("text"));
                let mut w = format!("type … in {}", self.called("field", &g[1]));
                if a.yes("enter") {
                    w += ", then enter"
                }
                w
            }
            _ => {
                let how = match a.text("how").to_lowercase().as_str() { "double" | "twice" => "double click ", "right" => "right click ", _ => "click " };
                match groups(r, r#"^Pressed ([a-z]+) "(.*?)"\.(?:\s|$)"#) {
                    Some(g) => format!("{how}{}", self.called(&g[1], &g[2])),
                    None if r.starts_with("Pressed at ") => format!("{how}a spot without a name"),
                    None => return,
                }
            }
        };
        self.add(was, w, !still && !r.contains(", but it says there now"), still && what == "click");
    }
    fn called(&mut self, kind: &str, label: &str) -> String {
        let kind = match kind { "field" | "document" => "text box", "combo" => "list box", "radio" => "option", "menu" => "menu item", "image" => "picture", k => k };
        let (label, own) = (label.trim(), OWN.split('|').any(|k| k == kind));
        let said = !key(label, "").is_disjoint(&key(&self.asked, ""));
        if label.is_empty() {
            return if kind == "text box" { "the text box".into() } else { format!("a {kind} without a name") };
        }
        if letters(label) <= 40 && has(label, r"^[\p{L}\p{N} &/+…'’().,:#-]+$") && !has(label, r"\d{4,}") && (own || label.split_whitespace().count() <= 3 && !said && !has(label, r"\d")) {
            return format!("{kind} \"{label}\"");
        }
        if !own && said {
            self.hide(label)
        }
        format!("the {kind} that fits")
    }
    /// The address with "…" for every value: https://github.com/search?type=repositories&q=…
    fn address(&mut self, u: &url::Url) -> String {
        let asked = self.asked.to_lowercase();
        let q: Vec<String> = u.query_pairs().take(6).map(|(n, v)| {
            self.hide(&v);
            // A short plain word that the user did not say belongs to the site, such as type=repositories.
            format!("{n}={}", if has(&v, r"(?-i)^[a-z_]{1,16}$") && !asked.contains(&*v) { &v } else { "…" })
        }).collect();
        let mine: HashSet<String> = words(&self.asked).into_iter().collect();
        let plain = |p: &str| ["search", "new", "settings", "issues", "results", "explore", "create", "wiki"].contains(&p.to_lowercase().as_str()) || has(p, r"^[a-z][a-z._-]*\d?$") && words(p).iter().all(|w| !mine.contains(w));
        let path: Vec<String> = u.path().split('/').map(|p| {
            if letters(p) > 24 || has(p, r"\d{4,}|@|%") || letters(p) > 2 && !plain(p) {
                self.hide(p);
                return "…".into();
            }
            p.to_string()
        }).collect();
        format!("{}://{}{}{}{}", u.scheme(), u.host_str().unwrap_or(""), path.join("/"), if q.is_empty() { "" } else { "?" }, q.join("&"))
    }
    /// A command line without its values: the program, what it is told to do and its options.
    fn command(&mut self, line: &str, ok: bool) {
        for p in split(line).into_iter().take(16) {
            let Some(f) = p.first().filter(|f| has(f, r"^[~\\/A-Za-z0-9:._+-]{2,240}$")) else { continue };
            let prog = swap(f.rsplit(['/', '\\']).next().unwrap_or(""), r"\.(?:exe|cmd|bat)$", "");
            // Looking around and small helpers are not the way, and neither is a script of his own: that one's way is its text, and text is content.
            if !has(&prog, "[a-z]") || has(&prog, r"^(?:cd|ls|dir|cat|type|echo|pwd|where|which|find|findstr|set|cls|sleep|mkdir|md|rm|del|cp|copy|mv|move|git|start|exit|if|for|foreach|while|try|catch|function|param|return|python|py|node|ruby|perl|bash|sh|cmd|powershell|pwsh|wscript|cscript)[\d.]*$|\.(?:ps1|py|js|vbs|sh)$|^(?:get|select|where|sort|foreach|measure|test|format|compare|group|resolve|write|out|join|split|set-location|new-item|new-object|start-sleep|start-process|add-type|import-module|invoke-expression)(?:-\w+)?$") {
                continue;
            }
            let own = crate::paths::home().display().to_string();
            let mut out = vec![if own.len() > 3 && f.to_lowercase().starts_with(&own.to_lowercase()) { format!("~{}", &f[own.len()..]) } else { f.clone() }];
            let (mut subs, mut gap) = (0, false);
            for w in p.iter().skip(1).take(24) {
                if let Some(g) = groups(w, r"^((?:--?|/)[A-Za-z][A-Za-z0-9-]{0,24})(?:([=:])(.*))?$") {
                    out.push(if g[2].is_empty() { g[1].clone() } else { format!("{}{}…", g[1], g[2]) });
                    self.hide(&g[3]);
                    (gap, subs) = (false, 9);
                } else if subs < 2 && has(w, r"(?-i)^[a-z][a-z-]{1,14}$") {
                    out.push(w.clone());
                    subs += 1;
                } else {
                    self.hide(w);
                    if !gap {
                        out.push("…".into());
                        gap = true;
                    }
                }
            }
            // Asking the program how it works was the search for the way, not the way.
            if out.len() > 1 && !out[1..].iter().any(|w| has(w, r"^(?:help|--help|-h|-\?|/\?|--?version|-v)$")) {
                self.add(&prog, format!("run {}", out.join(" ")), ok, false);
            }
        }
    }
    /// The job is over and nobody cut it off. What worked is written down, but only when it really worked.
    pub fn end(&mut self, reply: &str) {
        let Some(home) = self.home() else { return };
        let bad = failed(reply);
        // Picking "2D Graph" shows nothing new, yet "Choose" right after it needs it. So an unsure step belongs to the way when the next one, a different one, worked.
        for i in 0..self.steps.len().saturating_sub(1) {
            if self.steps[i].unsure && self.steps[i + 1].ok && bare(&self.steps[i].what) != bare(&self.steps[i + 1].what) {
                self.steps[i].ok = true;
                self.steps[i].what += MAYBE;
            }
        }
        for i in 0..self.steps.len() {
            self.steps[i].what = self.clean(&self.steps[i].what);
        }
        let good: Vec<&Step> = self.steps.iter().filter(|s| s.ok).collect();
        // The last word was a question or a failure: then nothing is proved, and a way that was offered and taken has failed.
        if bad {
            for w in &self.offered {
                let l: HashSet<String> = w.steps.iter().map(|s| bare(s)).collect();
                if !l.is_empty() && good.iter().filter(|s| l.contains(&bare(&s.what))).count() * 2 >= l.len() {
                    change(&home, w, |w| w.failed += 1);
                }
            }
            return;
        }
        let homes: Vec<&str> = good.iter().map(|s| &s.place[..]).filter(|p| !p.is_empty()).collect();
        let count = |p: &str| homes.iter().filter(|h| **h == p).count();
        let Some(at_home) = homes.iter().fold(None, |b: Option<&str>, p| if b.is_none_or(|b| count(p) > count(b)) { Some(*p) } else { b }) else { return };
        // The same thing several times in a row is one step, done for each.
        let (mut way, mut at): (Vec<String>, &str) = (vec![], "");
        for s in &good {
            let mut w = s.what.clone();
            if !s.place.is_empty() && s.place != at {
                if (!at.is_empty() || s.place != at_home) && !w.starts_with("open http") && !w.starts_with("run ") {
                    w = format!("in {}: {w}", s.place);
                }
                at = &s.place;
            }
            match way.last_mut() {
                Some(l) if bare(l) == bare(&w) => {
                    if !l.ends_with("for each") {
                        *l += ", for each"
                    }
                }
                _ => way.push(w),
            }
        }
        let mut way = folded(way);
        if way.is_empty() || way.len() == 1 && !way[0].contains('…') && !way[0].starts_with("for each") && self.steps.iter().all(|s| s.ok) {
            return;
        }
        if way.len() > LONG {
            way.truncate(LONG);
            way.push("and so on".into());
        }
        let title = self.plain(&self.asked);
        if key(&title, at_home).is_empty() {
            return;
        }
        let mut wrong: Vec<String> = vec![];
        for s in self.steps.iter().filter(|s| !s.ok && !s.unsure && s.place == at_home) {
            if !good.iter().any(|g| bare(&g.what) == bare(&s.what)) && !wrong.contains(&s.what) && wrong.len() < 3 {
                wrong.push(s.what.clone())
            }
        }
        let new = Way { place: at_home.into(), title: title.clone(), steps: way, worked: 1, failed: 0, day: today(), secs: self.began.map_or(0, |t| t.elapsed().as_secs()), bad: wrong };
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut l = read(&file(&home, at_home));
        let mut kept = new.clone();
        if let Some(i) = l.iter().position(|w| alike(&w.title, &title, at_home)) {
            let mut o = l.remove(i);
            (o.worked, o.day) = (o.worked + 1, today());
            let old: Vec<String> = o.bad.iter().filter(|b| !new.bad.contains(b)).cloned().collect();
            o.bad = [new.bad.clone(), old].concat();
            o.bad.truncate(3);
            // The shorter way wins; so does the new one when the old one failed.
            let shorter = new.steps.len() < o.steps.len() || new.steps.len() == o.steps.len() && new.secs < o.secs;
            if o.failed > 0 || shorter && !lacks(&new.steps, &o.steps) {
                (o.steps, o.secs) = (new.steps, new.secs);
            }
            o.failed = 0;
            kept = o;
        }
        l.insert(0, kept.clone());
        save(&home, at_home, &l);
        trail::add(&format!("  learned: {} ({at_home})", kept.title));
        self.last = Some((kept, Instant::now()));
    }
    /// Whatever is done from now on belongs to no job, until the next one begins.
    pub fn rest(&mut self) {
        self.began = None;
    }
    /// "No, that's wrong", right after a job: what was just learned from it goes again.
    fn wrong(&mut self) {
        let (Some(home), Some((w, at))) = (self.home(), self.last.take()) else { return };
        if at.elapsed().as_secs() < 120 {
            trail::add(&format!("  forgets: {}", w.title));
            change(&home, &w, |w| {
                w.worked = w.worked.saturating_sub(1);
                w.failed = if w.worked < 1 { 2 } else { w.failed + 1 };
            });
        }
    }
    /// A button that has in its name what was typed, such as the name of a font or a person, is that one only this time.
    fn clean(&self, s: &str) -> String {
        let Some(g) = groups(s, &format!(r#"^(.*?)({OWN}) "([^"]+)"(.*)$"#)) else { return s.into() };
        let typed: HashSet<String> = self.hidden.iter().flat_map(|h| words(h)).filter(|w| letters(w) > 3 && !COMMON.contains(&&w[..])).collect();
        if words(&g[3]).iter().any(|w| typed.contains(w)) { format!("{}the {} that fits{}", g[1], g[2], g[4]) } else { s.into() }
    }
    /// What was asked with "…" for everything that was typed, searched for or picked, and for quotes, addresses and long numbers.
    fn plain(&self, t: &str) -> String {
        let t = terms::tidy(t);
        let mut s = swap(t.split("\n(").next().unwrap_or(""), r"\s+", " ");
        s = swap(&s, r#"["“][^"”]{2,200}["”]|\S+@\S+|https?://\S+|(?:~|[A-Za-z]:)?[\\/]\S+[\\/]\S+|\b\d[\d.,:/-]*\b"#, "…");
        let mut l = self.hidden.clone();
        l.sort_by_key(|h| std::cmp::Reverse(h.len()));
        let whole = |s: &str, w: &str| swap(s, &format!(r"(?<![\p{{L}}\p{{N}}]){}(?![\p{{L}}\p{{N}}])", safe(w)), "…");
        for h in l.iter().filter(|h| letters(h) > 2) {
            s = whole(&s, h);
        }
        // A label that was picked is seldom said in full: its telling words go too.
        for w in l.iter().flat_map(|h| words(h)).filter(|w| letters(w) > 3 && !COMMON.contains(&&w[..])).collect::<HashSet<_>>() {
            s = whole(&s, &w);
        }
        // A name in the middle of a sentence that is no place he worked in and no day: a person, a firm or a title.
        let homes: Vec<String> = self.steps.iter().map(|p| bones(&p.place)).collect();
        let parts: Vec<&str> = s.split(' ').collect();
        s = parts.iter().enumerate().map(|(i, w)| {
            let g = groups(w, r"(?-i)^(\W*)(\p{Lu}[\p{L}'’-]+)(\W*)$").filter(|_| i > 0 && !parts[i - 1].ends_with(['.', '?', '!']));
            match g {
                Some(g) if !homes.iter().any(|h| h.contains(&bones(&g[2]))) && !has(&g[2], r"^(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day|january|february|march|april|may|june|july|august|september|october|november|december)$") => format!("{}…{}", g[1], g[3]),
                _ => w.to_string(),
            }
        }).collect::<Vec<_>>().join(" ");
        s = swap(&s, r"…[.\w-]+", "…");
        s = swap(&s, r"\(?…\)?", "…");
        s = swap(&s, r"…(?:[ ,]*(?:and )?…)+", "…");
        s = swap(&s, r"^(?:(?:hey|hi|ok|okay|ronin|please|can you|could you|so|now|just)[,.]* +)+", "");
        let s = s.trim();
        if letters(s) > 110 { format!("{} …", first(s, 108).rsplit_once(' ').map_or("", |x| x.0)) } else { s.into() }
    }
    /// What you say about it yourself. None: it is something else.
    pub fn told(&mut self, text: &str, shell: &dyn Shell) -> Option<String> {
        let home = self.home()?;
        let t = swap(&terms::tidy(text), r"[.!?]+$", "");
        const PRE: &str = r"^(?:(?:hey|ok|okay|ronin|please|now|so)[,.]* +)*";
        if has(&t, &format!(r"{PRE}what (?:have you|did you|you have) learn(?:ed|t)?(?: so far| by yourself| until now)?$")) {
            let l = all(&home);
            let mut p: Vec<(usize, &str)> = vec![];
            for w in &l {
                match p.iter_mut().find(|x| x.1 == w.place) {
                    Some(x) => x.0 += 1,
                    None => p.push((1, &w.place)),
                }
            }
            p.sort_by_key(|x| std::cmp::Reverse(x.0));
            let Some(last) = l.iter().max_by_key(|w| &w.day) else { return Some("Nothing yet. After a job that worked I write down the way, and use it the next time.".into()) };
            let more = if p.len() > 5 { format!(" and {} more places", p.len() - 5) } else { String::new() };
            return Some(format!("{} way{} that worked, in {}{more}. The last one: {}.", l.len(), if l.len() == 1 { "" } else { "s" }, p.iter().take(5).map(|x| format!("{} ({})", x.1, x.0)).collect::<Vec<_>>().join(", "), last.title));
        }
        if let Some(g) = groups(&t, &format!(r"{PRE}forget (?:everything |all |what )?(?:that )?you(?:['’]ve| have)? learn(?:ed|t)(?: (?:about|in|on|for|with) (.+))?$")) {
            let mut p: Vec<String> = all(&home).into_iter().map(|w| w.place).filter(|p| g[1].is_empty() || names(&g[1], p) || same(p, &g[1])).collect();
            p.dedup();
            if p.is_empty() {
                return Some(if g[1].is_empty() { "I had learned nothing yet.".into() } else { format!("I have learned nothing about {}.", g[1]) });
            }
            // To the Recycle Bin, so a word heard wrong costs nothing.
            let gone: Vec<&str> = p.iter().filter(|p| shell.trash(&file(&home, p)).is_ok()).map(|p| &p[..]).collect();
            return Some(if gone.is_empty() { "I couldn't throw those notes away.".into() } else { format!("Forgotten: {}. It's in the Recycle Bin if you want it back.", gone[..gone.len().min(5)].join(", ")) });
        }
        self.teach(&home, text.trim())
    }
    /// "Remember how to do the weekly report: …", or "learn this" right after explaining something.
    fn teach(&self, home: &Path, text: &str) -> Option<String> {
        let t = swap(text, r"^(?:(?:hey|ok|okay|ronin|please|now)[,.]* +)+", "");
        const START: &str = r"^(?:(?:please )?(?:remember|learn|save) (?:this: ?)?)how (?:to|i|you|we) (?:can )?";
        let short = |s: &str| s.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
        let (name, how) = if let Some(g) = groups(&t, &format!(r"{START}([\s\S]{{2,80}}?)\s*(?::|;|\. | [-–—] |, first |\n)\s*([\s\S]{{3,}})$")) {
            (g[1].clone(), g[2].clone())
        } else if has(&t, &format!(r"{START}.{{2,80}}$")) {
            return Some("Tell me the steps too: say remember how to, the name, and then the steps.".into());
        } else if let Some(g) = groups(&t, r"^(?:learn|remember) this(?: as ([^:]{2,60}))?[.!]?$") {
            if self.said.is_empty() {
                return Some("Tell me how it goes first, and then say learn this.".into());
            }
            (if g[1].is_empty() { short(&self.said) } else { g[1].clone() }, self.said.clone())
        } else if let Some(g) = groups(&t, r"^learn this(?: as ([^:]{2,60}))?\s*[:,]\s*([\s\S]{3,})$") {
            (if g[1].is_empty() { short(&g[2]) } else { g[1].clone() }, g[2].clone())
        } else {
            return None;
        };
        if has(&format!("{name} {how}"), r"\b(?:pass(?:word|code|wd)|pin|secret|token|api key)\b\s*(?:is|=|:)\s*\S") {
            return Some("That has a password or key in it, and I don't keep those. Say it again without it.".into());
        }
        let n = swap(&swap(&name, r"[^\p{L}\p{N} -]", ""), r"\s+", " ");
        let n = first(n.trim(), 60).trim();
        if letters(n) < 2 {
            return Some("I need a name for it.".into());
        }
        if letters(&how) > 1500 {
            return Some("That is too long to keep. Give me a shorter version.".into());
        }
        let ok = put(&home.join(format!("how to {}.txt", n.to_lowercase())), &format!("# How to {n}, in your own words. Delete this file and Ronin forgets it.\n{}\n", how.trim()));
        Some(if ok { format!("Learned: how to {n}. Just ask me for it.") } else { "I couldn't save that.".into() })
    }
}
/// It says itself that it did not work, or ends with a question.
pub fn failed(reply: &str) -> bool {
    let t = reply.trim();
    t.is_empty() || t.ends_with('?') || has(t, r"\b(?:could ?n.t|could not|can.t|cannot|unable to|was ?n.t able|did ?n.t (?:work|find|change|open)|did not (?:work|find|change|open)|not found|failed|no such|i stopped|not (?:sure|certain) (?:whether|if|that))\b")
}
/// The how-to whose name is in the question.
fn taught(home: &Path, text: &str) -> Option<String> {
    let key = |s: &str| words(s).into_iter().filter(|w| w.len() > 1 && !["do", "my", "the", "to", "an", "of", "for", "in", "on", "it", "make", "create", "write", "get", "and", "our", "with", "how", "txt"].contains(&&w[..])).map(|w| if letters(&w) > 4 { w.strip_suffix('s').unwrap_or(&w).to_string() } else { w }).collect::<HashSet<_>>();
    let q = key(text);
    let fit = files(home, "how to ").into_iter().map(|n| (key(&n).intersection(&q).count(), key(&n).len(), n)).filter(|x| x.1 > 0 && x.0 * 4 >= x.1 * 3).max_by_key(|x| x.1)?.2;
    let t = std::fs::read_to_string(home.join(&fit)).ok()?;
    let t = t.split_once('\n')?.1.trim();
    Some(format!("(The user taught you {}, in their own words. Do it this way: {})", fit.trim_end_matches(".txt"), first(t, 1500)))
}
/// The name of a page's place.
pub fn site(u: &url::Url) -> Option<String> {
    u.host_str().map(|h| h.trim_start_matches("www.").to_lowercase())
}
/// Cuts a command line into its single commands and their words.
fn split(t: &str) -> Vec<Vec<String>> {
    let (mut out, mut w, mut open, mut quote) = (vec![vec![]], String::new(), false, None);
    fn word(out: &mut [Vec<String>], w: &mut String, open: &mut bool) {
        if std::mem::take(open) {
            out.last_mut().unwrap().push(std::mem::take(w))
        }
    }
    let mut l = t.chars().take(20_000);
    while let Some(c) = l.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (_, '`') if quote != Some('\'') => w.extend(l.next().filter(|c| *c != '\n')),
            (Some(_), c) => w.push(c),
            (None, '\'' | '"') => (quote, open) = (Some(c), true),
            (None, ' ' | '\t' | '\r') => word(&mut out, &mut w, &mut open),
            (None, '\n' | ';' | '|' | '&' | '(' | ')' | '{' | '}') => {
                word(&mut out, &mut w, &mut open);
                out.push(vec![])
            }
            (None, c) => {
                w.push(c);
                open = true
            }
        }
    }
    word(&mut out, &mut w, &mut open);
    out.retain(|p| !p.is_empty());
    out
}
/// A run that goes the same way but leaves out a button of it mostly began in a window where that part was done already. Then the whole way stays.
fn lacks(new: &[String], old: &[String]) -> bool {
    let set = |l: &[String]| l.iter().map(|s| bare(s)).collect::<HashSet<_>>();
    let (n, o) = (set(new), set(old));
    n.intersection(&o).count() * 2 >= n.len() && old.iter().any(|s| !s.ends_with(MAYBE) && has(s, r#"^(?:in [^:]{1,40}: )?(?:for each: )?click (?:button|menu item|option|tab|checkbox)[^"]*""#) && !n.contains(&bare(s)))
}
/// A round that comes again and again, such as four steps for each of ten rows, is told once.
fn folded(l: Vec<String>) -> Vec<String> {
    let b: Vec<String> = l.iter().map(|s| bare(s)).collect();
    if l.len() > 5 {
        for n in 2..=4 {
            for i in 0..(l.len() + 1).saturating_sub(2 * n) {
                if b[i..i + n] != b[i + n..i + 2 * n] {
                    continue;
                }
                let mut j = i + n;
                while j + n <= l.len() && b[j..j + n] == b[i..i + n] {
                    j += n
                }
                return folded([l[..i].to_vec(), vec![format!("for each: {}", l[i..i + n].join(", then "))], l[j..].to_vec()].concat());
            }
        }
    }
    l
}
/// A step without where it stands and how often it is done.
fn bare(s: &str) -> String {
    let s = s.replace(MAYBE, "");
    let label = groups(&s, r#""([^"]*)""#).map_or(String::new(), |g| g[1].to_lowercase());
    swap(&s, r#"^in [^:]{1,40}: |, for each$|"[^"]*"$"#, "").to_lowercase() + &label
}
fn bones(s: &str) -> String {
    words(s).concat()
}
fn same(a: &str, b: &str) -> bool {
    bones(a) == bones(b)
}
/// The words that tell what a request is about.
fn key(t: &str, place: &str) -> HashSet<String> {
    let p = words(place);
    words(t).into_iter().filter(|w| letters(w) > 2 && !EMPTY.contains(&&w[..]) && !p.contains(w) && w.parse::<u64>().is_err()).map(|w| {
        let w = if letters(&w) > 4 && !w.ends_with("ss") { w.strip_suffix('s').unwrap_or(&w) } else { &w };
        let w = if letters(w) > 6 { w.strip_suffix("ing").unwrap_or(w) } else { w };
        first(w, 7).to_string()
    }).collect()
}
fn alike(a: &str, b: &str, place: &str) -> bool {
    let (x, y) = (key(a, place), key(b, place));
    !x.is_empty() && x.intersection(&y).count() * 10 >= x.union(&y).count() * 6
}
/// The place is named in the request: "Linear", or "github" for github.com.
fn names(t: &str, place: &str) -> bool {
    let k = swap(&place.to_lowercase(), r"\.(?:com|org|net|io|ai|dev|app|co|in|de|uk|so)\b.*$", "");
    let k = k.rsplit('.').next().unwrap_or("");
    letters(k) > 1 && has(t, &format!(r"(?<![\p{{L}}\p{{N}}]){}(?![\p{{L}}\p{{N}}])", safe(k)))
}
/// The best first. A place that is named, or that he worked in last, needs less in common; a request that names another known place never gets this one's.
fn fits(t: &str, l: &[Way], near: &str) -> Vec<Way> {
    let there: HashSet<&str> = l.iter().map(|w| &w.place[..]).filter(|p| names(t, p)).collect();
    let mut out: Vec<(f64, &Way)> = l.iter().filter_map(|w| {
        let k = key(&w.title, &w.place);
        let n = k.intersection(&key(t, &w.place)).count();
        if n == 0 || !there.is_empty() && !there.contains(&w.place[..]) {
            return None;
        }
        let (share, home) = (n as f64 / k.len() as f64, there.contains(&w.place[..]) || !near.is_empty() && same(near, &w.place));
        (share >= if home { 0.4 } else { 0.75 } && (home || n > 1)).then(|| (share + if home { 0.5 } else { 0.0 } + (w.worked as f64 / 20.0).min(0.2) - w.failed as f64 * 0.3, w))
    }).collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|x| x.1.clone()).collect()
}

/// The day and the time on the clock here.
pub fn now() -> (String, String) {
    let t = crate::pc::unix();
    let t = t + crate::pc::zone(t);
    let ((y, m, d), s) = (crate::plan::date(t.div_euclid(86_400)), t.rem_euclid(86_400));
    (format!("{y}-{m:02}-{d:02}"), format!("{:02}:{:02}", s / 3600, s / 60 % 60))
}
fn today() -> String {
    now().0
}
// The files, in plain words, one for each place.
fn file(home: &Path, place: &str) -> PathBuf {
    home.join(format!("learned {}.txt", first(&swap(place, r"[^\p{L}\p{N} ._-]", ""), 60).trim_end_matches(['.', ' '])))
}
fn files(home: &Path, begin: &str) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(home).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with(begin) && n.ends_with(".txt")).collect();
    l.sort();
    l
}
fn all(home: &Path) -> Vec<Way> {
    files(home, "learned ").iter().flat_map(|n| read(&home.join(n))).collect()
}
fn read(f: &Path) -> Vec<Way> {
    let Ok(t) = std::fs::read_to_string(f) else { return vec![] };
    let Some(p) = groups(&t, r"^\x{feff}?# What worked in (.+?)\. Ronin") else { return vec![] };
    let mut out: Vec<Way> = vec![];
    for l in t.lines() {
        if let Some(s) = l.strip_prefix("## ") {
            out.push(Way { place: p[1].clone(), title: s.into(), worked: 1, ..Default::default() });
        }
        let Some(w) = out.last_mut() else { continue };
        if let Some(g) = groups(l, r"^worked (\d+)x(?:, failed (\d+)x since)?, last (\S*), (\d+) s$") {
            (w.worked, w.failed, w.day, w.secs) = (g[1].parse().unwrap_or(1), g[2].parse().unwrap_or(0), g[3].clone(), g[4].parse().unwrap_or(0));
        } else if let Some(g) = groups(l, r"^\d+\. (.+)$") {
            w.steps.push(g[1].clone());
        } else if let Some(s) = l.strip_prefix("did not work: ") {
            w.bad.push(s.into());
        }
    }
    out.retain(|w| !w.steps.is_empty());
    out
}
fn save(home: &Path, place: &str, l: &[Way]) {
    let f = file(home, place);
    if l.is_empty() {
        let _ = std::fs::remove_file(f);
        return;
    }
    let mut t = format!("# What worked in {place}. Ronin writes this himself after a job. Change a line, or delete it or the file, and he goes by that.\n");
    for w in l.iter().take(MOST) {
        t += &format!("\n## {}\nworked {}x{}, last {}, {} s\n", w.title, w.worked, if w.failed > 0 { format!(", failed {}x since", w.failed) } else { String::new() }, w.day, w.secs);
        for (i, s) in w.steps.iter().enumerate() {
            t += &format!("{}. {s}\n", i + 1);
        }
        for b in &w.bad {
            t += &format!("did not work: {b}\n");
        }
    }
    put(&f, &t);
}
fn put(f: &Path, t: &str) -> bool {
    let new = f.with_extension("new");
    f.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&new, t).is_ok() && std::fs::rename(&new, f).is_ok()
}
fn change(home: &Path, w: &Way, f: impl FnOnce(&mut Way)) {
    let mut l = read(&file(home, &w.place));
    let Some(i) = l.iter().position(|x| x.title == w.title) else { return };
    f(&mut l[i]);
    if l[i].failed > 1 {
        l.remove(i);
    }
    save(home, &w.place, &l);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    fn job(name: &str) -> Job {
        let d = std::env::temp_dir().join(format!("ronin-learn-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Job { folder: Some(d), ..Default::default() }
    }
    fn saw(j: &mut Job, tool: &str, a: Value, r: &str, was: &str) -> Option<String> {
        j.saw(tool, &Args(a), r, was, was)
    }
    fn send(j: &mut Job, who: &str, what: &str) {
        saw(j, "click", json!({"item": 3}), "Pressed button \"New message\".\nApp: Chatter", "Chatter");
        saw(j, "press_key", json!({"keys": "ctrl+m"}), "Pressed ctrl+m. Nothing in the window looks different.", "Chatter");
        saw(j, "do_steps", json!({"steps": [{"do": "type", "item": 4, "text": who}, {"do": "click", "item": 5}, {"do": "type", "item": 6, "text": what}]}), &format!("1. Written in \"To\". It says there now: \"{who}\"\n2. Pressed row \"{who} Miller\".\n3. Written in \"Message\". It says there now: \"{what}\""), "Chatter");
        saw(j, "click", json!({"item": 9}), "Pressed button \"Send\". New in the window:\nSent", "Chatter");
    }
    #[test]
    fn a_way_is_kept_and_offered() {
        let mut j = job("way");
        assert_eq!(j.begin("Please send a message to Anna that says dinner at 7 in Chatter"), "");
        send(&mut j, "Anna", "dinner at 7");
        j.end("Sent.");
        let f = std::fs::read_to_string(file(j.folder.as_ref().unwrap(), "Chatter")).unwrap();
        assert!(f.contains("1. click button \"New message\"\n2. type … in text box \"To\"\n3. click the row that fits\n4. type … in text box \"Message\"\n5. click button \"Send\"\ndid not work: press ctrl+m"), "{f}");
        assert!(!has(&f, "anna|miller|dinner"), "{f}");
        assert!(f.contains("## send a message to … that says … at … in Chatter"), "{f}");
        // The same kind of thing: the way comes along, and it counts.
        let b = j.begin("send a message in chatter to Bob: I'm late");
        assert!(b.contains("The way: 1. click button \"New message\"; 2. type …") && b.contains("Did not work there: press ctrl+m."), "{b}");
        send(&mut j, "Bob", "I'm late");
        j.end("Done.");
        assert_eq!(all(j.folder.as_ref().unwrap()).iter().map(|w| (w.worked, w.failed)).collect::<Vec<_>>(), [(2, 0)]);
        // Something else in the same program, and the same thing in another one, are left alone.
        assert_eq!(j.begin("what is the weather in Paris"), "");
        // It said that it did not work: then the way that was taken has failed, and the second time it goes.
        for left in [1, 0] {
            j.begin("send a message in chatter to Bob: again");
            send(&mut j, "Bob", "again");
            j.end("I couldn't send it.");
            assert_eq!(all(j.folder.as_ref().unwrap()).len(), left);
        }
        let _ = std::fs::remove_dir_all(j.folder.unwrap());
    }
    #[test]
    fn said_to_be_wrong_and_asked_about() {
        let mut j = job("wrong");
        let sh = crate::fake::TestShell::default();
        j.begin("sort the files by size in Folder View");
        saw(&mut j, "click", json!({}), "Pressed tab \"View\". New in the window:\nx", "Folder View");
        saw(&mut j, "click", json!({}), "Pressed menu \"Size\". New in the window:\nx", "Folder View");
        j.end("Sorted by size.");
        let t = j.told("What have you learned so far?", &sh).unwrap();
        assert!(t.starts_with("1 way that worked, in Folder View (1)."), "{t}");
        assert_eq!(j.told("forget what you learned about Excel", &sh).unwrap(), "I have learned nothing about Excel.");
        j.begin("No, that's wrong");
        assert_eq!(all(j.folder.as_ref().unwrap()), []);
        assert_eq!(j.told("what did you learn at school today", &sh), None);
        let _ = std::fs::remove_dir_all(j.folder.unwrap());
    }
    #[test]
    fn taught_by_you() {
        let mut j = job("taught");
        let sh = crate::fake::TestShell::default();
        assert_eq!(j.told("Remember how to do the weekly report: open sales.xlsx, copy the total, mail it to the team", &sh).unwrap(), "Learned: how to do the weekly report. Just ask me for it.");
        assert!(j.begin("please do my weekly report").contains("Do it this way: open sales.xlsx, copy the total"));
        assert_eq!(j.begin("what is a report"), "");
        j.begin("To book a room go to rooms.example and pick the blue one");
        assert_eq!(j.told("learn this as booking a room", &sh).unwrap(), "Learned: how to booking a room. Just ask me for it.");
        assert!(j.begin("booking a room for Monday").contains("pick the blue one"));
        assert!(j.told("remember how to log in: the password is hunter2", &sh).unwrap().contains("I don't keep those"));
        assert!(j.told("remember how to bake", &sh).unwrap().starts_with("Tell me the steps"));
        assert_eq!(j.told("remember that I like tea", &sh), None);
        let _ = std::fs::remove_dir_all(j.folder.unwrap());
    }
    #[test]
    fn sites_and_commands_without_content() {
        let mut j = job("site");
        j.begin("find rust parsers on github sorted by stars");
        saw(&mut j, "open_url", json!({"url": "https://github.com/search?type=repositories&q=rust+parsers&s=stars"}), "The page is open in the browser.", "");
        saw(&mut j, "click", json!({}), "Pressed link \"Rust parsers by Anna\". New in the window:\nx", "github.com");
        j.end("There they are.");
        let w = all(j.folder.as_ref().unwrap());
        assert_eq!((w[0].place.as_str(), w[0].steps[0].as_str(), w[0].steps[1].as_str()), ("github.com", "open https://github.com/search?type=repositories&q=…&s=…", "click the link that fits"));
        j.begin("turn holiday.mov into an mp4");
        saw(&mut j, "run_command", json!({"command": "Get-ChildItem C:\\x; ffmpeg.exe -i 'C:\\x\\holiday.mov' -crf 20 \"C:\\x\\holiday.mp4\""}), "Exit code 0", "");
        j.end("It is ready.");
        let w = all(j.folder.as_ref().unwrap());
        assert_eq!((w[0].place.as_str(), w[0].steps[0].as_str(), w[0].title.as_str()), ("ffmpeg", "run ffmpeg.exe -i … -crf …", "turn … into an mp4"));
        let _ = std::fs::remove_dir_all(j.folder.unwrap());
    }
    #[test]
    fn rounds_are_told_once() {
        let l: Vec<String> = ["open", "a", "b", "a", "b", "a", "b", "end"].map(String::from).into();
        assert_eq!(folded(l), ["open", "for each: a, then b", "end"]);
    }
}
