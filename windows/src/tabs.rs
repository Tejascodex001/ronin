//! The tabs of your browser, and those of Explorer, Notepad and the Terminal: what is open, go to one, close one.
//! And a page that opens without taking away what you are looking at.
use crate::desk::{Tab, Win};
use crate::everyday::browser;
use crate::screen;
use crate::text::{first, groups, has, swap, Args};
use crate::tools::{failed, Hands, NO};
use std::time::{Duration, Instant};

/// One tab as he was shown it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    win: Win,
    /// Its place in the window.
    n: usize,
    tab: Tab,
}
fn name(s: &str) -> String {
    // The browser adds what it knows about the tab itself.
    let s = swap(s, r"(?: - (?:Memory usage\b.*|High memory usage\b.*|Inactive tab\b.*|Sleeping\b.*|Unloaded\b.*|Pinned|Network error))+$", "");
    if s.trim().is_empty() { "(without a name)".into() } else { s.trim().into() }
}
/// All of them, the window in front first.
fn all(h: &mut Hands) -> Result<Vec<Shown>, String> {
    let mut l = screen::windows(h)?;
    l.retain(|w| !w.locked && (screen::closed(w).is_none() || crate::terminal::is(w)) && (browser(&w.exe) || ["explorer.exe", "notepad.exe", "windowsterminal.exe"].contains(&&w.exe[..])));
    l.sort_by_key(|w| !w.front);
    let mut out = vec![];
    for w in l {
        // One that is busy must not hide the tabs of the others.
        let t = h.desk()?.tabs(w.id).unwrap_or_default();
        out.extend(t.into_iter().enumerate().map(|(n, tab)| Shown { win: w.clone(), n, tab }));
    }
    Ok(out)
}
fn listed(l: &[Shown], all: &[Shown]) -> String {
    let several = all.iter().any(|t| t.win.id != all[0].win.id);
    l.iter().map(|t| {
        let k = all.iter().position(|x| x == t).map_or(0, |k| k + 1);
        format!("{k}. {}{}{}", first(&name(&t.tab.name), 120), if several { format!(" ({})", t.win.app) } else { String::new() }, if t.tab.front && t.win.front { ", in front" } else if t.tab.front { ", in front in its window" } else { "" })
    }).collect::<Vec<_>>().join("\n")
}
/// The tabs a few words mean: "this", a number of the last list, or words of the name in any order.
fn fits(said: &str, l: &[Shown], last: &[Shown]) -> Vec<Shown> {
    let q = said.trim().to_lowercase();
    if has(&q, r"^(?:this|current|front|active|the open)(?: (?:one|tab|page))?$") {
        return l.iter().filter(|t| t.tab.front && t.win.front).cloned().collect();
    }
    if let Some(g) = groups(&q, r"^(?:number |no\.? ?|#)?(\d{1,3})\.?$") {
        // The number was given for this name. When something else stands there now, it is no longer meant.
        return g[1].parse::<usize>().ok().and_then(|n| last.get(n.checked_sub(1)?)).and_then(|t| l.iter().find(|x| x.win.id == t.win.id && x.n == t.n && x.tab.name == t.tab.name)).cloned().into_iter().collect();
    }
    let same: Vec<_> = l.iter().filter(|t| name(&t.tab.name).to_lowercase() == q).cloned().collect();
    if !same.is_empty() {
        return same;
    }
    let w: Vec<_> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !["tab", "tabs", "the", "page", "https", "http", "www", "com"].contains(w)).collect();
    if w.is_empty() {
        return vec![];
    }
    l.iter().filter(|t| { let n = name(&t.tab.name).to_lowercase(); w.iter().all(|w| n.contains(w)) }).cloned().collect()
}
/// Tabs he could mean without a brain: exactly one has these words.
pub fn one(h: &mut Hands, said: &str) -> Option<String> {
    let l = all(h).ok()?;
    let f = fits(said, &l, &[]);
    (f.len() == 1).then(|| f[0].tab.name.clone())
}
fn shut(h: &mut Hands, t: &Shown) -> Result<(), String> {
    let count = |h: &mut Hands| h.desk().and_then(|d| d.tabs(t.win.id)).map_or(0, |l| l.len());
    let was = count(h);
    if h.desk()?.tab(t.win.id, t.n, &t.tab.name, true).is_err() {
        // It shows no cross. The keys do it, but only for a tab that is in front for sure.
        if !browser(&t.win.exe) {
            return Err("It has no button to close it.".into());
        }
        let d = h.desk()?;
        d.tab(t.win.id, t.n, &t.tab.name, false)?;
        std::thread::sleep(Duration::from_millis(150));
        if !d.tabs(t.win.id)?.get(t.n).is_some_and(|x| x.front && x.name == t.tab.name) {
            return Err("It did not come to the front.".into());
        }
        screen::calm(h)?;
        h.desk()?.keys(t.win.id, "ctrl+w")?;
    }
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(80));
        if count(h) < was {
            return Ok(());
        }
    }
    Err("It is still there. Perhaps the page asks something first.".into())
}
pub fn act(h: &mut Hands, a: &Args) -> String {
    let (what, which) = (a.text("action").to_lowercase(), a.text("which"));
    h.front.step(match &what[..] { "go" => "Going to a tab", "close" => "Looking for the tab", _ => "Looking at your tabs" });
    let l = match all(h) {
        Ok(l) => l,
        Err(e) => return failed(e),
    };
    let last = std::mem::replace(&mut h.tabs, l.clone());
    if l.is_empty() {
        return "No tabs were found: no browser, folder window, Notepad or Terminal is open, or it can't be asked. look_at_screen shows a window as it is.".into();
    }
    if what == "list" {
        return format!("Open tabs:\n{}", listed(&l, &l));
    }
    if what != "go" && what != "close" {
        return failed("The action is list, go or close.".into());
    }
    let f = fits(&which, &l, &last);
    if f.is_empty() {
        return failed(format!("No tab fits \"{}\". Open now:\n{}", first(&which, 60), listed(&l, &l)));
    }
    if f.len() > 1 && !(what == "close" && a.yes("all")) {
        return failed(format!("{} tabs fit. Say which by its number{}:\n{}", f.len(), if what == "close" { ", or set all to true if the user wants all of them closed" } else { "" }, listed(&f, &l)));
    }
    if what == "go" {
        let t = &f[0];
        let r = h.desk().and_then(|d| {
            d.tab(t.win.id, t.n, &t.tab.name, false)?;
            d.front(t.win.id)
        });
        return r.map_or_else(failed, |_| format!("Now in front: {}.", name(&t.tab.name)));
    }
    let names: Vec<_> = f.iter().map(|t| name(&t.tab.name)).collect();
    if !h.ask(&if f.len() == 1 { "Close this tab?".to_string() } else { format!("Close these {} tabs?", f.len()) }, &names.join("\n"), false) {
        return NO.into();
    }
    h.front.step(&if f.len() == 1 { "Closing a tab".to_string() } else { format!("Closing {} tabs", f.len()) });
    let mut done = vec![];
    // From the back, so that the places of the others stay right.
    for t in f.iter().rev() {
        if h.stop.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        match shut(h, t) {
            Ok(()) => done.push(name(&t.tab.name)),
            Err(e) if f.len() == 1 => return failed(format!("That tab was not closed. {e}")),
            Err(_) => {}
        }
    }
    if done.is_empty() {
        return failed("No tab was closed.".into());
    }
    let left = all(h).unwrap_or_default();
    let r = format!("Closed: {}.{}{}", done.join(", "), if done.len() < f.len() { format!(" {} did not close.", f.len() - done.len()) } else { String::new() }, if left.is_empty() { String::new() } else { format!(" That is done and needs no checking. Still open:\n{}", listed(&left, &left)) });
    h.tabs = left;
    r
}
pub const HINT: &str = "(This is the user's browser. To know what the page says, call browser_page: it gives all of it with its links at once, also what is out of sight. Use this list only to click and type.)";
/// The page in front in your browser as you see it, signed in, also what is scrolled out of sight.
pub fn page(h: &mut Hands) -> String {
    const CANNOT: &str = "Could not read the browser. No browser is open, or this one can't be asked. Use look_at_screen with the browser's name instead: that works with every browser.";
    h.front.step("Looking at your browser");
    let l = match screen::windows(h) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let Some(w) = l.iter().find(|w| browser(&w.exe) && !w.locked && !w.minimised).or(l.iter().find(|w| browser(&w.exe) && !w.locked)).cloned() else { return CANNOT.into() };
    if screen::private(&w) && !h.free() {
        return format!("{} is off limits: it holds passwords or sign-ins. The user must do that part.", w.app);
    }
    let Ok(p) = h.desk().and_then(|d| d.page(w.id)) else { return CANNOT.into() };
    if !p.url.starts_with("http") {
        return CANNOT.into();
    }
    h.know(&p.url);
    show(&p, has(&h.talk.asked, r"\b(?:show me|scroll|take me|bring me|go to|jump to|where)\b"))
}
fn show(p: &crate::desk::Page, sees: bool) -> String {
    let t = swap(&swap(&p.text.replace(['\u{fffc}', '\r'], "\n"), r"[ \t\u{a0}]*\n[ \t\u{a0}]*", "\n"), r"\n{3,}", "\n\n");
    let links: Vec<_> = p.links.iter().map(|l| (l.0.trim(), &l.1)).filter(|l| l.0.chars().count() > 14 && l.1.len() < 300).take(30).map(|l| format!("{} -> {}", first(l.0, 110), l.1)).collect();
    // Read out is not shown.
    let show = if sees { "\n\n(The user wants to SEE it, so telling is not enough: when it is a part of this page, bring it into view with scroll {\"to\":\"words of its heading\"}.)" } else { "" };
    format!("{}\n{}\n\n{}\n\nLinks on this page:\n{}{show}", p.url, p.title, first(t.trim(), 7000), links.join("\n"))
}
/// Opens a page, and leaves in front what is in front: the window, and in a browser the tab too.
pub fn behind(h: &mut Hands, open: &dyn Fn() -> Result<(), String>) -> Result<&'static str, String> {
    // You may have asked in Ronin's own window. Then it stays in front, and behind it what you saw there.
    let mine = h.desk()?.mine();
    let was = h.desk()?.windows()?.into_iter().find(|w| w.front || mine.is_some() && !w.minimised);
    let tabs = |h: &mut Hands, w: &Win| h.desk().and_then(|d| d.tabs(w.id)).unwrap_or_default();
    let Some(w) = was else { return open().map(|_| "The page is open in the browser.") };
    let own = if browser(&w.exe) { tabs(h, &w) } else { vec![] };
    let seen = own.iter().position(|t| t.front);
    open()?;
    let (start, mut settled) = (Instant::now(), None::<Instant>);
    let (mut back, mut kept) = (true, seen.is_none());
    // The browser comes forward a moment later, and some do it twice.
    while start.elapsed() < Duration::from_secs(6) && settled.is_none_or(|s| s.elapsed() < Duration::from_millis(700)) {
        std::thread::sleep(Duration::from_millis(60));
        if h.desk()?.windows()?.iter().any(|x| x.front && (mine.is_some() || x.id != w.id)) {
            back = h.desk()?.front(w.id).is_ok() && mine.is_none_or(|m| h.desk().is_ok_and(|d| d.again(m)));
            settled = Some(Instant::now());
        }
        if let Some(n) = seen {
            let now = tabs(h, &w);
            if now.len() > own.len() && now.get(n).is_some_and(|t| !t.front) {
                // A new one beside it moves nothing before it.
                // Its name may be another one now: some browsers say in it that a tab sleeps, or how big it is.
                kept = h.desk()?.tab(w.id, n, &now[n].name, false).is_ok();
                settled = Some(Instant::now());
            }
        }
    }
    Ok(match (settled.is_some(), back && kept) {
        (_, false) => "The page is open, but it is in front now: Windows did not let me put it behind.",
        (true, _) if seen.is_some() => "The page is open in a tab behind the one you are looking at.",
        _ => "The page is open in the browser, behind your window.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shown(id: u64, n: usize, name: &str, front: bool) -> Shown {
        Shown { win: Win { id, app: if id == 1 { "Microsoft Edge" } else { "Google Chrome" }.into(), front: id == 1, ..Default::default() }, n, tab: Tab { name: name.into(), front } }
    }
    #[test]
    fn the_page_in_front() {
        let p = crate::desk::Desk::page(&mut crate::fake::TestDesk::default(), 1).unwrap();
        assert_eq!(show(&p, false), "https://mail.example/inbox\nInbox\n\nAnn\n\nLunch on Friday?\n\nLinks on this page:\nAnn: Lunch on Friday? -> https://mail.example/1");
        assert!(show(&p, true).contains("wants to SEE it"));
    }
    #[test]
    fn which_tab_is_meant() {
        let l = vec![shown(1, 0, "Pull requests · GitHub - Memory usage - 120 MB", false), shown(1, 1, "Invoice 12 - Gmail", true), shown(2, 0, "GitHub", true), shown(2, 1, "Heat pumps - Inactive tab - 40 MB freed up", false)];
        let of = |s: &str| fits(s, &l, &l).iter().map(|t| (t.win.id, t.n)).collect::<Vec<_>>();
        assert_eq!(of("this tab"), [(1, 1)]);
        assert_eq!(of("github"), [(2, 0)]);
        assert_eq!(of("the gmail tab"), [(1, 1)]);
        assert_eq!(of("requests pull"), [(1, 0)]);
        assert_eq!(of("4"), [(2, 1)]);
        assert_eq!(of("heat pumps"), [(2, 1)]);
        assert!(of("memory").is_empty() && of("9").is_empty() && of("the tab").is_empty());
        // Another page stands in that place now.
        assert!(fits("1", &l, &[shown(1, 0, "News", false)]).is_empty());
        assert_eq!(listed(&l[1..3], &l), "2. Invoice 12 - Gmail (Microsoft Edge), in front\n3. GitHub (Google Chrome), in front in its window");
    }
}
