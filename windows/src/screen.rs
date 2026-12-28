//! Looking at windows and working in them. What the brain sees is a short list with numbers; a number stays with its control from look to look.
//! After every act it is told only what is different now, so it needn't read the whole window again.
use crate::desk::{Item, Look, Press, Rect, Sign, Way, Win};
use crate::{everyday, eyes, sight};
use crate::text::{first, has, letters, words, Args};
use crate::tools::{failed, Hands, NO};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const FOR_USER: &str = "That is a check that a person is there, so only the user does it. Fill in everything else first, then call wait_for_user.";
const SECRET: &str = "That is a password box. The user must fill it in: call wait_for_user.";
const NONE: &str = "Look at the window first with look_at_screen.";

/// Buttons that send, spend, delete, publish or agree to something.
pub fn serious(s: &str) -> bool {
    if letters(s) < 60 && has(s, r"^(?:clear|reset|remove) (?:\w+ ){0,2}(?:search|filters?|selection|query|input)(?: (?:text|box|field|bar|button))?$|^clear text$") && !grave(s) {
        return false;
    }
    has(s, r"\b(send|post|publish|reply|submit|pay|payment|buy|order|book|checkout|purchase|subscribe|unsubscribe|donate|transfer|withdraw|confirm|delete|remove|erase|trash|bin|discard|empty|(?<!mostly |partly )clear|reset|share|invite|call|dial|install|uninstall|update|upgrade|accept|agree|allow|approve|authori[sz]e|grant|merge|deploy|run|execute|log ?out|sign ?out|log ?in|sign ?in|sign ?up|register|block|report|archive|cancel (order|subscription|booking)|restart|shut ?down|quit|save|replace|overwrite|upload|follow|unfollow|like|comment|join|leave|connect|disconnect|move to|turn (on|off)|enable|disable|yes|ok|continue|proceed|place|bid|rent|tweet|retweet|repost|don['’]t save)\b|\badd (?:people|members?|collaborators?|users?|guests?)\b|\badd .{1,60} to (?:this |the |your )?(?:repo(?:sitory)?|team|organi[sz]ation|group|project|workspace|channel|server)\b")
}
/// Of these, the ones that ask even when you named the button yourself: what they do can't be taken back.
pub(crate) fn grave(s: &str) -> bool {
    has(s, r"\b(send|post|publish|submit|pay|payment|buy|order|book|checkout|purchase|subscribe|donate|transfer|withdraw|delete|erase|empty|discard|don['’]t save|share|invite|uninstall|agree|allow|approve|authori[sz]e|grant|merge|deploy|shut ?down|restart|place|bid|rent|tweet|repost|overwrite|replace)\b")
}
/// "I'm not a robot" boxes and picture puzzles.
pub(crate) fn person(t: &str) -> bool {
    letters(t) < 300 && has(t, r"\bnot a robot\b|\b(verify|confirm|prove)( that)? you('re| are) (a )?human\b|\bi am (a )?human\b|\b(re|h)?captcha\b.*\bchallenge\b|\bchallenge\b.*\b(re|h)?captcha\b|\bsecurity challenge\b|\bverification challenge\b|\baudio challenge\b|\bselect all (images|squares)\b|\bpress (and|&) hold\b")
}
/// Programs that hold passwords.
pub(crate) fn private(w: &Win) -> bool {
    has(&format!("{} {}", w.exe, w.app), r"1password|bitwarden|dashlane|lastpass|keepass|enpass|nordpass|proton ?pass|\bcredentialuibroker")
}
/// Windows in which typing means running something, past the rules for commands.
pub(crate) fn closed(w: &Win) -> Option<&'static str> {
    let e = w.exe.to_lowercase();
    let e = e.as_str();
    if crate::terminal::is(w) {
        return Some("That is a terminal. Nothing was typed. Run a command in it with terminal_command: it types it, checks that it arrived and presses Enter.");
    }
    if crate::overdrive::on() {
        return ["consent.exe", "credentialuibroker.exe", "logonui.exe"].contains(&e).then_some("Windows lets only the user work in that window.");
    }
    if private(w) {
        return Some("That one is off limits: it holds passwords or sign-ins. The user must do that part.");
    }
    if ["regedit.exe", "mmc.exe", "gpedit.exe", "taskmgr.exe", "consent.exe", "credentialuibroker.exe", "sechealthui.exe", "securityhealthhost.exe"].contains(&e) {
        return Some("That window belongs to the settings and the safety of Windows, so only the user works in it.");
    }
    (e == "explorer.exe" && has(&w.title, r"^(run|ausführen|exécuter|ejecutar|executar|esegui|uitvoeren)$")).then_some("I don't use the Run box. Use open_app or run_command.")
}
/// These have a terminal or can run scripts, so typing and running there always asks.
fn coder(w: &Win) -> bool {
    has(&w.exe, r"^(?:code|code - insiders|vscodium|cursor|windsurf|zed|kiro|antigravity|studio64|devenv|sublime_text|(?:idea|pycharm|webstorm|phpstorm|clion|goland|rider|rubymine|rustrover|datagrip|fleet)(?:64)?)\.exe$")
}
/// Programs for writing, in which Enter is only a new line.
fn editor(w: &Win) -> bool {
    ["notepad.exe", "winword.exe", "excel.exe", "powerpnt.exe", "code.exe", "cursor.exe", "notepad++.exe", "wordpad.exe", "soffice.bin", "obsidian.exe", "calculatorapp.exe", "calc.exe", "devenv.exe", "sublime_text.exe"].contains(&w.exe.as_str())
}

/// The newest look at a window, with the numbers the brain knows.
#[derive(Default)]
pub struct Seen {
    pub(crate) look: Look,
    /// Shown number to place in the list.
    pub(crate) at: HashMap<u32, usize>,
    /// The number of each item, 0 for plain text.
    pub(crate) nums: Vec<u32>,
    pub(crate) next: u32,
    lines: Vec<String>,
}
fn known(i: &Item) -> (&str, &str, bool) {
    (&i.kind, &i.name, i.writes)
}
impl Seen {
    pub(crate) fn new(look: Look, old: Option<&Seen>) -> Seen {
        // The same control keeps its number: the first "Reply" stays the first "Reply".
        let mut had: HashMap<_, std::collections::VecDeque<u32>> = HashMap::new();
        if let Some(o) = old {
            for (i, n) in o.look.items.iter().zip(&o.nums).filter(|x| *x.1 > 0) {
                had.entry(known(i)).or_default().push_back(*n);
            }
        }
        let mut s = Seen { next: old.map_or(1, |o| o.next), ..Default::default() };
        for (k, i) in look.items.iter().enumerate() {
            let n = if !(i.works || i.writes) || !i.enabled {
                0
            } else {
                had.get_mut(&known(i)).and_then(|q| q.pop_front()).unwrap_or_else(|| {
                    s.next += 1;
                    s.next - 1
                })
            };
            if n > 0 {
                s.at.insert(n, k);
            }
            s.nums.push(n);
            // Some providers repeat a row's full label as its first text child.
            // Keep the raw tree for hit testing and safety, and every numbered control.
            if n == 0 && i.kind == "text" && i.state.is_empty() && !i.password
                && (i.value.is_empty() || i.value == i.name) && !i.name.is_empty()
                && i.name.len() <= 160 && k > 0 && s.nums[k - 1] != 0
                && i.depth > look.items[k - 1].depth && i.name == look.items[k - 1].name
            {
                continue;
            }
            s.lines.push(line(i, n));
        }
        s.look = look;
        s
    }
    fn head(&self) -> String {
        let w = &self.look.win;
        format!("App: {}\nWindow: {}{}", w.app, first(&w.title, 160), self.look.url.as_ref().map_or(String::new(), |u| format!("\nPage: {}", first(u, 300))))
    }
    fn text(&self, room: usize) -> String {
        let mut out = self.head();
        if crate::everyday::browser(&self.look.win.exe) {
            out = format!("{}\n{}{out}", crate::tabs::HINT, if self.look.win.title.contains("YouTube") { format!("{}\n", crate::player::TUBE) } else { String::new() });
        }
        if self.look.items.is_empty() {
            return out + "\nIt shows nothing that I can read. A picture of it may help.";
        }
        let mut left = room.saturating_sub(letters(&out));
        for (k, l) in self.lines.iter().enumerate() {
            let n = letters(l) + 1;
            if n > left {
                out += &format!("\n[{} omitted. Scroll or use find.]", self.lines.len() - k);
                return out;
            }
            left -= n;
            out.push('\n');
            out += l;
        }
        if self.look.cut {
            out += "\n[Scroll for more.]";
        }
        out
    }
    pub(crate) fn item(&self, n: u32) -> Option<&Item> {
        self.at.get(&n).map(|&k| &self.look.items[k])
    }
}
fn line(i: &Item, n: u32) -> String {
    let mut s = if n > 0 { format!("{n} {}", i.kind) } else if ["text", "document"].contains(&i.kind.as_str()) { String::new() } else { i.kind.clone() };
    let name = first(&i.name, if n > 0 { 160 } else { 1200 });
    if !name.is_empty() {
        if s.is_empty() {
            s = name.to_string();
        } else {
            s += &format!(" \"{name}\"");
        }
    }
    if i.password {
        s += " (password, only for the user)";
    } else if !i.value.is_empty() && i.value != i.name {
        s += &format!(" = \"{}\"", first(&i.value, if i.writes { 1500 } else { 300 }));
    }
    if !i.state.is_empty() {
        s += &format!(" [{}]", i.state);
    }
    if i.focused && i.writes {
        s += " [cursor]";
    }
    if !i.enabled && (i.works || i.writes || !matches!(i.kind.as_str(), "text" | "group" | "image" | "document")) {
        s += " [greyed out]";
    }
    s
}

#[derive(Default)]
pub struct Screen {
    seen: HashMap<u64, Seen>,
    /// The window he works in.
    now: Option<u64>,
    /// Said yes to already in this answer.
    yes: std::collections::HashSet<String>,
    /// Which way he scrolled last, and when: for "a bit more".
    pub rolled: Option<(Way, std::time::Instant)>,
    /// He was told once that a page is read whole and not by scrolling.
    turned: bool,
    /// The numbers on the screen.
    pub tags: crate::numbers::Tags,
    pub sight: crate::sight::Sight,
}
impl Screen {
    /// The window he looked at last.
    pub(crate) fn now(&self) -> Option<&Seen> {
        self.seen.get(&self.now?)
    }
    /// Where he works: the site in a browser, else the program.
    pub fn place(&self) -> String {
        self.now().map_or(String::new(), |s| s.look.url.as_ref().filter(|_| everyday::browser(&s.look.win.exe)).and_then(|u| url::Url::parse(u).ok()).and_then(|u| crate::learn::site(&u)).unwrap_or_else(|| s.look.win.app.clone()))
    }
    pub fn fresh(&mut self) {
        self.yes.clear();
        self.turned = false;
        self.sight.given = None;
    }
    pub fn forget(&mut self) {
        *self = Screen::default();
    }
}
fn stopped(h: &Hands) -> bool {
    h.stop.load(std::sync::atomic::Ordering::SeqCst)
}
fn rest(h: &Hands, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end && !stopped(h) {
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn listed(l: &[Win]) -> String {
    let mut out = String::new();
    for w in l {
        out += &format!("\n{}: {}{}{}{}", w.app, first(&w.title, 120), if w.front { " [in front]" } else { "" }, if w.minimised { " [minimised]" } else { "" }, if w.locked { " [runs as administrator, closed to me]" } else { "" });
    }
    out
}
pub(crate) fn windows(h: &mut Hands) -> Result<Vec<Win>, String> {
    let l = h.desk()?.windows()?;
    Ok(l.into_iter().filter(|w| w.exe != "ronin.exe").collect())
}
pub fn open_apps(h: &mut Hands) -> String {
    match windows(h) {
        Ok(l) if l.is_empty() => "No window is open.".into(),
        Ok(l) => format!("Open windows:{}", listed(&l)),
        Err(e) => e,
    }
}
fn pick(l: &[Win], want: &str) -> Option<Win> {
    let w = plain_name(want);
    if w.is_empty() {
        return l.iter().find(|w| w.front).or(l.iter().find(|w| !w.minimised)).cloned();
    }
    let exact = |x: &&Win| x.app.to_lowercase() == w || x.exe.trim_end_matches(".exe") == w;
    l.iter().find(exact).or_else(|| l.iter().find(|x| x.app.to_lowercase().contains(&w) || x.title.to_lowercase().contains(&w))).cloned()
}
/// The window you were in before you called him, if he may touch it.
pub fn ahead(h: &mut Hands) -> Option<Win> {
    pick(&windows(h).ok()?, "").filter(|w| closed(w).is_none())
}
/// Puts a window somewhere else on the screen.
pub fn arrange(h: &mut Hands, a: &Args) -> String {
    let Some((spot, said)) = everyday::spot(&a.text("where")) else { return "Nothing was done: say left, right, top, bottom, maximise, minimise, restore or next_screen.".into() };
    let l = match windows(h) {
        Ok(l) => l,
        Err(e) => return failed(e),
    };
    let Some(w) = pick(&l, &a.text("name")) else { return "Nothing was done: no such window is open.".into() };
    if let Some(no) = closed(&w) {
        return failed(no.into());
    }
    h.desk().and_then(|d| d.place(w.id, spot)).map_or_else(failed, |_| format!("{} is {said}.", w.app))
}
/// It names next to nothing, like a game or a window onto another computer. What Windows can read in its picture is all there is.
fn silent(l: &Look) -> bool {
    !l.cut && !l.win.locked && !l.items.iter().any(|i| i.writes || i.password || i.kind == "document") && l.items.iter().filter(|i| i.kind != WORD && !i.name.trim().is_empty()).count() <= 10
}
fn add_word(l: &mut Look, t: String, at: Rect) {
    let (x, y) = (at.0 + at.2 / 2, at.1 + at.3 / 2);
    // One sign alone is mostly an icon misread, and what the window names itself is there already.
    let there = |i: &Item| !i.name.trim().is_empty() && i.at.3 < 90 && x >= i.at.0 && x < i.at.0 + i.at.2 && y >= i.at.1 && y < i.at.1 + i.at.3;
    if t.chars().filter(|c| c.is_alphanumeric()).count() > 1 && l.items.len() < 120 && !l.items.iter().any(there) {
        l.items.push(Item { kind: WORD.into(), name: first(&t, 160).into(), enabled: true, works: true, at, depth: 1, ..Default::default() });
    }
}
/// Words read in a picture: there is no control behind them that I know, only a spot.
pub(crate) const WORD: &str = "word";
/// Uses a thing of the last look.
pub(crate) fn touch(h: &mut Hands, id: u64, i: &Item, how: Press) -> Result<bool, String> {
    if i.kind == WORD {
        calm(h)?;
        return h.desk()?.press_at(id, i.at.0 + i.at.2 / 2, i.at.1 + i.at.3 / 2, how);
    }
    h.desk()?.press(id, i.id, how)
}
/// Fresh eyes on a window; answers with the old look.
pub(crate) fn again(h: &mut Hands, id: u64) -> Result<Option<Seen>, String> {
    let t0 = Instant::now();
    loop {
        match once(h, id) {
            Err(e) if slow(&e) && t0.elapsed().as_secs() < 6 && !stopped(h) => rest(h, 250),
            r => return r,
        }
    }
}
/// Busy, but not gone: opening something for the first time on a slow disk takes a few seconds.
fn slow(e: &str) -> bool {
    ["not responding", "took too long", "still busy"].iter().any(|w| e.contains(w))
}
fn once(h: &mut Hands, id: u64) -> Result<Option<Seen>, String> {
    // A new window in front after a click might belong to another app.
    if h.guest.is_some() && !windows(h)?.iter().any(|w| w.id == id && !w.locked && h.apps.contains(&format!("{}:{}", w.exe, w.app))) {
        return Err("Look at the new window first so the user can allow it.".into());
    }
    let mut look = h.desk()?.look(id)?;
    if h.guest.is_some() && !h.apps.contains(&format!("{}:{}", look.win.exe, look.win.app)) { return Err(NO.into()) }
    if !look.win.minimised && silent(&look) {
        // A window that can't be read this way stays as it is.
        for (t, at) in h.desk()?.words(id).unwrap_or_default() {
            add_word(&mut look, t, at);
        }
    }
    let old = h.screen.seen.remove(&id);
    h.screen.seen.insert(id, Seen::new(look, old.as_ref()));
    h.screen.now = Some(id);
    Ok(old)
}
pub fn look(h: &mut Hands, a: &Args) -> String {
    let l = match windows(h) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let want = a.text("app");
    let Some(w) = pick(&l, &want) else {
        return if l.is_empty() { "No window is open.".into() } else { format!("There is no window of \"{want}\". Open are:{}", listed(&l)) };
    };
    if w.locked {
        return format!("{} runs as administrator, so Windows lets me neither read nor work it.", w.app);
    }
    if private(&w) && !h.free() {
        return format!("{} is off limits: it holds passwords or sign-ins. The user must do that part.", w.app);
    }
    if let Some(who) = &h.guest {
        let key = format!("{}:{}", w.exe, w.app);
        if w.exe.is_empty() || !h.apps.contains(&key) {
            if !h.ask(&format!("Let {who} use {}?", w.app), &format!("It will see this app and can work in it. {}", w.title), true) || stopped(h) { return NO.into() }
            h.apps.insert(key);
        }
    }
    // Many programs can be read and worked while they are down. The others have to come up.
    if w.minimised && !again(h, w.id).is_ok_and(|_| !silent(&h.screen.seen[&w.id].look)) {
        if let Err(e) = h.desk().and_then(|d| d.wake(w.id)) {
            return e;
        }
        rest(h, 250);
    }
    if let Err(e) = again(h, w.id) {
        return e;
    }
    h.talk.saw_private = true;
    let room = h.room;
    let s = &h.screen.seen[&w.id];
    let find = a.text("find");
    // Slack, Blender and the like name nothing: then the picture is all there is.
    let thin = find.is_empty() && !s.look.win.minimised && silent(&s.look);
    let mut t = if find.is_empty() { s.text(room) } else { found(s, &find) };
    // What the screen says about links is known to him now.
    let been = s.look.url.clone();
    if let Some(u) = been {
        h.know(&u);
    }
    if (a.yes("picture") || thin) && (h.eyes || eyes::ready()) {
        match sight::shot(h, w.id) {
            Ok(p) => {
                if h.eyes {
                    // The very same picture again tells him nothing, and each look costs the user several seconds.
                    if find.is_empty() && h.screen.sight.given.as_ref() == Some(&p) && eyes::ready() {
                        return sight::SAME.into();
                    }
                    h.screen.sight.given = Some(p.clone());
                }
                eyes::ahead(&p);
                let (before, behind) = sight::hint(h, &p);
                t = format!("{before}{t}{behind}");
                if h.eyes {
                    h.picture = Some(p);
                }
            }
            Err(e) => t += &format!("\nNo picture: {e}"),
        }
    }
    t
}
fn found(s: &Seen, find: &str) -> String {
    let w = words(find);
    let hits: Vec<usize> = (0..s.lines.len()).filter(|&k| { let l = s.lines[k].to_lowercase(); w.iter().all(|w| l.contains(w.as_str())) }).take(40).collect();
    if hits.is_empty() {
        let eye = if eyes::ready() { format!(" If it is an icon or in a picture, don't search: use it right away by its name in `what`, as in click {{\"what\":\"{}\"}}. It is found by its looks.", first(find, 60)) } else { String::new() };
        return format!("{}\nNothing in it matches \"{find}\". Look without find to see everything.{eye}", s.head());
    }
    let near: std::collections::BTreeSet<usize> = hits.iter().flat_map(|&k| k.saturating_sub(1)..(k + 2).min(s.lines.len())).collect();
    format!("{}\n{}", s.head(), near.into_iter().map(|k| first(&s.lines[k], 400)).collect::<Vec<_>>().join("\n"))
}
fn after(h: &mut Hands, id: u64, did: &str) -> String {
    if !std::mem::take(&mut h.screen.sight.looked) {
        return told(h, id, did);
    }
    // Worked by looks: the list says nothing there, so the answer brings a new picture.
    let mut now = sight::after(h, id);
    let note = if h.eyes && now.is_some() { " The picture that comes with this shows the window as it is now, so there is no need to look again: check in it that the right thing happened, and go on." } else { "" };
    let t = told(h, id, &format!("{did}{note}"));
    if let Some(to) = h.screen.now.filter(|to| *to != id) {
        now = sight::shot(h, to).ok()
    }
    if let Some(p) = now {
        eyes::ahead(&p);
        if h.eyes {
            h.screen.sight.given = Some(p.clone());
            h.picture = Some(p)
        }
    }
    t.strip_suffix(ALIKE).map(String::from).unwrap_or(t)
}
const ALIKE: &str = " Nothing in the window looks different.";
/// What is different after an act. A new window or page is told whole, otherwise only the new lines.
fn told(h: &mut Hands, id: u64, did: &str) -> String {
    // Most programs are done at once; slow ones get a second look, when nothing has changed yet.
    let mut news = String::new();
    let t0 = std::time::Instant::now();
    let mut waits = vec![500, 120];
    while let Some(wait) = waits.pop() {
        rest(h, wait);
        if stopped(h) {
            return did.to_string();
        }
        let l = windows(h).unwrap_or_default();
        let front = l.iter().find(|w| w.front).cloned();
        let gone = !l.iter().any(|w| w.id == id);
        // Something new stands in front: a question of the program, or another window.
        let to = match &front {
            Some(f) if f.id != id && !f.locked && (gone || !h.screen.seen.contains_key(&f.id) && l.iter().find(|w| w.id == id).is_some_and(|w| w.exe == f.exe)) => f.id,
            _ if gone => return format!("{did} The window is closed now."),
            _ => id,
        };
        let old = match once(h, to) {
            Ok(o) => o,
            // Busy with what it was just told. What comes of it is what matters.
            Err(e) if slow(&e) && t0.elapsed().as_secs() < 10 => {
                waits.push(250);
                continue;
            }
            Err(e) => return format!("{did} {e}"),
        };
        let room = h.room;
        let s = &h.screen.seen[&to];
        if to != id {
            return format!("{did} A new window is in front:\n{}", s.text(room));
        }
        let Some(o) = old else { return format!("{did}\n{}", s.text(room)) };
        if o.look.url != s.look.url || o.look.win.title != s.look.win.title && s.look.url.is_some() {
            return format!("{did}\n{}", s.text(room));
        }
        let mut was: HashMap<&str, i32> = HashMap::new();
        for l in &o.lines {
            *was.entry(l).or_default() += 1;
        }
        let new: Vec<&String> = s.lines.iter().filter(|l| { let n = was.entry(l.as_str()).or_default(); *n -= 1; *n < 0 }).collect();
        let left = was.values().filter(|n| **n > 0).count();
        if new.is_empty() && left == 0 {
            continue;
        }
        if new.len() * 2 > s.lines.len() && s.lines.len() > 10 {
            return format!("{did}\n{}", s.text(room));
        }
        news = format!(" New in the window:\n{}", first(&new.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n"), room / 2));
        if new.is_empty() {
            news = format!(" {left} things went away from the window, nothing new came.");
        }
        break;
    }
    if news.is_empty() {
        news = ALIKE.into();
    }
    format!("{did}{news}")
}
fn hold(h: &mut Hands, title: &str, detail: &str, key: &str) -> bool {
    if h.guest.is_none() && h.screen.yes.contains(key) {
        return true;
    }
    let ok = h.ask(title, detail, true);
    if ok && h.guest.is_none() && !grave(key) {
        h.screen.yes.insert(key.to_string());
    }
    ok
}
fn window(h: &Hands) -> Result<(u64, Win), String> {
    let id = h.screen.now.ok_or(NONE)?;
    let w = h.screen.seen.get(&id).ok_or(NONE)?.look.win.clone();
    if h.guest.is_some() && (w.exe.is_empty() || has(&w.exe, r"t3[ -]?(code|tools)") || has(&w.app, r"^t3 code\b")) {
        return Err("Only the user talks to the agents there.".into());
    }
    if let Some(no) = closed(&w) {
        return Err(no.into());
    }
    Ok((id, w))
}
/// A number is taken as it is: cut down to fewer bits it could stand for another thing.
fn numbered(s: &Seen, n: i64) -> Option<Item> {
    s.item(u32::try_from(n).ok()?).cloned()
}
fn item(h: &Hands, id: u64, n: i64) -> Result<Item, String> {
    numbered(&h.screen.seen[&id], n).ok_or(format!("There is no number {n} in this window now. Look again."))
}
/// The user works at the computer too: keys go in only when their hands are off it.
pub fn calm(h: &mut Hands) -> Result<(), String> {
    for i in 0..40 {
        if stopped(h) {
            return Err("Stopped.".into());
        }
        if !h.desk()?.user_busy() {
            return Ok(());
        }
        if i == 5 {
            h.front.step("Waiting until you pause typing");
        }
        rest(h, 250);
    }
    Err("Nothing was done: the user is typing or using the mouse right now. Try once more, or tell them.".into())
}
/// Whether pressing this needs a Yes. The words of the user count only for what can be put right again.
fn risky(h: &Hands, w: &Win, i: &Item) -> bool {
    if w.exe.starts_with("calc") {
        return false;
    }
    let n = i.name.trim();
    if h.free() {
        return false;
    }
    if h.careful() {
        return true;
    }
    // Fields, tabs and rows only choose something; what they are called does nothing yet.
    if i.writes || ["tab", "row", "cell", "text", "radio", "combo", "field", "document"].contains(&i.kind.as_str()) {
        return false;
    }
    if n.is_empty() {
        return i.kind == "button";
    }
    // The names of links and entries of a list are often sentences: "How to delete a file" does nothing.
    let l = first(n, 60);
    if !serious(l) || i.kind == "link" && letters(n) > 40 {
        return false;
    }
    grave(l) || !named(&h.talk.asked, n)
}
fn named(asked: &str, label: &str) -> bool {
    let a = words(asked);
    words(label).iter().filter(|w| w.len() > 1).any(|w| a.contains(w) && serious(w))
}
/// His pointer goes there first, so you see what he is about to touch. Behind another window it would only point at that one.
pub(crate) fn lead(h: &mut Hands, id: u64, i: &Item) -> Result<(), String> {
    if h.config.pointer > 0.0 {
        crate::glass::pace(h.config.pointer);
        let d = h.desk()?;
        if d.clear_at(id, i.at.0 + i.at.2 / 2, i.at.1 + i.at.3 / 2) {
            d.sign(id, Sign::Go(i.at, i.name.trim().to_string()));
        }
    }
    Ok(())
}
fn click(h: &mut Hands, a: &Args, quiet: bool) -> Result<String, String> {
    let (id, w) = window(h)?;
    let how = match a.text("how").to_lowercase().as_str() {
        "double" | "twice" => Press::Twice,
        "right" => Press::Right,
        _ => Press::Once,
    };
    let Some(n) = a.int("item") else {
        return tap(h, a, id, &w, how, quiet);
    };
    let i = item(h, id, n)?;
    if person(&i.name) {
        return Err(FOR_USER.into());
    }
    if crate::overdrive::no_tap(&i.name, &w) && h.free() {
        return Err(crate::overdrive::NO_TAP.into());
    }
    let code = coder(&w) && !h.free();
    if h.guest.is_some() || how != Press::Right && (code || risky(h, &w, &i)) {
        let n = if i.name.is_empty() { "a button without a name".into() } else { format!("\"{}\"", first(&i.name, 80)) };
        let filled = filled(&h.screen.seen[&id]);
        let (title, detail) = (format!("Press {n} in {}?", w.app), format!("{}{filled}", w.title));
        if !if code && serious(&i.name) { h.must(&title, &detail, true) } else { hold(h, &title, &detail, &format!("{} {}", w.exe, i.name)) } {
            return Err(NO.into());
        }
    }
    h.front.step(&format!("Pressing {}", if i.name.is_empty() { i.kind.as_str() } else { first(&i.name, 50) }));
    lead(h, id, &i)?;
    touch(h, id, &i, how)?;
    let did = format!("Pressed {} \"{}\".", i.kind, first(&i.name, 80));
    Ok(if quiet { did } else { after(h, id, &did) })
}
/// Something without a number: a spot in the picture, or what it looks like.
fn tap(h: &mut Hands, a: &Args, id: u64, w: &Win, how: Press, quiet: bool) -> Result<String, String> {
    let thing = a.text("what");
    let at = if let (Some(x), Some(y)) = (a.int("x"), a.int("y")) {
        if !h.aims {
            return Err(format!("Nothing was clicked: x and y don't work for you. {}", if eyes::ready() { "Say what it looks like instead, as in {\"what\":\"the eye icon beside Boat\"}, and it is found for you." } else { "Use a number; a picture also gives numbers for the words in it." }));
        }
        sight::spot(h, id, x, y)?
    } else if thing.is_empty() {
        return Err("Give the number of what to click, or say in `what` what it looks like.".into());
    } else {
        sight::aim(h, id, &thing)?
    };
    let i = sight::under(&h.screen.seen[&id].look, at);
    if i.as_ref().is_some_and(|i| i.password) && !h.free() {
        return Err(SECRET.into());
    }
    if i.as_ref().is_some_and(|i| person(&i.name)) || person(&thing) {
        return Err(FOR_USER.into());
    }
    let own = i.as_ref().map_or(String::new(), |i| i.name.trim().to_string());
    let name = if own.is_empty() { thing.clone() } else { own.clone() };
    if crate::overdrive::no_tap(&format!("{own} {thing}"), w) && h.free() {
        return Err(crate::overdrive::NO_TAP.into());
    }
    let code = coder(w) && !h.free();
    let said = if name.is_empty() { "here".into() } else { format!("\"{}\"", first(&name, 80)) };
    // What it is called he only has from his own words when nothing there has a name.
    if h.guest.is_some() || code || own.is_empty() || serious(&thing) || i.as_ref().is_some_and(|i| risky(h, w, i)) {
        let detail = if own.is_empty() { format!("I can't read what this button is called{}.", if thing.is_empty() { "" } else { ", I found it by its looks" }) } else { w.title.clone() };
        let title = format!("Press {said} in {}?", w.app);
        if !if code { h.must(&title, &detail, true) } else { hold(h, &title, &detail, &format!("spot {} {name} {}", w.exe, if thing.is_empty() { format!("{at:?}") } else { String::new() })) } {
            return Err(NO.into());
        }
    }
    h.front.step(&format!("Pressing {}", if name.is_empty() { "the screen" } else { first(&name, 50) }));
    lead(h, id, &Item { name: name.clone(), at: i.filter(|i| i.at.2 < 300 && i.at.3 < 120).map_or((at.0 - 16, at.1 - 16, 32, 32), |i| i.at), ..Default::default() })?;
    calm(h)?;
    h.desk()?.press_at(id, at.0, at.1, how)?;
    let did = if name.is_empty() { "Pressed there.".into() } else { format!("Pressed {said}.") };
    Ok(if quiet { did } else { after(h, id, &did) })
}
/// What stands in the fields, so you see what would be sent.
fn filled(s: &Seen) -> String {
    let l: Vec<String> = s.look.items.iter().filter(|i| i.writes && !i.password && !i.value.trim().is_empty()).take(8).map(|i| format!("\n{}: {}", if i.name.is_empty() { "Field" } else { first(&i.name, 40) }, first(&i.value, 400))).collect();
    if l.is_empty() {
        String::new()
    } else {
        format!("\n{}", l.concat())
    }
}
/// In the address bar of the Explorer a command would run, past all rules.
pub(crate) fn command_like(w: &Win, t: &str) -> bool {
    let t = t.trim();
    // An open folder is fine. A file that runs is not, though it exists, and another computer is not even asked whether it does.
    let (there, p) = (has(t, r"^[/\\]{2}|^file:|^[a-z][a-z0-9.+-]+:"), std::path::Path::new(t));
    w.exe.eq_ignore_ascii_case("explorer.exe") && (there || !crate::paths::path(t).is_dir()) && (there || crate::guard::runs(p) || has(t, r"^\S*(cmd|powershell|pwsh|wscript|cscript|mshta|rundll32|regsvr32|msiexec|wsl|bash|wt|conhost)(\.exe)?\b|\.(exe|bat|cmd|ps1|vbs|js|msi|scr|com|hta|lnk)\b|^(?!(https?|file):)[\w.+-]{2,}:|\s[/-]\w"))
}
/// What has the cursor in this window.
fn focused(h: &Hands, id: u64) -> Option<Item> {
    h.screen.seen[&id].look.items.iter().find(|i| i.focused).cloned()
}
fn type_in(h: &mut Hands, a: &Args, quiet: bool) -> Result<String, String> {
    let (id, w) = window(h)?;
    let text = a.body("text").replace("\r\n", "\n");
    if command_like(&w, &text) && !h.free() {
        return Err("I don't start programs from the address bar. Use open_app or run_command.".into());
    }
    let s = &h.screen.seen[&id];
    let i = match a.int("item") {
        Some(n) => Some(item(h, id, n)?),
        None => s.look.items.iter().find(|i| i.focused && i.writes).cloned(),
    };
    if !h.free() && (i.as_ref().is_some_and(|i| i.password) || i.is_none() && s.look.items.iter().any(|i| i.password && i.focused)) {
        return Err(SECRET.into());
    }
    if h.guest.is_some() && !hold(h, &format!("Type this in {}?", w.app), &text, "") { return Err(NO.into()) }
    // A program may have a terminal of its own inside, as T3 Code does.
    if i.as_ref().or(focused(h, id).as_ref()).is_some_and(|i| crate::terminal::inside(&i.name)) && !coder(&w) {
        return Err(format!("That box is a terminal inside {}. Nothing was typed. Use run_command for commands.", w.app));
    }
    if coder(&w) && h.guest.is_none() {
        if h.free() {
            if let crate::guard::Verdict::Block(why) = crate::guard::verdict(&text) {
                return Err(format!("Not typed, because {why}. That stays shut, also in Overdrive."));
            }
        }
        if !h.must(&format!("Type this in {}?", w.app), &first(&text, 1500), true) {
            return Err(NO.into());
        }
    }
    let into = i.as_ref().map_or(String::new(), |i| if i.name.is_empty() { String::new() } else { format!(" in \"{}\"", first(&i.name, 50)) });
    h.front.step(&format!("Writing{into}"));
    let did = match &i {
        Some(i) if a.int("item").is_some() => {
            lead(h, id, i)?;
            let now = h.desk()?.write(id, i.id, &text, !a.yes("add"))?;
            let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            if flat(&now).contains(&flat(&text)) {
                format!("Written{into}. It says there now: \"{}\"", first(&now, 300))
            } else {
                format!("Written{into}, but it says there now: \"{}\". Check it.", first(&now, 300))
            }
        }
        // Programs such as Blender draw their whole window themselves, so nobody can tell from outside whether a box has the cursor. There the letters go in right after a click or a key of his own in that window, which should have opened the box, and the picture that comes back shows it.
        None if eyes::ready() && focused(h, id).is_none() && !h.screen.seen[&id].look.items.iter().any(|i| i.writes) => {
            if !h.screen.sight.poked.is_some_and(|p| p.0 == id && p.1.elapsed().as_secs() < 60) {
                return Err(format!("Nothing was typed: {} draws its own window, so I can't tell whether a box has the cursor. First click the box by its looks, or press the key that opens it, then type.", w.app));
            }
            if text.contains('\n') || letters(&text) > 200 {
                return Err("Nothing was typed: here only one short line at a time works. Press enter as a step of its own.".into());
            }
            if h.guest.is_none() && !coder(&w) && !h.ask(&format!("Type this in {}?", w.app), &text, true) {
                return Err(NO.into());
            }
            calm(h)?;
            h.desk()?.type_text(id, &text)?;
            h.screen.sight.looked = true;
            "The letters were sent. Check in the picture that they are in the box.".into()
        }
        _ => {
            // Typed as keys, a new line is an Enter, and in a chat that sends.
            if h.guest.is_none() && text.contains('\n') && !editor(&w) && !hold(h, &format!("Type several lines in {}?", w.app), &format!("In some programs Enter sends what is written.\n\n{}", first(&text, 1500)), &format!("send {}", w.exe)) {
                return Err(NO.into());
            }
            calm(h)?;
            h.desk()?.type_text(id, &text)?;
            format!("Typed{into}.")
        }
    };
    if a.yes("enter") {
        // Looked at again first, so the question shows what really stands there.
        again(h, id)?;
        return keys(h, "enter", quiet).map(|k| format!("{did} {k}"));
    }
    Ok(if quiet { did } else { after(h, id, &did) })
}
fn keys(h: &mut Hands, k: &str, quiet: bool) -> Result<String, String> {
    let (id, w) = window(h)?;
    let k = k.trim().to_lowercase().replace(' ', "").replace("control", "ctrl").replace("windows", "win").replace("return", "enter");
    if k.is_empty() {
        return Err("Say which keys.".into());
    }
    if has(&k, r"\bwin\+(?:.*\+)?[rxl]$|ctrl\+alt\+del|ctrl\+shift\+esc") {
        return Err("I don't use those keys. Use open_app for a program and run_command for a command.".into());
    }
    let s = &h.screen.seen[&id];
    let at = s.look.items.iter().find(|i| i.focused).cloned();
    if at.as_ref().is_some_and(|i| crate::terminal::inside(&i.name)) && !coder(&w) {
        return Err(format!("The cursor is in a terminal inside {}, so no key was pressed. Click its message box first.", w.app));
    }
    let search = at.as_ref().is_some_and(|i| i.writes && has(&i.name, r"search|find|address|filter|url|go to|look up|query"));
    let sends = has(&k, r"(^|\+)enter$") && !editor(&w) && !search && match &at {
        Some(i) if i.writes => !i.value.trim().is_empty(),
        Some(i) => serious(&i.name),
        // It can't tell what Enter would do here.
        None => true,
    };
    let loses = has(&k, r"(^|\+)(delete|del)$") && !at.as_ref().is_some_and(|i| i.writes) || k == "shift+delete" || (k == "backspace" || k == "ctrl+d") && !at.as_ref().is_some_and(|i| i.writes) && !editor(&w) || k == "space" && at.as_ref().is_some_and(|i| serious(&i.name));
    let code = coder(&w) && h.guest.is_none();
    if sends || loses || code || h.careful() {
        let detail = format!("{}{}", w.title, filled(s));
        if !if code { h.must(&format!("Press {k} in {}?", w.app), &detail, true) } else { hold(h, &format!("Press {k} in {}?", w.app), &detail, &format!("{} {}", if sends { "send" } else { "delete" }, w.exe)) } {
            return Err(NO.into());
        }
    }
    h.front.step(&format!("Pressing {k}"));
    calm(h)?;
    h.desk()?.keys(id, &k)?;
    h.screen.sight.poked = Some((id, Instant::now()));
    let did = format!("Pressed {k}.");
    Ok(if quiet { did } else { after(h, id, &did) })
}
fn scroll(h: &mut Hands, a: &Args, quiet: bool) -> Result<String, String> {
    let (id, _) = window(h)?;
    let to = a.text("to");
    if !to.is_empty() {
        let there = h.desk()?.reveal(id, &to)?;
        rest(h, 250);
        again(h, id)?;
        let room = h.room;
        let said = format!("\"{}\" is in view now.", first(&there, 120));
        return Ok(if quiet { said } else { format!("{said}\n{}", h.screen.seen[&id].text(room)) });
    }
    if a.text("way").is_empty() {
        return Err("Say which way, or to which words.".into());
    }
    if !quiet && !h.screen.turned && h.screen.seen.get(&id).is_some_and(|s| crate::everyday::browser(&s.look.win.exe)) {
        h.screen.turned = true;
        return Ok(format!("Not scrolled yet. {} If you must scroll all the same, call scroll again.", crate::tabs::HINT));
    }
    let way = match a.text("way").to_lowercase().as_str() {
        "up" => Way::Up,
        "left" => Way::Left,
        "right" => Way::Right,
        "top" => Way::Top,
        "bottom" | "end" => Way::Bottom,
        _ => Way::Down,
    };
    let at = match a.int("item") {
        Some(n) => Some(item(h, id, n)?.id),
        None => None,
    };
    h.desk()?.scroll(id, at, way, a.int("pages").unwrap_or(1).clamp(1, 20) as u32)?;
    if quiet {
        return Ok("Scrolled.".into());
    }
    rest(h, 150);
    let old = again(h, id)?;
    let room = h.room;
    let s = &h.screen.seen[&id];
    if old.is_some_and(|o| o.lines == s.lines) {
        return Ok("Not scrolled: it looks the same as before, so this is the end.".into());
    }
    Ok(format!("Scrolled.\n{}", s.text(room)))
}
fn drag(h: &mut Hands, a: &Args) -> Result<String, String> {
    let (id, w) = window(h)?;
    let mut spot = |n: &str| -> Result<((i32, i32), String), String> {
        if let Some(k) = a.int(n) {
            let i = item(h, id, k)?;
            return Ok(((i.at.0 + i.at.2 / 2, i.at.1 + i.at.3 / 2), i.name));
        }
        let what = a.text(&format!("{n}_what"));
        if !what.is_empty() {
            let p = sight::find(h, id, &what)?;
            let own = sight::under(&h.screen.seen[&id].look, p);
            return Ok((p, own.map(|i| i.name).filter(|n| !n.trim().is_empty()).unwrap_or(what)));
        }
        match (a.int(&format!("{n}_x")), a.int(&format!("{n}_y"))) {
            (Some(x), Some(y)) if h.aims => Ok((sight::spot(h, id, x, y)?, String::new())),
            _ => Err("Give the numbers to drag from and to.".into()),
        }
    };
    let (f, mut t) = (spot("from")?, spot("to")?);
    // A slider or a clip moves by a distance: only the way he names counts, the other one stays.
    match a.text("along").to_lowercase().as_str() {
        "across" => t.0 .1 = f.0 .1,
        "down" => t.0 .0 = f.0 .0,
        _ => {}
    }
    if person(&f.1) || person(&t.1) {
        return Err(FOR_USER.into());
    }
    let names = [&f.1, &t.1].into_iter().filter(|n| !n.trim().is_empty()).map(|n| first(n, 60)).collect::<Vec<_>>().join(" to ");
    let names = if names.is_empty() { "this".into() } else { names };
    if (w.exe == "explorer.exe" || serious(&names) || h.careful()) && !hold(h, &format!("Drag {names} in {}?", w.app), &w.title, &format!("move {names}")) {
        return Err(NO.into());
    }
    calm(h)?;
    h.desk()?.drag(id, f.0, t.0)?;
    Ok(after(h, id, &format!("Dragged {names}.")))
}
fn steps(h: &mut Hands, a: &Args) -> Result<String, String> {
    let l = a.list("steps");
    if l.is_empty() {
        return Err("Give the steps.".into());
    }
    let (mut said, n) = (vec![], l.len().min(20));
    let sought: Vec<String> = l.iter().take(20).cloned().map(Args).filter(|s| ["click", "press"].contains(&&s.text("do").to_lowercase()[..]) && s.int("item").is_none()).map(|s| s.text("what")).filter(|w| !w.is_empty()).collect();
    if let Some(id) = h.screen.now.filter(|_| sought.len() > 1) {
        window(h)?;
        sight::ahead(h, id, &sought);
    }
    for (k, s) in l.into_iter().take(20).enumerate() {
        if stopped(h) {
            return Err("Stopped.".into());
        }
        let (s, last) = (Args(s), k + 1 == n);
        let r = match s.text("do").to_lowercase().as_str() {
            "click" | "press" if s.0.get("keys").is_none() => click(h, &s, !last),
            "type" | "write" => type_in(h, &s, !last),
            "key" | "keys" | "press" => keys(h, &s.text("keys"), !last),
            "scroll" => scroll(h, &s, !last),
            "wait" => {
                rest(h, (s.int("seconds").unwrap_or(1).clamp(1, 10) * 1000) as u64);
                Ok("Waited.".into())
            }
            x => Err(format!("There is no step \"{x}\". There are click, type, key, scroll and wait.")),
        };
        match r {
            Ok(t) => said.push(format!("{}. {t}", k + 1)),
            Err(e) => {
                let done = if said.is_empty() { String::new() } else { format!("{}\n", said.join("\n")) };
                return Ok(format!("{done}Step {} was not done, and nothing after it: {e}", k + 1));
            }
        }
        if !last {
            // The next step needs the window as it is now, not as it was.
            rest(h, 80);
            if let Some(id) = h.screen.now {
                let was = h.screen.seen.get(&id).map(|s| s.look.win.exe.clone());
                if again(h, id).is_err() {
                    // A dialog that closed leaves the program's own window. Any other program is not what these steps were meant for.
                    let l = windows(h)?;
                    match pick(&l, "").filter(|w| was.as_ref() == Some(&w.exe)) {
                        Some(w) => drop(again(h, w.id)?),
                        None => {
                            h.screen.now = None;
                            return Ok(format!("{}\nThe window closed after step {}, so the steps after it were not done. Look at the screen first.", said.join("\n"), k + 1));
                        }
                    }
                }
            }
        }
    }
    Ok(said.join("\n"))
}
/// Shows you where something is, instead of doing it for you.
fn point_out(h: &mut Hands, a: &Args) -> Result<String, String> {
    let marks = a.list("marks");
    if marks.is_empty() {
        return Err("Say what to circle, by the numbers of the last look.".into());
    }
    let (id, _) = window(h)?;
    h.front.step("Showing you");
    h.desk()?.front(id)?;
    rest(h, 250);
    // In front it may stand somewhere else.
    again(h, id)?;
    let mut l = vec![];
    for m in marks.into_iter().take(6).map(Args) {
        let (label, what) = (m.text("label"), m.text("what"));
        let at = match m.int("item") {
            Some(n) => item(h, id, n)?.at,
            None if what.is_empty() => return Err("Give the number of an item in the last list, or say in `what` what it looks like.".into()),
            // Found by its looks: a ring around the spot, or around the thing itself when the window says how big it is.
            None => {
                let p = sight::find(h, id, &what)?;
                sight::under(&h.screen.seen[&id].look, p).map(|i| i.at).filter(|a| a.2 < 300 && a.3 < 120).unwrap_or((p.0 - 16, p.1 - 16, 32, 32))
            }
        };
        l.push((at, first(if label.is_empty() { &what } else { &label }, 40).to_string()));
    }
    h.screen.sight.looked = false;
    h.desk()?.sign(id, Sign::Rings(l));
    Ok("It is circled on the screen now, for eight seconds. Tell the user in a few words what they see there.".into())
}
pub fn act(h: &mut Hands, name: &str, a: &Args) -> String {
    if h.guest.is_some() {
        let Some(w) = h.screen.now().map(|s| s.look.win.clone()) else { return NONE.into() };
        if !windows(h).is_ok_and(|l| l.iter().any(|now| now.id == w.id && now.exe == w.exe && now.app == w.app && !now.locked)) { return NONE.into() }
    }
    let r = match name {
        "point_out" => point_out(h, a),
        "click" => click(h, a, false),
        "type_text" => type_in(h, a, false),
        "press_key" => keys(h, &a.text("keys"), false),
        "scroll" => scroll(h, a, false),
        "drag" => drag(h, a),
        _ => {
            let r = steps(h, a);
            h.screen.sight.done();
            r
        }
    };
    let r = r.unwrap_or_else(crate::tools::failed);
    if h.screen.now.and_then(|id| h.screen.seen.get(&id)).is_some_and(|s| s.look.items.iter().any(|i| person(&i.name))) && !r.contains(FOR_USER) {
        return format!("{r}\n[{FOR_USER}]");
    }
    r
}
/// The programs a name can stand for, when none is called just so: each of its words begins a word of theirs.
pub(crate) fn fits(apps: &[String], name: &str) -> Vec<String> {
    let n = words(&plain_name(name));
    if n.is_empty() || n.iter().all(|w| w.len() < 2) {
        return vec![];
    }
    let gone = |a: &str| has(a, r"^(?:un|de)install|\buninstall(?:er)?\b") && !n.iter().any(|w| w.contains("install"));
    let mut l: Vec<String> = apps.iter().filter(|a| !gone(a) && { let a = words(a); n.iter().all(|w| a.iter().any(|x| x.starts_with(w.as_str()))) }).cloned().collect();
    l.dedup();
    l
}
pub fn open_app(h: &mut Hands, name: &str) -> String {
    let room = h.room;
    // The name as it was given comes first: there are programs called "... app".
    let short = plain_name(name);
    let r = h.desk().and_then(|d| d.open_app(name).or_else(|e| if short.is_empty() || short == name.trim().to_lowercase() { Err(e) } else { d.open_app(&short) }));
    let w = match r {
        Ok(w) => w,
        Err(e) => {
            let apps = h.desk().and_then(|d| d.apps()).unwrap_or_default();
            let mut l = fits(&apps, name);
            // One that is there under this very name has only failed to open.
            l.retain(|a| !a.eq_ignore_ascii_case(name.trim()) && !a.eq_ignore_ascii_case(&short));
            if (1..=9).contains(&l.len()) {
                let n = if l.len() == 1 { Some(0) } else { h.front.clone().choose("Which one?", "", &l.iter().map(|a| (a.clone(), String::new())).collect::<Vec<_>>()) };
                return match n {
                    Some(n) => open_app(h, &l[n]),
                    None => format!("They picked none of these, so nothing was opened: {}", l.join(", ")),
                };
            }
            let n = name.to_lowercase();
            let near: Vec<String> = apps.into_iter().filter(|a| { let a = a.to_lowercase(); n.split_whitespace().any(|w| w.len() > 2 && a.contains(w)) }).take(8).collect();
            return format!("{e}{}", if near.is_empty() { String::new() } else { format!(" There are: {}", near.join(", ")) });
        }
    };
    if w.locked {
        return format!("{} is open. It runs as administrator, so I can't work in it.", w.app);
    }
    match again(h, w.id) {
        Ok(_) => format!("{} is open and in front.\n{}", w.app, h.screen.seen[&w.id].text(room)),
        Err(e) => format!("{} is open. {e}", w.app),
    }
}
/// Your words ask for something to be closed.
pub(crate) fn says_close(asked: &str) -> bool {
    words(asked).iter().any(|w| ["close", "closes", "closing", "quit", "exit", "end", "shut", "kill", "stop", "terminate", "schließ", "schließe", "beende", "cierra", "cerrar", "ferme", "fermer", "chiudi", "fechar", "feche", "band", "बंद"].contains(&w.as_str()))
}
/// The windows a name stands for: all of the one program with that name, or only the windows with it in their title.
pub(crate) fn closing<'a>(l: &'a [Win], name: &str) -> Result<Vec<&'a Win>, String> {
    let n = plain_name(name);
    if n.is_empty() {
        return Err("Say which program to close.".into());
    }
    let of = |f: &dyn Fn(&Win) -> bool| l.iter().filter(|x| f(x)).collect::<Vec<_>>();
    let mut v = of(&|x| x.app.to_lowercase() == n || x.exe.to_lowercase().trim_end_matches(".exe") == n);
    if v.is_empty() {
        v = of(&|x| x.app.to_lowercase().contains(&n));
    }
    if v.is_empty() {
        v = of(&|x| x.title.to_lowercase().contains(&n));
    }
    if v.is_empty() {
        return Err(format!("There is no open window of \"{name}\".{}", listed(l)));
    }
    if v.iter().any(|x| x.exe != v[0].exe || x.app != v[0].app) {
        return Err(format!("\"{name}\" may mean more than one program. Nothing was closed. Say which:{}", listed(l)));
    }
    Ok(v)
}
/// "the Calculator app" is "calculator".
pub(crate) fn plain_name(n: &str) -> String {
    let n = n.trim().to_lowercase();
    let n = n.strip_prefix("the ").unwrap_or(&n);
    [" app", " application", " program", " window"].iter().find_map(|e| n.strip_suffix(e)).unwrap_or(n).trim().to_string()
}
pub fn quit_app(h: &mut Hands, name: &str) -> String {
    let l = match windows(h) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let all = match closing(&l, name) {
        Ok(a) => a,
        Err(e) => return e,
    };
    let (n, w) = (all.len(), all[0]);
    let ids: Vec<u64> = all.iter().map(|x| x.id).collect();
    // A brain that is lost may close what is in its way. That is only for you to say.
    if !says_close(&h.talk.asked) {
        let titles: Vec<&str> = all.iter().map(|x| x.title.as_str()).collect();
        if !hold(h, &format!("Close {}?", w.app), &titles.join("\n"), &format!("close {} {name}", w.exe)) {
            return NO.into();
        }
    }
    for x in all {
        if let Err(e) = h.desk().and_then(|d| d.close(x.id)) {
            return e;
        }
    }
    for _ in 0..10 {
        rest(h, 150);
        if !windows(h).unwrap_or_default().iter().any(|x| ids.contains(&x.id)) {
            return format!("{} is closed.", w.app);
        }
    }
    format!("I asked {} to close ({n} windows), but it is still there. It may ask whether to save: look at it, and leave that answer to the user.", w.app)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn it(kind: &str, name: &str) -> Item {
        Item { kind: kind.into(), name: name.into(), works: true, enabled: true, ..Default::default() }
    }
    /// A game names none of its buttons. What can be read in its picture gets numbers like anything else.
    #[test]
    fn words_in_a_picture_can_be_pressed() {
        struct Quiet;
        impl crate::tools::Front for Quiet {
            fn step(&self, _: &str) {}
            fn words(&self, _: &str) {}
            fn confirm(&self, _: &str, _: &str, _: bool) -> bool {
                false
            }
            fn command(&self, _: &str) -> bool {
                false
            }
        }
        let mut h = Hands::new(Default::default(), std::sync::Arc::new(crate::fake::TestShell::default()), std::sync::Arc::new(Quiet), Default::default(), std::sync::Arc::new(|_| Ok(Box::new(crate::fake::TestDesk::silent()))));
        let mut go = |n: &str, a: serde_json::Value| crate::tools::call(&mut h, n, &Args(a));
        let r = go("look_at_screen", serde_json::json!({}));
        assert!(r.contains("2 word \"Start game\"") && r.contains("4 word \"Level 0\"") && r.matches("Close").count() == 1 && !r.contains("\"x\""), "{r}");
        let r = go("click", serde_json::json!({"item": 2}));
        assert!(r.contains("Pressed word \"Start game\"") && r.contains("Level 1"), "{r}");
        // Not without a Yes, and here nobody gives one.
        let r = go("click", serde_json::json!({"item": 3}));
        assert!(!r.contains("Pressed"), "{r}");
        let r = go("type_text", serde_json::json!({"item": 2, "text": "a"}));
        assert!(!r.contains("Wrote"), "{r}");
    }
    /// The pointing model is only played here: it says where, and all rules stay as they are.
    #[test]
    fn things_without_a_name_are_found_by_their_looks() {
        eyes::PRETEND.set(Some(|w| Some(if w.contains("start") { (0.35, 0.37) } else { (0.9, 0.9) })));
        let mut h = Hands::new(Default::default(), std::sync::Arc::new(crate::fake::TestShell::default()), std::sync::Arc::new(crate::cli::Lines { yes: false }), Default::default(), std::sync::Arc::new(|_| Ok(Box::new(crate::fake::TestDesk::silent()))));
        let go = |h: &mut Hands, n: &str, a: serde_json::Value| crate::tools::call(h, n, &Args(a));
        let r = go(&mut h, "look_at_screen", serde_json::json!({}));
        assert!(r.contains("sharp eyes finds them") && r.contains("Start game") && h.picture.take().is_some(), "{r}");
        assert_eq!(go(&mut h, "look_at_screen", serde_json::json!({})), sight::SAME);
        let r = go(&mut h, "click", serde_json::json!({"what": "the start sign"}));
        assert!(r.contains("Pressed \"Start game\".") && r.contains("The picture that comes with this") && r.contains("Level 1") && h.picture.take().is_some(), "{r}");
        // The window changed then, so a second time is no accident.
        assert!(go(&mut h, "click", serde_json::json!({"what": "the start sign"})).contains("the spot you clicked just before"));
        // Nothing there has a name: only with a Yes, and nobody gives one.
        assert!(!go(&mut h, "click", serde_json::json!({"what": "the red dot"})).contains("Pressed"));
        // A menu entry is words, and these can be read or not.
        assert!(go(&mut h, "click", serde_json::json!({"what": "the Shade Smooth option in the menu"})).contains("\"Shade Smooth\" stands nowhere"));
        assert!(go(&mut h, "do_steps", serde_json::json!({"steps": [{"do": "click", "what": "the Level 1 entry"}, {"do": "press", "keys": "f3"}]})).contains("Pressed \"Level 1\"."));
        assert!(go(&mut h, "click", serde_json::json!({"x": 1, "y": 1})).contains("x and y don't work for you"));
        eyes::PRETEND.set(None);
        assert!(go(&mut h, "click", serde_json::json!({"what": "the start sign"})).contains("I can't find things by their looks"));
        assert_eq!(sight::entry("the Shade Smooth option in the menu").as_deref(), Some("Shade Smooth"));
        assert_eq!((sight::entry("the brush tool"), sight::entry("\"Save as\" menu item").as_deref()), (None, Some("Save as")));
    }
    #[test]
    fn explorer_protocols_are_not_drive_paths() {
        let w = Win { exe: "EXPLORER.EXE".into(), ..Default::default() };
        for t in ["ms-settings:/windowsdefender", "search-ms:/query=test", "ms-msdt:/id PCWDiagnostic", "custom://open"] {
            assert!(command_like(&w, t));
        }
        assert!(!command_like(&w, r"C:\Users\Public"));
    }
    #[test]
    fn labels_and_disabled_controls() {
        let mut disabled = it("button", "Pay");
        disabled.enabled = false;
        disabled.works = false;
        let child = Item {kind:"text".into(), name:"Reply".into(), depth:1, enabled:true, ..Default::default()};
        let s = Seen::new(Look { items:vec![it("button","Reply"),child.clone(),child,it("button","Reply"),disabled], ..Default::default() },None);
        assert_eq!(s.nums, [1,0,0,2,0]);
        assert_eq!(s.lines.len(),4);
        assert_eq!(s.item(2).unwrap().name,"Reply");
        assert!(found(&s,"Pay").contains("[greyed out]"));
    }
    #[test]
    fn spots_and_numbers_at_the_edge() {
        let mut i = it("button", "I'm not a robot");
        i.at = (i32::MAX - 5, 0, 10, 10);
        let s = Seen::new(Look { items: vec![i], ..Default::default() }, None);
        assert!(sight::under(&s.look, (i32::MAX, 5)).unwrap().name == "I'm not a robot" && sight::under(&s.look, (5, 5)).is_none());
        assert!(numbered(&s, 1).is_some() && numbered(&s, 1 + (1 << 32)).is_none() && numbered(&s, -1).is_none() && numbered(&s, 0).is_none());
    }
    #[test]
    fn numbers_stay() {
        let a = Seen::new(Look { items: vec![it("button", "Reply"), it("button", "Reply"), it("link", "Home")], ..Default::default() }, None);
        let b = Seen::new(Look { items: vec![it("button", "New"), it("button", "Reply"), it("link", "Home")], ..Default::default() }, Some(&a));
        assert_eq!((a.nums, b.nums), (vec![1, 2, 3], vec![4, 1, 3]));
    }
    #[test]
    fn closes_only_what_is_meant() {
        let w = |id, app: &str, exe: &str, title: &str| Win { id, app: app.into(), exe: exe.into(), title: title.into(), ..Default::default() };
        let l = [w(1, "Notepad", "notepad.exe", "shopping.txt - Notepad"), w(2, "Notepad", "notepad.exe", "diary.txt - Notepad"), w(3, "Google Chrome", "chrome.exe", "Notepad tips"), w(4, "Chrome Remote", "crd.exe", "Host")];
        let ids = |n: &str| closing(&l, n).map(|v| v.iter().map(|x| x.id).collect::<Vec<_>>());
        assert_eq!((ids("notepad"), ids("the Notepad app"), ids("shopping.txt"), ids("chrome")), (Ok(vec![1, 2]), Ok(vec![1, 2]), Ok(vec![1]), Ok(vec![3])));
        assert!(ids("chro").is_err() && ids("").is_err() && ids("word").is_err());
        assert!(says_close("please close notepad") && !says_close("open the calculator"));
    }
    #[test]
    fn dangers() {
        assert!(serious("Send") && serious("Delete all") && !serious("Clear search") && !serious("Bold"));
        assert!(grave("Pay now") && !grave("Save"));
        assert!(named("press save in notepad", "Save") && !named("write a poem", "Save"));
        assert!(person("I'm not a robot") && !person("Robots"));
        let w = |e: &str| Win { exe: e.into(), ..Default::default() };
        assert!(closed(&w("cmd.exe")).is_some() && closed(&w("notepad.exe")).is_none());
        assert!(command_like(&w("explorer.exe"), "cmd /c whoami") && !command_like(&w("notepad.exe"), "cmd /c whoami"));
    }
    #[test]
    fn programs_a_name_can_mean() {
        let l: Vec<String> = ["Visual Studio 2022", "Visual Studio Code", "Uninstall Visual Studio", "Notepad", "Zoom Workplace"].map(String::from).into();
        assert_eq!(fits(&l, "visual studio"), l[..2]);
        assert_eq!(fits(&l, "zoom"), l[4..]);
        assert_eq!(fits(&l, "uninstall visual studio"), l[2..3]);
        assert!(fits(&l, "studio two").is_empty() && fits(&l, "").is_empty());
    }
    #[test]
    fn confirms_risky_grave_keys_password_and_quit() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
        use std::sync::Arc;
        struct AskCount { allow: AtomicBool, count: AtomicUsize }
        impl crate::tools::Front for AskCount {
            fn step(&self, _: &str) {}
            fn words(&self, _: &str) {}
            fn confirm(&self, _: &str, _: &str, _: bool) -> bool {
                self.count.fetch_add(1, SeqCst);
                self.allow.load(SeqCst)
            }
            fn command(&self, _: &str) -> bool { false }
        }
        let front = Arc::new(AskCount { allow: AtomicBool::new(false), count: AtomicUsize::new(0) });
        let mut h = Hands::new(Default::default(), Arc::new(crate::fake::TestShell::default()), front.clone(), Default::default(), Arc::new(|_| Ok(Box::new(crate::fake::TestDesk::default()))));
        let notepad = Win { id: 1, app: "Notepad".into(), exe: "notepad.exe".into(), ..Default::default() };
        let bold = it("button", "Bold");
        let unnamed = it("button", "");
        let del = it("button", "Delete");
        assert!(!risky(&h, &notepad, &bold));
        h.config.careful = true;
        assert!(risky(&h, &notepad, &bold));
        h.config.careful = false;
        assert!(risky(&h, &notepad, &unnamed));
        h.talk.say("delete the file");
        assert!(risky(&h, &notepad, &del));

        // Grave actions are not remembered in `yes`.
        front.allow.store(true, SeqCst);
        assert!(hold(&mut h, "t", "d", "delete"));
        assert!(hold(&mut h, "t", "d", "delete"));
        assert_eq!(front.count.load(SeqCst), 2);
        front.allow.store(false, SeqCst);
        // A no is a no, also for someone who wants to be asked about everything.
        h.config.careful = true;
        assert!(!hold(&mut h, "t", "d", "press Bold"));
        assert_eq!(front.count.load(SeqCst), 3);
        h.config.careful = false;

        // Look at fake TestDesk (non-editor window with focused field + password field).
        let _ = look(&mut h, &Args(serde_json::json!({})));
        let pw_num = h.screen.seen[&1].at.iter().find(|(_, &k)| h.screen.seen[&1].look.items[k].password).map(|(&n, _)| n).unwrap();
        assert_eq!(type_in(&mut h, &Args(serde_json::json!({"item": pw_num, "text": "pw"})), true), Err(SECRET.into()));
        assert!(keys(&mut h, "Win+R", true).unwrap_err().contains("don't use those keys"));

        // Enter with non-empty text in a non-editor window asks to confirm.
        h.screen.seen.get_mut(&1).unwrap().look.items[0].value = "hello".into();
        h.screen.yes.clear();
        assert_eq!(keys(&mut h, "enter", true), Err(NO.into()));

        // Delete on a non-writing focused control asks to confirm.
        h.screen.seen.get_mut(&1).unwrap().look.items[0].focused = false;
        h.screen.seen.get_mut(&1).unwrap().look.items[1].focused = true;
        h.screen.yes.clear();
        assert_eq!(keys(&mut h, "delete", true), Err(NO.into()));

        // quit_app asks when the user did not ask to close.
        h.talk.say("open chrome");
        h.screen.yes.clear();
        assert_eq!(quit_app(&mut h, "Test"), NO);
    }
}
