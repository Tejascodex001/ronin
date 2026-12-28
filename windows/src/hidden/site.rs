//! Tests a whole site in one go. What takes long in testing is the thinking between two clicks, so here there is none:
//! the brain writes all checks down once, this PC runs them side by side, and only what went wrong goes back to the brain.
use super::tester::{address, alone, refuse, risky};
use super::{Page, STOPPED};
use crate::text::{first, groups, has, swap, Args};
use crate::tools::{Hands, NO};
use crate::wire::Stop;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::Url;

const MOST: Duration = Duration::from_secs(240);
#[derive(Clone, Debug)]
pub struct Line {
    said: String,
    args: Args,
}
#[derive(Clone, Debug, Default)]
pub struct Check {
    name: String,
    phone: bool,
    lines: Vec<Line>,
    odd: Vec<String>,
}
/// How one check went.
#[derive(Clone, Default)]
struct Went {
    /// The line that failed.
    at: Option<usize>,
    why: String,
    shows: String,
    notes: Vec<String>,
    ran: bool,
}
fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

pub fn site(h: &mut Hands, a: &Args) -> String {
    static BUSY: Mutex<()> = Mutex::new(());
    let Ok(_one) = BUSY.try_lock() else { return "Another test of a site is still running.".into() };
    let Some(u) = address(&a.text("url")) else { return "That is not a web address or a page file.".into() };
    if let Some(no) = refuse(h, &u) {
        return no;
    }
    let plan = match a.0.get("plan") {
        Some(Value::Array(l)) => l.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
        _ => a.body("plan"),
    };
    h.talk.saw_outside = true;
    let r = if plan.trim().is_empty() { walk(h, &u) } else { run(h, &plan, &u) };
    h.talk.saw_private |= mine(h, &u);
    if h.stop.load(SeqCst) { STOPPED.into() } else { r }
}
fn mine(h: &Hands, u: &Url) -> bool {
    u.scheme() == "file" || crate::servers::mine(u) || h.tester.agreed.contains(&super::tester::place(u))
}

// The plan.

pub fn read(plan: &str) -> Vec<Check> {
    let (mut before, mut odd, mut l, mut lead): (Vec<Line>, Vec<String>, Vec<(Check, bool)>, bool) = Default::default();
    for raw in plan.lines() {
        let t = swap(raw.trim(), r"^(?:[-*•]|\d+[.)])\s+", "").trim().to_string();
        if t.is_empty() || t.starts_with("```") || t.starts_with("//") {
            continue;
        }
        if t.starts_with('#') {
            let mut n = t.trim_start_matches('#').trim().to_string();
            lead = has(&n, r"^(?:before\b|always\b|set-?up$)");
            if lead {
                continue;
            }
            let size = groups(&n, r"\s*\((phone|mobile|desktop|computer|both)(?: sizes?)?\)$").map_or(String::new(), |g| g[1].to_lowercase());
            if !size.is_empty() {
                n = swap(&n, r"\s*\([^()]*\)$", "");
            }
            l.push((Check { name: first(&n, 120).into(), phone: ["phone", "mobile"].contains(&size.as_str()), ..Default::default() }, size == "both"));
            continue;
        }
        let x = line(&t);
        if !lead && l.is_empty() {
            l.push((Check { name: "The plan".into(), ..Default::default() }, false));
        }
        match (x, lead) {
            (Some(x), true) => before.push(x),
            (None, true) => odd.push(t),
            (Some(x), _) => l.last_mut().unwrap().0.lines.push(x),
            (None, _) => l.last_mut().unwrap().0.odd.push(t),
        }
    }
    l.into_iter().filter(|c| !c.0.lines.is_empty() || !c.0.odd.is_empty()).flat_map(|(mut c, both)| {
        c.lines = [before.clone(), c.lines].concat();
        c.odd = [odd.clone(), c.odd].concat();
        if both { vec![c.clone(), Check { phone: true, ..c }] } else { vec![c] }
    }).collect()
}
fn bare(s: &str) -> String {
    let t = s.trim();
    let mut c = t.chars();
    match (c.next(), c.next_back()) {
        (Some(a), Some(b)) if [('"', '"'), ('\'', '\''), ('`', '`'), ('“', '”')].contains(&(a, b)) => c.as_str().to_string(),
        _ => t.to_string(),
    }
}
/// "Email = a@b.co", "Email: a@b.co", "a@b.co into Email"
fn pair(r: &str) -> Option<(String, String)> {
    if let Some(g) = groups(r, r#"^("[^"]+"|.+?)\s*=\s*([\s\S]*)$"#) {
        return Some((bare(&g[1]), bare(&g[2])));
    }
    if let Some(g) = groups(r, r#"^("[^"]*"|.+)\s+(?:in|into|from)\s+(?:the\s+)?(.+)$"#) {
        return Some((bare(&g[2]), bare(&g[1])));
    }
    groups(r, r#"^("[^"]+"|[^:]+):\s*([\s\S]*)$"#).map(|g| (bare(&g[1]), bare(&g[2])))
}
/// One line of the plan, also in the other ways a model may put it. None when it can't be read.
pub fn line(t: &str) -> Option<Line> {
    let made = |v: Value| Some(Line { said: t.into(), args: Args(v) });
    let named = |what: &str, r: &str| pair(r).and_then(|(n, v)| made(json!({"do": what, "name": n, "text": v})));
    if has(t, "^(?:go )?back$") {
        return made(json!({"do": "back"}));
    }
    if has(t, r"^(?:reload|refresh)\b") {
        return made(json!({"do": "reload"}));
    }
    if let Some(g) = groups(t, r"^(?:not see|don['’]?t see|do not see|should not see|no longer see|not)\s+(.+)$") {
        return made(json!({"do": "gone", "text": bare(&g[1])}));
    }
    let g = groups(t, r"^(open|go to|goto|visit|click|tap|type|enter|fill in|fill|choose|select|press|scroll|wait for|wait|see|should see|expect|value|count|at)\b\s*:?\s*([\s\S]*)$")?;
    let (what, r) = (g[1].to_lowercase(), g[2].trim());
    if r.is_empty() {
        return match what.as_str() {
            "scroll" | "wait" => made(json!({"do": what})),
            "enter" => made(json!({"do": "press", "keys": "enter"})),
            _ => None,
        };
    }
    match what.as_str() {
        "open" | "go to" | "goto" | "visit" => made(json!({"do": "open", "url": bare(r)})),
        "click" | "tap" => made(json!({"do": "click", "name": bare(r)})),
        "type" | "enter" | "fill in" | "fill" => named("type", r),
        "choose" | "select" => named("select", r),
        "press" => match groups(r, r"^((?:(?:cmd|command|meta|ctrl|control|alt|option|shift)\+)*(?:enter|return|escape|esc|tab|space|up|down|left|right|delete|backspace|home|end|pageup|pagedown|\S))(?:\s+(?:in|on)\s+(.+))?$") {
            Some(k) => made(json!({"do": "press", "keys": k[1], "name": bare(&k[2])})),
            None => made(json!({"do": "click", "name": bare(r)})),
        },
        "scroll" => {
            let d = swap(r, "^to (?:the )?", "");
            made(if has(&d, "^(?:up|down|top|bottom|left|right)$") { json!({"do": "scroll", "direction": d}) } else { json!({"do": "scroll", "name": bare(&d)}) })
        }
        "wait" if has(r, r"^\d") => made(json!({"do": "wait", "seconds": groups(r, r"^(\d+)").and_then(|g| g[1].parse::<u32>().ok()).unwrap_or(2)})),
        "wait" | "wait for" => made(json!({"do": "see", "text": bare(r), "seconds": 20})),
        "see" | "should see" | "expect" => made(json!({"do": "see", "text": bare(r)})),
        "value" => named("value", r),
        "count" => pair(r).filter(|p| p.1.trim().parse::<usize>().is_ok()).and_then(|(n, v)| made(json!({"do": "count", "name": n, "text": v}))),
        "at" => made(json!({"do": "at", "url": bare(r)})),
        _ => None,
    }
}
/// An address in the plan: from the front page on, or whole.
pub fn place(t: &str, base: &Url) -> Option<Url> {
    if has(t, "^(?:https?|file):") || base.scheme() == "file" && has(t, r"^(?:~|[a-z]:[/\\])") {
        return address(t);
    }
    if base.scheme() != "file" {
        return base.join(t).ok();
    }
    let t = t.trim_start_matches(['/', '\\']);
    if t.is_empty() { Some(base.clone()) } else { base.join(&t.replace('\\', "/")).ok() }
}

fn run(h: &mut Hands, plan: &str, base: &Url) -> String {
    let mut all = read(plan);
    if all.is_empty() {
        return "There is no check in that plan. Start each with a # line.".into();
    }
    if all.iter().all(|c| !c.odd.is_empty()) {
        let l: BTreeSet<_> = all.iter().flat_map(|c| c.odd.clone()).collect();
        return format!("Nothing was run. These lines can't be read: {}. Use the lines from the description of plan.", l.into_iter().take(12).collect::<Vec<_>>().join(" | "));
    }
    let mut said = String::new();
    if all.len() > 80 {
        said += "(Only the first 80 checks.)\n";
        all.truncate(80);
    }
    // Every question comes before the start, so nothing waits for a Yes in the middle.
    let mut asked = HashSet::new();
    for l in all.iter().flat_map(|c| &c.lines).filter(|l| l.args.text("do") == "open") {
        let Some(u) = place(&l.args.text("url"), base) else { return format!("Nothing was run: \"{}\" is not an address.", l.said) };
        if asked.insert(u.to_string()) && !(mine(h, &u) && u.scheme() != "file") {
            if let Some(no) = refuse(h, &u) {
                return no;
            }
        }
    }
    let local = mine(h, base);
    if !local && h.talk.saw_private {
        let typed: BTreeSet<_> = all.iter().flat_map(|c| &c.lines).filter(|l| ["type", "select"].contains(&l.args.text("do").as_str())).map(|l| l.said.clone()).collect();
        if !typed.is_empty() && !h.front.confirm("Fill in this site?", &format!("On {}:\n{}", base.host_str().unwrap_or("the site"), typed.into_iter().take(40).collect::<Vec<_>>().join("\n")), true) {
            return NO.into();
        }
    }
    h.front.step(&format!("Running {} check{} on {}", all.len(), s(all.len()), name(base)));
    let (t0, stop, agreed) = (Instant::now(), h.stop.clone(), h.tester.agreed.clone());
    let work = |i: &usize| if all[*i].odd.is_empty() { one(&all[*i], base, &stop, &agreed, t0) } else { Went::default() };
    let went = together(&(0..all.len()).collect::<Vec<_>>(), wide(local), work);
    // Checks that run side by side can get in each other's way, for example in one shared list. So what failed is tried once more, alone.
    let mut again: HashMap<usize, Went> = HashMap::new();
    if all.len() > 1 {
        for i in (0..all.len()).filter(|i| went[*i].at.is_some()) {
            if stop.load(SeqCst) || t0.elapsed() > MOST.mul_f64(0.75) {
                break;
            }
            let w = one(&all[i], base, &stop, &agreed, t0);
            if w.ran {
                again.insert(i, w);
            }
        }
    }
    let (mut wrong, mut shaky, mut right, mut left, mut notes): (Vec<String>, Vec<String>, Vec<String>, Vec<String>, Vec<(String, Vec<String>)>) = Default::default();
    for (i, c) in all.iter().enumerate() {
        let n = format!("{}{}", c.name, if c.phone { " (phone)" } else { "" });
        let w = &went[i];
        if !c.odd.is_empty() {
            left.push(format!("{n}: can't read {}", c.odd.iter().take(4).map(|o| format!("\"{}\"", first(o, 80))).collect::<Vec<_>>().join(", ")));
            continue;
        }
        if !w.ran {
            left.push(format!("{n}: {}", if w.why.is_empty() { "no time left" } else { &w.why }));
            continue;
        }
        let second = again.get(&i);
        for x in &second.unwrap_or(w).notes {
            match notes.iter_mut().find(|k| k.0 == *x) {
                Some(k) => k.1.push(n.clone()),
                None => notes.push((x.clone(), vec![n.clone()])),
            }
        }
        let Some(at) = w.at else {
            right.push(n);
            continue;
        };
        let tell = |w: &Went, at: usize| format!("at line {}, \"{}\": {}", at + 1, first(&c.lines[at].said, 160), w.why);
        match second.map(|x| (x, x.at)) {
            Some((_, None)) => shaky.push(format!("{n}: {} Alone, a moment later, it was right.", tell(w, at))),
            Some((x, Some(k))) if k != at || x.why != w.why => wrong.push(format!("WRONG  {n}\n  {}\n  Tried again alone: {}\n  The page then: {}", tell(w, at), tell(x, k), x.shows)),
            _ => wrong.push(format!("WRONG  {n}\n  {}\n  The page then: {}", tell(w, at), w.shows)),
        }
    }
    said += &format!("{} checks in {} s: {} right, {} wrong", all.len(), seconds(t0), right.len(), wrong.len());
    if !shaky.is_empty() {
        said += &format!(", {} unsure", shaky.len());
    }
    if !left.is_empty() {
        said += &format!(", {} not run", left.len());
    }
    said += ".\n";
    if !wrong.is_empty() {
        said += &format!("\n{}\n", wrong.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
        if wrong.len() > 12 {
            said += &format!("… and {} more wrong: {}\n", wrong.len() - 12, wrong[12..].iter().map(|w| w.lines().next().unwrap_or("").trim_start_matches("WRONG  ")).collect::<Vec<_>>().join("; "));
        }
        said += "A check can be wrong itself: see whether the page or the check is at fault before you call it a mistake of the site.\n";
    }
    if !shaky.is_empty() {
        said += &format!("\nUnsure (they may have got in each other's way, or the page is sometimes slow):\n- {}\n", shaky.join("\n- "));
    }
    if !left.is_empty() {
        said += &format!("\nNot run:\n- {}\n", left.iter().take(20).cloned().collect::<Vec<_>>().join("\n- "));
    }
    if !notes.is_empty() {
        said += &format!("\nThe page itself reported (may be meant so, such as a refusal of wrong input):\n{}\n", notes.iter().take(20).map(|(t, l)| format!("- {t} [{}{}]", l[..l.len().min(3)].join("; "), if l.len() > 3 { format!(" and {} more", l.len() - 3) } else { String::new() })).collect::<Vec<_>>().join("\n"));
    }
    if !right.is_empty() {
        said += &format!("\nRight: {}", right.join("; "));
    }
    said
}
fn seconds(t: Instant) -> u64 {
    t.elapsed().as_secs_f64().ceil() as u64
}
/// So many pages at once. A small PC gets one at a time.
fn wide(local: bool) -> usize {
    let n = std::thread::available_parallelism().map_or(2, |n| n.get());
    (n / 2).clamp(1, if local { 3 } else { 2 })
}
/// Does the same work for many, a few at a time, and gives the answers in their order.
fn together<K: Sync, R: Send + Default + Clone>(l: &[K], wide: usize, work: impl Fn(&K) -> R + Sync) -> Vec<R> {
    let (next, out) = (AtomicUsize::new(0), Mutex::new(vec![R::default(); l.len()]));
    std::thread::scope(|t| {
        for _ in 0..wide.min(l.len()) {
            t.spawn(|| {
                while let Some((i, k)) = Some(next.fetch_add(1, SeqCst)).and_then(|i| Some((i, l.get(i)?))) {
                    let r = work(k);
                    out.lock().unwrap()[i] = r;
                }
            });
        }
    });
    out.into_inner().unwrap()
}
/// Each check has a page of its own, with nothing left from the one before.
fn one(c: &Check, base: &Url, stop: &Stop, agreed: &HashSet<String>, t0: Instant) -> Went {
    if stop.load(SeqCst) || t0.elapsed() > MOST {
        return Went::default();
    }
    let go = || -> Result<Went, String> {
        let mut p = Page::fresh(stop, c.phone, agreed)?;
        let mut w = Went { ran: true, ..Went::default() };
        for (i, l) in c.lines.iter().enumerate() {
            let mut shut = String::new();
            if i == 0 && l.args.text("do") != "open" {
                p.start(base)?;
                shut = p.failed.clone();
            }
            let (ok, r) = if shut.is_empty() { p.check(&l.args, base)? } else { (false, format!("the front page did not open: {shut}")) };
            if ok {
                continue;
            }
            let (_, items, text) = p.look(false).unwrap_or_default();
            w.at = Some(i);
            w.shows = format!("{} · {}", p.url.as_ref().map_or("nothing".into(), name), if text.is_empty() { "(no text)".into() } else { flat(&text, 700) });
            if r.contains("There is no") || r.contains("fits several") {
                w.shows += &format!("\n  Its controls: {}", items.iter().take(40).map(|i| plain(i)).collect::<Vec<_>>().join(", "));
            }
            w.why = r;
            break;
        }
        w.notes = p.told();
        w.notes.extend(p.look(false).unwrap_or_default().0);
        Ok(w)
    };
    go().unwrap_or_else(|e| Went { why: e, ..Went::default() })
}
fn flat(t: &str, n: usize) -> String {
    first(&swap(t, r"\s*\n\s*", " / "), n).to_string()
}
fn plain(item: &str) -> String {
    swap(item, r"^\d+ ", "")
}
pub fn name(u: &Url) -> String {
    if u.scheme() == "file" {
        return u.to_file_path().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
    }
    let p = &u[url::Position::BeforePath..];
    if p == "/" || p.is_empty() { format!("{}{}", u.host_str().unwrap_or("/"), u.port().map_or(String::new(), |p| format!(":{p}"))) } else { p.to_string() }
}

// A walk through all pages.

#[derive(Clone, Default)]
struct Sheet {
    title: String,
    items: Vec<String>,
    text: String,
    bad: Vec<String>,
    small: Vec<String>,
    links: Vec<Url>,
    ran: bool,
}
fn walk(h: &mut Hands, base: &Url) -> String {
    h.front.step(&format!("Walking through {}", name(base)));
    let (local, stop, agreed, t0) = (mine(h, base), h.stop.clone(), h.tester.agreed.clone(), Instant::now());
    let limit = if local { 40 } else { 12 };
    let mut queue = VecDeque::from([base.clone()]);
    let mut known = HashSet::from([key(base)]);
    let (mut from, mut kinds): (HashMap<String, String>, HashMap<String, usize>) = Default::default();
    let (mut pages, mut alike, mut shy): (Vec<(Url, Sheet)>, usize, BTreeSet<String>) = Default::default();
    while !queue.is_empty() && pages.len() < limit && !stop.load(SeqCst) && t0.elapsed() < MOST.mul_f64(0.6) {
        let now: Vec<Url> = queue.drain(..queue.len().min(limit - pages.len())).collect();
        for (u, p) in now.iter().zip(together(&now, wide(local), |u| visit(u, &stop, &agreed, t0))) {
            for l in &p.links {
                if !inside(l, base) || !known.insert(key(l)) {
                    continue;
                }
                if risky(l.path()) {
                    shy.insert(name(l));
                    continue;
                }
                if has(l.path(), r"\.(?:pdf|zip|exe|msi|dmg|pkg|csv|xlsx?|docx?|pptx?|png|jpe?g|gif|svg|webp|mp[34]|xml|json|txt|ics)$") {
                    continue;
                }
                // Hundreds of products or posts are one kind of page: a few of them are enough.
                let deep = l.path().split('/').filter(|p| !p.is_empty()).count();
                let kind = swap(l.path(), r"\d+|[0-9a-f-]{20,}", "N");
                let dir = format!("in {}", l.path().rsplit_once('/').map_or("", |d| d.0));
                let k = kinds.entry(kind.clone()).and_modify(|n| *n += 1).or_insert(1).to_owned();
                let d = kinds.entry(dir).and_modify(|n| *n += 1).or_insert(1).to_owned();
                if k > 3 && kind != l.path() || k > 4 || d > 8 && deep > 1 {
                    alike += 1;
                    continue;
                }
                from.insert(key(l), name(u));
                queue.push_back(l.clone());
            }
            pages.push((u.clone(), p));
        }
    }
    if let [(_, p)] = &pages[..] {
        if p.items.is_empty() && p.text.is_empty() && !p.bad.is_empty() {
            return format!("{}{}", p.bad[0], alone(base));
        }
    }
    if pages.is_empty() {
        return "The site could not be opened.".into();
    }
    let (mut shown, mut count, n) = (HashSet::new(), 0, pages.len());
    let body: Vec<String> = pages.iter().map(|(u, p)| {
        // The menu is on every page; it is told once.
        let new: Vec<String> = p.items.iter().map(|i| plain(i)).filter(|i| shown.insert(i.clone())).collect();
        count += p.bad.iter().chain(&p.small).collect::<HashSet<_>>().len();
        let mut bad: Vec<String> = vec![];
        for x in p.bad.iter().chain(&p.small) {
            if !bad.iter().any(|b| b.starts_with(x.as_str())) {
                bad.push(format!("{x}{}", match (p.bad.contains(x), p.small.contains(x)) { (true, true) => "", (true, _) => " [computer size]", _ => " [phone size]" }));
            }
        }
        let mut t = format!("{}  \"{}\"", name(u), first(&p.title, 80));
        if p.bad.iter().any(|b| b.contains("error 4")) {
            t += &format!("  (linked from {})", from.get(&key(u)).map_or("the start", String::as_str));
        }
        t += "\n";
        bad.iter().take(12).for_each(|b| t += &format!("  PROBLEM: {b}\n"));
        if !new.is_empty() {
            t += &format!("  Controls: {}{}\n", new.iter().take(30).cloned().collect::<Vec<_>>().join(", "), if new.len() > 30 { format!(", and {} more", new.len() - 30) } else { String::new() });
        }
        t + "  Text: " + &if p.text.is_empty() { "(none)".into() } else { flat(&p.text, if n > 12 { 160 } else { 420 }) }
    }).collect();
    let mut said = format!("{n} page{} at computer and phone size in {} s, {}.", s(n), seconds(t0), if count == 0 { "nothing broke by itself".into() } else { format!("{count} problem{}", s(count)) });
    if alike > 0 {
        said += &format!(" {alike} more of the same kind left out.");
    }
    if !queue.is_empty() {
        said += &format!(" {} found but not opened: too many.", queue.len());
    }
    if !shy.is_empty() {
        said += &format!(" Not opened, because opening may change something: {}.", shy.into_iter().take(8).collect::<Vec<_>>().join(", "));
    }
    format!("{said}\n\n{}\n\nThis shows only what breaks by itself, not whether the site does the right thing. For that, write one plan with all checks.", body.join("\n"))
}
fn visit(u: &Url, stop: &Stop, agreed: &HashSet<String>, t0: Instant) -> Sheet {
    let mut x = Sheet { ran: true, ..Sheet::default() };
    if t0.elapsed() > MOST.mul_f64(0.75) {
        x.bad.push("No time left to open it.".into());
        return x;
    }
    let mut p = match Page::fresh(stop, false, agreed) {
        Ok(p) => p,
        Err(e) => {
            x.bad.push(e);
            return x;
        }
    };
    for small in [false, true] {
        p.notes.clear();
        if p.shape(small).and_then(|_| p.start(u)).is_err() {
            break;
        }
        let mut bad = p.told();
        if !p.failed.is_empty() {
            bad = vec![format!("It did not open: {}", p.failed)];
        } else {
            if p.status >= 400 {
                bad.insert(0, format!("The server answered with error {}.", p.status));
            }
            if p.open > 0 {
                bad.push(format!("{} request{} got no answer.", p.open, s(p.open)));
            }
        }
        let shut = !p.failed.is_empty();
        let (more, items, text) = if shut { Default::default() } else { p.look(true).unwrap_or_default() };
        bad.extend(more);
        if small {
            x.small = bad;
        } else {
            (x.bad, x.items, x.text, x.title) = (bad, items, text, p.title());
            x.links = p.ask(&[], "return __ronin.links()").and_then(|l| Some(l.as_array()?.iter().filter_map(|l| Url::parse(l.as_str()?).ok()).collect())).unwrap_or_default();
        }
        if shut {
            break;
        }
    }
    x
}
/// One page, whatever stands behind the # in its address, unless that is where the app keeps its pages.
fn key(u: &Url) -> String {
    let mut u = u.clone();
    if !u.fragment().is_some_and(|f| f.starts_with('/') || f.starts_with("!/")) {
        u.set_fragment(None);
    }
    u.as_str().trim_end_matches('/').to_string()
}
fn inside(u: &Url, base: &Url) -> bool {
    if base.scheme() == "file" {
        let (Ok(p), Ok(b)) = (u.to_file_path(), base.to_file_path()) else { return false };
        let root = crate::paths::project(&b).or_else(|| b.parent().map(Into::into)).unwrap_or_default();
        return u.scheme() == "file" && has(&p.to_string_lossy(), r"\.html?$") && crate::paths::under(&p, &root);
    }
    u.origin() == base.origin()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_plan_is_read() {
        let c = read("# before each\nopen /login\ntype Name = Jo\n\n# Sign up works (both)\n- open /signup\n1. type a@b.co into the Email\nchoose Country: India\nclick \"Sign up\"\npress ctrl+k in Search\nenter\nsee Welcome\ndon't see Error\nvalue Total = 12\ncount Apple = 2\nwait 3\nwait for Done\nat /home\nscroll to the bottom\nback\n# Odd\ndance a little");
        assert_eq!(c.len(), 3);
        assert_eq!((c[0].name.as_str(), c[0].phone, c[1].phone, c[0].lines.len()), ("Sign up works", false, true, 17));
        assert_eq!(c[2].odd, ["dance a little"]);
        let a: Vec<String> = c[0].lines.iter().map(|l| l.args.0.to_string()).collect();
        for x in [r#"{"do":"type","name":"Email","text":"a@b.co"}"#, r#"{"do":"select","name":"Country","text":"India"}"#, r#"{"do":"click","name":"Sign up"}"#, r#"{"do":"press","keys":"ctrl+k","name":"Search"}"#, r#"{"do":"press","keys":"enter"}"#, r#"{"do":"gone","text":"Error"}"#, r#"{"do":"count","name":"Apple","text":"2"}"#, r#"{"do":"wait","seconds":3}"#, r#"{"do":"see","text":"Done","seconds":20}"#, r#"{"do":"scroll","direction":"bottom"}"#, r#"{"do":"back"}"#] {
            assert!(a.contains(&x.to_string()), "{x} in {a:#?}");
        }
        assert!(read("").is_empty() && line("").is_none() && line("count Apple = many").is_none());
    }
    #[test]
    fn places_in_a_plan() {
        let b = Url::parse("http://localhost:3000/shop/").unwrap();
        assert_eq!(place("/a?b#c", &b).unwrap().as_str(), "http://localhost:3000/a?b#c");
        assert_eq!(name(&b), "/shop/");
        assert_eq!(key(&Url::parse("http://x.y/a/#top").unwrap()), "http://x.y/a");
        assert_eq!(key(&Url::parse("http://x.y/#/a").unwrap()), "http://x.y/#/a");
        assert_eq!(together(&[1, 2, 3, 4, 5], 3, |n| n * 2), [2, 4, 6, 8, 10]);
    }
}
