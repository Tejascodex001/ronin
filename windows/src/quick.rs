//! What needs no brain at all: done in an instant, also on the oldest PC and without the internet.
//! Only whole sentences that can mean one thing. Anything else goes to the brain.
use crate::desk::{Far, Way};
use crate::everyday::{self, Level};
use crate::screen;
use crate::text::{groups, has, swap, Args};
use crate::tools::{self, Hands};
use serde_json::{json, Value};

const HOMES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com/"), ("gmail", "https://mail.google.com/"), ("google", "https://www.google.com/"), ("google maps|maps", "https://www.google.com/maps"),
    ("github", "https://github.com/"), ("wikipedia", "https://www.wikipedia.org/"), ("whatsapp web", "https://web.whatsapp.com/"), ("chatgpt", "https://chatgpt.com/"), ("netflix", "https://www.netflix.com/"),
];
/// A site that opens by its name alone.
pub fn home(n: &str) -> bool {
    HOMES.iter().any(|(k, _)| k.split('|').any(|k| k.eq_ignore_ascii_case(n.trim())))
}
fn number(s: &str) -> Option<f64> {
    const N: [&str; 21] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty"];
    let s = s.to_lowercase();
    s.parse().ok().or_else(|| N.iter().position(|n| *n == s).map(|i| i as f64)).or(match s.as_str() {
        "a" | "an" => Some(1.0),
        "half an" | "half a" => Some(0.5),
        "thirty" => Some(30.0),
        "forty" => Some(40.0),
        "forty-five" | "forty five" => Some(45.0),
        "fifty" => Some(50.0),
        "sixty" => Some(60.0),
        _ => None,
    })
}
/// Plus, minus, times, divided, powers and brackets.
fn sum(s: &str) -> Option<f64> {
    struct P<'a>(&'a [u8], usize, u32);
    impl P<'_> {
        fn eat(&mut self, c: u8) -> bool {
            let y = self.0.get(self.1) == Some(&c);
            self.1 += y as usize;
            y
        }
        fn add(&mut self) -> Option<f64> {
            let mut a = self.times()?;
            loop {
                if self.eat(b'+') {
                    a += self.times()?;
                } else if self.eat(b'-') {
                    a -= self.times()?;
                } else {
                    return Some(a);
                }
            }
        }
        fn times(&mut self) -> Option<f64> {
            let mut a = self.sign()?;
            loop {
                if self.eat(b'*') {
                    a *= self.sign()?;
                } else if self.eat(b'/') {
                    a /= self.sign()?;
                } else {
                    return Some(a);
                }
            }
        }
        fn sign(&mut self) -> Option<f64> {
            self.2 += 1;
            if self.2 > 200 {
                return None;
            }
            if self.eat(b'-') {
                return self.sign().map(|x| -x);
            }
            let a = self.one()?;
            if self.eat(b'^') { self.sign().map(|b| a.powf(b)) } else { Some(a) }
        }
        fn one(&mut self) -> Option<f64> {
            if self.eat(b'(') {
                let a = self.add()?;
                return self.eat(b')').then_some(a);
            }
            let from = self.1;
            while self.0.get(self.1).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.1 += 1;
            }
            std::str::from_utf8(&self.0[from..self.1]).ok()?.parse().ok()
        }
    }
    let mut p = P(s.as_bytes(), 0, 0);
    let a = p.add()?;
    (p.1 == s.len() && a.is_finite()).then_some(a)
}
/// 1234.5 as 1,234.5, with at most eight places behind the point.
fn plain(x: f64) -> Option<String> {
    if x.abs() >= 1e15 || x != 0.0 && x.abs() < 1e-6 {
        return None;
    }
    // Adding zero turns "-0" into "0".
    let s = format!("{:.8}", x + 0.0);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let (w, f) = s.split_once('.').map_or((s, None), |(w, f)| (w, Some(f)));
    let (sign, w) = w.strip_prefix('-').map_or(("", w), |w| ("-", w));
    let w: Vec<&str> = w.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
    Some(format!("{sign}{}{}", w.join(","), f.map_or(String::new(), |f| format!(".{f}"))))
}
pub(crate) fn maths(t: &str) -> Option<String> {
    let t = swap(t, r"^(?:what(?:'s| is)|how much is|calculate|compute) |[=?.]+$|(?<=\d),(?=\d{3}(?!\d))", "");
    // "2026-12-28", "24/7" and the phone number "555-123-4567" are no sums.
    if has(&t, r"^\d{1,4}([-/])\d{1,2}(\1\d{1,4})?$|^\+?\d+(?:-\d+){2,}$|^\d{3}-\d{4}$") {
        return None;
    }
    if let Some(g) = groups(&t, r"^(\d+(?:\.\d+)?) ?(?:%|per ?cent) of (\d+(?:\.\d+)?)$") {
        return plain(g[1].parse::<f64>().ok()? * g[2].parse::<f64>().ok()? / 100.0);
    }
    let t = [(r" ?(?:times|multiplied by|×| x |(?<=\d)x(?=\d)) ?", "*"), (r" ?(?:divided by|÷) ?", "/"), (" ?plus ?", "+"), (" ?minus ?", "-"), (" ?to the power of ?", "^")].iter().fold(t, |t, (a, b)| swap(&t, a, b));
    let s: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    if !has(&t, r"^[\d.+*/^() -]+$") || !has(&s, r"\d[)]*[+*/^-]") || has(&t, r"\d \d") {
        return None;
    }
    plain(sum(&s)?)
}
pub(crate) fn note(t: &str) -> Option<String> {
    // "Write a note called shopping with milk": its name goes in front.
    if let Some(g) = groups(t, r"^(?:write|make|take|create|add) (?:a|me a) (?:new )?note (?:called|named|titled) ([^:,;?!.]{1,40}?)(?: with |: | saying )(.+)$") {
        return note(&format!("note: {}", g[2])).filter(|_| !has(&g[1], r"\b(?:and|then|or)\b")).map(|b| format!("{}: {b}", g[1].trim()));
    }
    let g = groups(t, r"^(?:note that |note: |(?:write|jot) down that |(?:write|add) a note(?: that |: )|(?:take|make) a note(?: that)?[:,]? (?!(?:called|named|titled|to|for|about|of|on|in|from) ))(.+)$")?;
    let body = g[1].trim();
    if body.is_empty() || body.trim_end_matches([':', ',', '.', ' ']).eq_ignore_ascii_case("that") || has(body, r"[;?!]|\.\s|,\s*(?:please |now )?(?:open|close|play|set|send|start|stop|mute|quit|turn|tell|add|remind|write|delete|save)\b|^(?:what|why|how|when|where|who|which|whether|the difference)\b") {
        return None;
    }
    Some(body.into())
}
fn folder(t: &str) -> Option<String> {
    let g = groups(t, r"^open (?:my |the )?(desktop|documents|downloads|music|pictures|videos|home)(?: folder)?$")?;
    let n = g[1].to_ascii_lowercase();
    Some(if n == "home" { "~".into() } else { format!("~/{}{}", n[..1].to_ascii_uppercase(), &n[1..]) })
}
/// Small talk that needs no thought. A small brain tends to reach for a tool here.
pub(crate) fn talk(t: &str) -> Option<&'static str> {
    if has(t, r"^(?:hi|hello|hey|hi there|hello there|good (?:morning|afternoon|evening))$") {
        Some("Hello! What can I do for you?")
    } else if has(t, r"^(?:thanks|thank you|thank you (?:so|very) much|thanks a lot|many thanks)$") {
        Some("You're welcome.")
    } else {
        None
    }
}
/// "Remind me in 5 minutes to check the oven": how long, and what for.
pub(crate) fn remind(t: &str) -> Option<(f64, String)> {
    let (n, unit, what) = if let Some(g) = groups(t, &format!(r"^remind me in {COUNT} to (.{{2,80}})$")) {
        (number(&g[1])?, g[2].to_lowercase(), g[3].to_string())
    } else {
        let g = groups(t, &format!(r"^remind me to (.{{2,80}}) in {COUNT}$"))?;
        (number(&g[2])?, g[3].to_lowercase(), g[1].to_string())
    };
    // A second time in it ("tomorrow", "every day", "at 5") is not a plain countdown.
    if has(&what, r"[,:]|\b(?:tomorrow|today|tonight|every|daily|weekly|at \d|on (?:mon|tues|wednes|thurs|fri|satur|sun)day|in \w+ (?:second|minute|min|hour|day|week|month)s?)\b") {
        return None;
    }
    let n = n * match unit.as_str() { "second" => 1.0 / 60.0, "hour" => 60.0, _ => 1.0 };
    (n > 0.0 && n <= 1440.0).then_some((n, what))
}
const COUNT: &str = r"(\d+(?:\.\d+)?|half an?|an?|[a-z]+(?:-five)?)[ -](second|minute|min|hour)s?";
/// One thing he can do at once.
pub enum Deed {
    Tool(&'static str, Value),
    Media(&'static str),
    Level(bool, Level),
    Roll(Way, Far),
    /// Keys for the browser in front, and what to say.
    Browser(&'static str, &'static str),
    /// Keys for Windows itself.
    System(&'static str, &'static str),
    Lock,
}
impl Deed {
    /// What it is about, for those that may stand beside another in one sentence. Two about the same thing are no plan ("next and previous").
    fn about(&self) -> Option<&'static str> {
        Some(match self {
            Deed::Tool("set_volume", _) | Deed::Level(false, _) => "sound",
            Deed::Tool("set_brightness", _) | Deed::Level(true, _) => "light",
            Deed::Tool(n @ ("open_app" | "open_file" | "open_url" | "open_settings" | "quit_app" | "arrange_window" | "set_timer"), _) => n,
            Deed::Media(_) => "media",
            Deed::System(..) => "desktop",
            Deed::Lock => "lock",
            _ => return None,
        })
    }
}
fn pair(a: &Deed, b: &Deed) -> bool {
    match (a, b) {
        // Two programs to open or close are two things; two places for a window are not.
        (Deed::Tool(m, x), Deed::Tool(n, y)) if m == n && !["set_volume", "set_brightness", "arrange_window", "set_timer"].contains(m) => x != y,
        // Closing what was only just opened is a slip of the tongue.
        (Deed::Tool("open_app", x), Deed::Tool("quit_app", y)) | (Deed::Tool("quit_app", y), Deed::Tool("open_app", x)) => !Args(x.clone()).text("name").eq_ignore_ascii_case(&Args(y.clone()).text("name")),
        _ => a.about().is_some() && b.about().is_some() && a.about() != b.about(),
    }
}
/// A question, a suggestion or a condition is never an order.
const UNSURE: &str = r"[?？؟;\r\n&]|\.\.|(?:^|[, ])(?:can you|could you|would you|or|maybe|perhaps|possibly|probably|if|unless|instead|might|unsure|not sure|i think|i guess|should|don['’]t|do not)\b";
const SECOND: &str = r"(?:^|[, ])(?:and|then|also)\b";
type Apps = Option<Vec<String>>;

pub fn act(h: &mut Hands, said: &str) -> Option<String> {
    let t = swap(said.trim(), r"^(?:hey |ok(?:ay)? )?(?:ronin[, ]+)?(?:please |can you |could you )?|(?:,? please)?[.!?]*$", "");
    if t.len() > 120 || t.is_empty() {
        return None;
    }
    if let Some(a) = crate::numbers::hear(h, &t) {
        return Some(a);
    }
    if let Some(a) = answer(&t) {
        return Some(a);
    }
    if has(said.trim(), UNSURE) {
        return None;
    }
    if !has(said.trim(), SECOND) {
        if let Some(on) = crate::recorder::meant(&t) {
            return Some(crate::recorder::run(h, on, false));
        }
        if let Some(a) = files(h, &t) {
            return Some(a);
        }
        if let Some(a) = crate::player::moment(&t).and_then(|to| crate::player::quick(h, &to)) {
            return Some(a);
        }
        let d = understand(h, &t, &mut None)?;
        return run(h, d).map(|r| r.unwrap_or_else(|e| e));
    }
    let plan = several(h, &t)?;
    let (mut did, n) = (vec![], plan.len());
    for (i, d) in plan.into_iter().enumerate() {
        match run(h, d) {
            Some(Ok(r)) => did.push(r),
            r => {
                did.push(r.and_then(Result::err).unwrap_or_else(|| tools::failed("There is no window for that.".into())));
                if i + 1 < n {
                    did.push("I left the rest undone.".into());
                }
                // What went wrong comes first, so that nobody takes it for done.
                did.rotate_right(if i + 1 < n { 2 } else { 1 });
                break;
            }
        }
    }
    Some(did.join("\n"))
}
/// "Mute and open Downloads", "open Word and Excel": every part must be clear by itself before the first one is done.
fn several(h: &mut Hands, t: &str) -> Option<Vec<Deed>> {
    let cut = swap(t, r",? (?:and then|and also|and|then) ", "\n");
    let parts: Vec<&str> = cut.split('\n').map(str::trim).collect();
    if !(2..=3).contains(&parts.len()) || parts.iter().any(|p| p.is_empty() || has(p, SECOND)) {
        return None;
    }
    let mut apps = None;
    let verb = groups(parts[0], "^(open|start|launch|close|quit) ").map(|g| g[1].to_string());
    let mut plan: Vec<Deed> = vec![];
    for (i, p) in parts.iter().enumerate() {
        let mut d = understand(h, p, &mut apps);
        if d.is_none() && i > 0 {
            // "Open Word and Excel": the verb counts for both.
            d = verb.as_ref().and_then(|v| understand(h, &format!("{v} {p}"), &mut apps));
        }
        let d = d?;
        // An address opens in a new tab by itself.
        if matches!((plan.last(), &d), (Some(Deed::Browser("ctrl+t", _)), Deed::Tool("open_url", _))) && plan.len() == 1 {
            plan.pop();
        }
        plan.push(d);
    }
    let fine = plan.len() == 1 && matches!(plan[0], Deed::Tool("open_url", _)) || plan.len() > 1 && (0..plan.len()).all(|i| (0..i).all(|j| pair(&plan[j], &plan[i])));
    fine.then_some(plan)
}
/// "Find the file budget": he shows them to be clicked. Anything finer than a name, and a name that is nowhere, is for the brain.
fn files(h: &mut Hands, t: &str) -> Option<String> {
    let g = groups(t, r"(?i)^(?:find|where is|where's|locate) (?:the |my |a )?(?:(?:file|document|folder)s? (?:called |named |about )?)?(.+?)(?: files?| documents?| folder)?$")?;
    if !has(t, r"\b(?:files?|documents?|folder|pdf)\b") || has(&g[1], r"\b(?:newest|latest|last|recent|oldest|biggest|largest|smallest|every|all|in|from|with|that|which|where|on|inside|bigger|older|newer|files?|documents?|folders?)\b") {
        return None;
    }
    let r = tools::call(h, "find_files", &Args(json!({"name": g[1]})));
    let l = tools::hits(&r);
    let n: usize = r.split(' ').next()?.parse().ok()?;
    Some(match (n, l.first()?) {
        (1, f) => format!("Found one: {}.", f.title),
        (n, f) => format!("Found {n}. The newest is {}.", f.title),
    })
}
/// What the quick model understood.
pub fn does(h: &mut Hands, d: Deed) -> Option<String> {
    run(h, d).map(|r| r.unwrap_or_else(|e| e))
}
/// Does it. An error is something he tried that failed; nothing at all means the brain should look at it.
fn run(h: &mut Hands, d: Deed) -> Option<Result<String, String>> {
    let tool = |h: &mut Hands, name: &str, a: Value| {
        let r = tools::call(h, name, &Args(a.clone()));
        if crate::check::undone(&[crate::check::Did { name: name.into(), args: a, result: r.clone() }]).is_some() { Err(r) } else { Ok(r) }
    };
    let done = |r: Result<(), String>, t: &str| r.map(|_| t.to_string()).map_err(tools::failed);
    Some(match d {
        Deed::Tool("open_app", a) => tool(h, "open_app", a).map(|r| r.lines().next().unwrap_or_default().to_owned()),
        Deed::Tool(n, a) => tool(h, n, a),
        Deed::Media(a) => tool(h, "media", json!({"action": a})).map(|r| if r.starts_with("The key was pressed") { format!("I pressed the {a} key.") } else { r }),
        Deed::Level(light, l) => {
            let name = if light { "set_brightness" } else { "set_volume" };
            let n = match l {
                Level::To(n) => n,
                Level::By(n) => match if light { h.shell.light() } else { h.shell.volume().map(|v| v.0) } {
                    // Dimmed step by step, the screen stays readable.
                    Ok(now) => (now as i32 + n).clamp(if light { now.min(5) as i32 } else { 0 }, 100) as u32,
                    Err(e) => return Some(Err(tools::failed(e))),
                },
            };
            tool(h, name, json!({"percent": n}))
        }
        Deed::Roll(way, far) => {
            let w = screen::ahead(h)?;
            let r = h.step(|h| h.desk().and_then(|d| d.wheel(w.id, way, far))).unwrap_or(Err("Stopped.".into()));
            h.screen.rolled = r.is_ok().then(|| (way, std::time::Instant::now()));
            let to = match (way, far) {
                (Way::Up, Far::End) => "to the top",
                (_, Far::End) => "to the end",
                (Way::Up, _) => "up",
                (Way::Left, _) => "left",
                (Way::Right, _) => "right",
                _ => "down",
            };
            done(r, &format!("I scrolled {to} in {}.", w.app))
        }
        Deed::Browser(keys, t) => {
            let w = screen::ahead(h)?;
            screen::calm(h).map_err(tools::failed).and_then(|_| done(h.step(|h| h.desk().and_then(|d| d.keys(w.id, keys))).unwrap_or(Err("Stopped.".into())), t))
        }
        Deed::System(keys, t) => screen::calm(h).map_err(tools::failed).and_then(|_| done(h.step(|h| h.desk().and_then(|d| d.system(keys))).unwrap_or(Err("Stopped.".into())), t)),
        Deed::Lock => done(h.shell.lock(), "I asked Windows to lock the screen."),
    })
}
/// Answers that change nothing.
fn answer(t: &str) -> Option<String> {
    if has(t, r"^(?:what(?:'s| is) the time(?: now)?|what time is it(?: now)?|the time|time)$") {
        return crate::pc::clock().split_once(", ").map(|c| format!("It's {}.", c.1));
    }
    if has(t, r"^what(?:'s| is) (?:the date|today'?s date|the date today)$|^what day is (?:it|today)(?: today)?$") {
        return crate::pc::clock().split_once(", ").map(|c| format!("It's {}.", c.0));
    }
    if has(t, r"^(?:how(?:'s| is) (?:the |my )?battery(?: doing)?|(?:what(?:'s| is) )?(?:the |my )?battery(?: level| status)?|how much (?:disk )?(?:space|storage) (?:do i have|is) left|(?:my )?pc status)$") {
        return Some(crate::pc::status());
    }
    maths(t).or_else(|| talk(t).map(str::to_string))
}
/// One wish, understood but not done yet.
fn understand(h: &mut Hands, t: &str, apps: &mut Apps) -> Option<Deed> {
    if let Some(path) = folder(t) {
        return Some(Deed::Tool("open_file", json!({"path":path})));
    }
    if let Some(g) = groups(t, r"^(?:close|quit) (?:the )?([\p{L}\p{N}][\p{L}\p{N} ._-]{0,39}?)(?: app)?$") {
        let name = g[1].to_lowercase();
        let windows = h.desk().ok()?.windows().ok()?;
        let mut exact = windows.iter().filter(|w| w.app.to_lowercase() == name || w.exe.trim_end_matches(".exe") == name);
        let w = exact.next()?;
        if w.locked || w.app.is_empty() || exact.any(|other| other.exe != w.exe) {
            return None;
        }
        return Some(Deed::Tool("quit_app", json!({"name":name})));
    }
    if has(t, r"^(?:un-?mute|turn (?:the )?sound (?:back )?on)(?: (?:the )?(?:sound|pc|computer))?$") {
        return Some(Deed::Tool("set_volume", json!({"mute": false})));
    }
    if has(t, r"^(?:mute|turn (?:the )?sound off)(?: (?:the )?(?:sound|pc|computer))?$") {
        return Some(Deed::Tool("set_volume", json!({"mute": true})));
    }
    if let Some((light, l)) = everyday::level(t) {
        return Some(Deed::Level(light, l));
    }
    if has(t, r"^(?:turn (?:the )?(?:volume|sound) up|louder|turn it up|make it louder)$") {
        return Some(Deed::Level(false, Level::By(10)));
    }
    if has(t, r"^(?:turn (?:the )?(?:volume|sound) down|quieter|turn it down|make it quieter)$") {
        return Some(Deed::Level(false, Level::By(-10)));
    }
    if let Some(g) = groups(t, r"^(play|pause|resume|next|previous|skip|stop)(?: (?:the |this )?(?:music|song|track|video|one))?$") {
        return Some(Deed::Media(match g[1].to_lowercase().as_str() {
            "stop" if t.len() < 5 => return None,
            // While he records the screen, it can be the recording that is meant.
            _ if t.contains(' ') && !has(t, "(?:music|song|track|one)$") && crate::recorder::ON.load(std::sync::atomic::Ordering::SeqCst) => return None,
            "pause" | "stop" => "pause",
            "next" | "skip" => "next",
            "previous" => "previous",
            _ => "play",
        }));
    }
    let last = h.screen.rolled.filter(|r| r.1.elapsed().as_secs() < 20).map(|r| r.0);
    if let Some((way, far)) = everyday::roll(t, last) {
        return screen::ahead(h).map(|_| Deed::Roll(way, far));
    }
    if let Some((keys, words)) = everyday::browser_key(t) {
        return screen::ahead(h).filter(|w| everyday::browser(&w.exe)).map(|_| Deed::Browser(keys, words));
    }
    if let Some(g) = groups(t, r"^(?:go|switch|change|jump|move|take me)(?: me)?(?: back)? to (?:the |my )?(.{2,50}?) tab$|^(?:show|find)(?: me)? (?:the |my )?(.{2,50}?) tab$") {
        // Only when exactly one is called so. Anything else is for the brain.
        let name = crate::tabs::one(h, &format!("{}{}", g[1], g[2]))?;
        return Some(Deed::Tool("tabs", json!({"action": "go", "which": name})));
    }
    if let Some(p) = everyday::settings(t) {
        return Some(Deed::Tool("open_settings", json!({"page": p})));
    }
    if let Some((keys, words)) = everyday::desktop(t) {
        return Some(Deed::System(keys, words));
    }
    if everyday::lock(t) {
        return Some(Deed::Lock);
    }
    if let Some((name, spot)) = everyday::place(t) {
        // A name must be that of an open window; without one it is the window in front when its turn comes.
        if !name.is_empty() && !h.desk().ok()?.windows().ok()?.iter().any(|w| !w.locked && (w.app.to_lowercase() == name || w.exe.trim_end_matches(".exe") == name)) {
            return None;
        }
        return Some(Deed::Tool("arrange_window", json!({"name": name, "where": everyday::called(spot)})));
    }
    if let Some((n, what)) = remind(t) {
        return Some(Deed::Tool("set_timer", json!({"minutes": n, "label": what})));
    }
    if let Some(g) = groups(t, &format!(r"^(?:set |start )?(?:a |an )?timer (?:for |of )?{COUNT}$")).or_else(|| groups(t, &format!(r"^(?:set |start )?(?:a |an )?{COUNT} timer$"))) {
        let n = number(&g[1])? * match g[2].to_lowercase().as_str() { "second" => 1.0 / 60.0, "hour" => 60.0, _ => 1.0 };
        return (n > 0.0 && n <= 1440.0).then(|| Deed::Tool("set_timer", json!({"minutes": n})));
    }
    if let Some(text) = note(t) {
        return Some(Deed::Tool("take_note", json!({"text":text})));
    }
    if let Some(u) = crate::web::asked(t) {
        return Some(Deed::Tool("open_url", json!({"url": u.to_string()})));
    }
    let g = groups(t, r"^(?:open|start|launch|go to)(?: up)? (?:the |my )?(.{2,40}?)(?: app| program| website)?$")?;
    let n = g[1].trim().to_lowercase();
    if !t.to_lowercase().starts_with("go to") {
        if apps.is_none() {
            *apps = Some(h.desk().ok()?.apps().ok()?);
        }
        if let Some(a) = apps.as_ref()?.iter().find(|a| a.to_lowercase() == n) {
            return Some(Deed::Tool("open_app", json!({"name":a})));
        }
        if has(&n, "^(?:wi-? ?fi|bluetooth|vpn|night light|airplane mode|windows updates?|touch ?pad|start-?up apps|default apps)$") {
            return Some(Deed::Tool("open_settings", json!({"page": n})));
        }
    }
    let u = HOMES.iter().find(|x| has(&n, &format!("^(?:{})$", x.0))).map(|x| x.1.to_string()).or_else(|| has(&n, r"^(?:[a-z0-9-]+\.)+(?:com|org|net|io|dev|ai|in|co|app|edu|gov|co\.in|co\.uk)$").then(|| format!("https://{n}/")))?;
    Some(Deed::Tool("open_url", json!({"url": u})))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Quiet;
    impl tools::Front for Quiet {
        fn step(&self, _: &str) {}
        fn words(&self, _: &str) {}
        fn confirm(&self, _: &str, _: &str, _: bool) -> bool { false }
        fn command(&self, _: &str) -> bool { false }
    }
    fn hands() -> Hands {
        use std::sync::Arc;
        Hands::new(Default::default(), Arc::new(crate::fake::TestShell::default()), Arc::new(Quiet), Default::default(), Arc::new(|_| Ok(Box::new(crate::fake::TestDesk::default()))))
    }
    #[test]
    fn small_talk_and_reminders() {
        for t in ["hello", "Good morning", "thanks", "Thank you very much"] {
            assert!(talk(t).is_some(), "{t}");
        }
        for t in ["hello world program", "thanks for nothing, delete it", "good", "say hello", "hi open paint"] {
            assert!(talk(t).is_none(), "{t}");
        }
        assert_eq!(remind("remind me in 5 minutes to check the oven"), Some((5.0, "check the oven".into())));
        assert_eq!(remind("Remind me to call Sam in half an hour"), Some((30.0, "call Sam".into())));
        for t in ["remind me tomorrow to call", "remind me in 5 minutes to call at 6", "remind me in 5 days to pay", "remind me in 0 minutes to pay", "remind me in 5 minutes to call every day", "remind me in some minutes to pay", "remind me in 5 minutes to call in 10 minutes"] {
            assert_eq!(remind(t), None, "{t}");
        }
        assert_eq!(note("write down that Asha likes mangoes").as_deref(), Some("Asha likes mangoes"));
    }
    #[test]
    fn direct() {
        let mut h = hands();
        for q in ["louder", "quieter", "volume 35%", "mute", "unmute", "next", "previous", "pause", "play", "close Test", "quit Test", "set a timer for 3 minutes", "open Downloads", "scroll down", "a bit more", "too far", "open the wifi settings", "open bluetooth", "maximise Test", "show the desktop", "lock the screen", "brightness 40", "dim the screen"] {
            assert!(act(&mut h, q).is_some(), "{q}");
        }
        assert_eq!(note("note that Meet at five").as_deref(), Some("Meet at five"));
        assert_eq!(note("Write a note called shopping with milk").as_deref(), Some("shopping: milk"));
        assert_eq!(note("make a note named trip: passport").as_deref(), Some("trip: passport"));
        assert_eq!(note("jot down that the car needs oil").as_deref(), Some("the car needs oil"));
        for no in ["write a note called x with what is this?", "write a note called a and mute with b", "write a note called shopping", "write a note called x with y. Open Downloads", "write a note to Ben", "make a note called shopping", "make a note about the trip", "take a note named x"] {
            assert_eq!(note(no), None, "{no}");
        }
        assert_eq!(folder("Open my Downloads folder").as_deref(), Some("~/Downloads"));
    }
    #[test]
    fn two_things() {
        let mut h = hands();
        for q in ["quieter and pause", "mute then open Downloads", "open Downloads and Documents", "open Test and maximise it", "mute, and then close Test", "volume 30 and pause and open Downloads", "lock the screen and mute", "open Downloads and set a timer for 3 minutes"] {
            assert!(act(&mut h, q).is_some(), "{q}");
        }
        act(&mut h, "volume 40 and brightness 70").unwrap();
        assert_eq!((h.shell.volume().unwrap().0, h.shell.light().unwrap()), (40, 70));
        act(&mut h, "volume up 10 and reduce the brightness by 20%").unwrap();
        assert_eq!((h.shell.volume().unwrap().0, h.shell.light().unwrap()), (50, 50));
        // One part he can't do at once: nothing is done at all.
        assert_eq!(act(&mut h, "volume 10 and book a table"), None);
        assert_eq!(h.shell.volume().unwrap().0, 50);
        // What fails is said first, and nothing follows it.
        let r = act(&mut h, "put Test on the other screen and volume 5").unwrap();
        assert!(r.starts_with(tools::FAILED) && r.contains("left the rest"), "{r}");
        assert_eq!(h.shell.volume().unwrap().0, 50);
        let r = act(&mut h, "volume 60 and put Test on the other screen").unwrap();
        assert!(r.starts_with(tools::FAILED) && r.contains("60%"), "{r}");
    }
    #[test]
    fn leave_to_the_brain() {
        let mut h = hands();
        for q in ["play dead", "open the door", "close to home", "note the difference between cats and dogs", "next week",
            "mute?", "could you unmute", "volume 120", "volume -20", "maybe louder", "new tab", "go back", "refresh", "a bit more", "open Test and close Test", "scroll down and mute", "note that x and mute",
            "previous appointment", "play it twice", "pause the timer", "next and previous", "mute and unmute", "quieter and louder", "mute and dance", "mute, also pause", "open Downloads and downloads",
            "quit Te", "close Test if idle", "close Test?", "close all", "do not quit Test", "open the Downloads file", "note that maybe tomorrow", "note that why is it late", "note that the train is late; mute",
            "note that lunch is ready. Open Downloads", "note that x, send it", "note that", "make a note that", "take a note that:", "note that a and b", "note that x\nplay",
            "set a timer for 0 minutes", "set a timer for 30 hours", "set a timer for five", "timer for 3 minutes or 4", "lock the door", "mute and note that x", "mute and what time is it", "mute and pause and play and louder"] {
            assert_eq!(act(&mut h,q),None,"{q}");
        }
    }
    #[test]
    fn sums() {
        for (q, a) in [("what's 12*7?", "84"), ("What is 15% of 240", "36"), ("1,200 plus 34.5", "1,234.5"), ("2^10", "1,024"), ("(3 + 4) x 5", "35"), ("10 / 4", "2.5"), ("-3 + 1", "-2"), ("7 minus 10", "-3"), ("0*-1", "0"), ("120 - 45", "75"), ("10 - 2 - 3", "5")] {
            assert_eq!(maths(q).as_deref(), Some(a), "{q}");
        }
        for q in ["2026-12-28", "24/7", "what is 5", "1 / 0", "call 555 1234", "12 34 + 1", "(((", "what is love", "555-123-4567", "what is 987-6543", "+1-555-123-4567"] {
            assert_eq!(maths(q), None, "{q}");
        }
    }
    #[test]
    fn limits_and_close_guards() {
        assert_eq!(maths(&format!("1+{}1", "-".repeat(205))), None);
        assert_eq!(remind("remind me in 1441 minutes to pay"), None);
        assert!(remind("remind me in 1440 minutes to pay").is_some());
        let mut h = hands();
        assert_eq!(act(&mut h, &format!("note that {}", "a".repeat(111))), None);
        struct TwoDesk(Vec<crate::desk::Win>);
        impl crate::desk::Desk for TwoDesk {
            fn windows(&mut self) -> crate::desk::Res<Vec<crate::desk::Win>> { Ok(self.0.clone()) }
            fn look(&mut self, _: u64) -> crate::desk::Res<crate::desk::Look> { Err("no".into()) }
            fn picture(&mut self, _: u64, _: u32) -> crate::desk::Res<Vec<u8>> { Err("no".into()) }
            fn press(&mut self, _: u64, _: u32, _: crate::desk::Press) -> crate::desk::Res<bool> { Ok(false) }
            fn press_at(&mut self, _: u64, _: i32, _: i32, _: crate::desk::Press) -> crate::desk::Res<bool> { Ok(false) }
            fn write(&mut self, _: u64, _: u32, _: &str, _: bool) -> crate::desk::Res<String> { Err("no".into()) }
            fn type_text(&mut self, _: u64, _: &str) -> crate::desk::Res<()> { Ok(()) }
            fn keys(&mut self, _: u64, _: &str) -> crate::desk::Res<()> { Ok(()) }
            fn scroll(&mut self, _: u64, _: Option<u32>, _: crate::desk::Way, _: u32) -> crate::desk::Res<()> { Ok(()) }
            fn drag(&mut self, _: u64, _: (i32, i32), _: (i32, i32)) -> crate::desk::Res<()> { Ok(()) }
            fn front(&mut self, _: u64) -> crate::desk::Res<()> { Ok(()) }
            fn close(&mut self, _: u64) -> crate::desk::Res<()> { Ok(()) }
            fn apps(&mut self) -> crate::desk::Res<Vec<String>> { Ok(vec![]) }
            fn open_app(&mut self, _: &str) -> crate::desk::Res<crate::desk::Win> { Err("no".into()) }
            fn user_busy(&mut self) -> bool { false }
        }
        use std::sync::Arc;
        let wins = vec![
            crate::desk::Win { id: 1, app: "Dup".into(), exe: "a.exe".into(), ..Default::default() },
            crate::desk::Win { id: 2, app: "Dup".into(), exe: "b.exe".into(), ..Default::default() },
            crate::desk::Win { id: 3, app: "Admin".into(), exe: "admin.exe".into(), locked: true, ..Default::default() },
        ];
        let mut h = Hands::new(Default::default(), Arc::new(crate::fake::TestShell::default()), Arc::new(Quiet), Default::default(), Arc::new(move |_| Ok(Box::new(TwoDesk(wins.clone())))));
        assert_eq!(act(&mut h, "close Dup"), None);
        assert_eq!(act(&mut h, "close Admin"), None);
    }
}
