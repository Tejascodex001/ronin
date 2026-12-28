//! What needs no brain at all: done in an instant, also on the oldest PC and without the internet.
//! Only whole sentences that can mean one thing. Anything else goes to the brain.
use crate::text::{groups, has, swap, Args};
use crate::tools::{self, Hands};
use serde_json::{json, Value};

const HOMES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com/"), ("gmail", "https://mail.google.com/"), ("google", "https://www.google.com/"), ("google maps|maps", "https://www.google.com/maps"),
    ("github", "https://github.com/"), ("wikipedia", "https://www.wikipedia.org/"), ("whatsapp web", "https://web.whatsapp.com/"), ("chatgpt", "https://chatgpt.com/"), ("netflix", "https://www.netflix.com/"),
];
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
    let g = groups(t, r"^(?:note that |note: |write down that |(?:take|make) a note(?: that)?[:,]? )(.+)$")?;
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
pub fn act(h: &mut Hands, said: &str) -> Option<String> {
    let t = swap(said.trim(), r"^(?:hey |ok(?:ay)? )?(?:ronin[, ]+)?(?:please |can you |could you )?|(?:,? please)?[.!?]*$", "");
    if t.len() > 120 || t.is_empty() {
        return None;
    }
    let mut go = |name: &str, a: Value| Some(tools::call(h, name, &Args(a)));
    if has(&t, r"^(?:what(?:'s| is) the time(?: now)?|what time is it(?: now)?|the time|time)$") {
        return crate::pc::clock().split_once(", ").map(|c| format!("It's {}.", c.1));
    }
    if has(&t, r"^what(?:'s| is) (?:the date|today'?s date|the date today)$|^what day is (?:it|today)(?: today)?$") {
        return crate::pc::clock().split_once(", ").map(|c| format!("It's {}.", c.0));
    }
    if has(&t, r"^(?:how(?:'s| is) (?:the |my )?battery(?: doing)?|(?:what(?:'s| is) )?(?:the |my )?battery(?: level| status)?|how much (?:disk )?(?:space|storage) (?:do i have|is) left|(?:my )?pc status)$") {
        return Some(crate::pc::status());
    }
    if let Some(a) = maths(&t) {
        return Some(a);
    }
    if let Some(a) = talk(&t) {
        return Some(a.into());
    }
    // Do not turn a question, a suggestion or two wishes into one action.
    if has(said.trim(), r"[?？؟;\r\n&]|\.\.|(?:^|[, ])(?:can you|could you|would you|and|or|then|also|maybe|perhaps|possibly|probably|if|unless|instead|might|unsure|not sure|i think|i guess|should|don['’]t|do not)\b") {
        return None;
    }
    if let Some(path) = folder(&t) {
        return go("open_file", json!({"path":path}));
    }
    if let Some(g) = groups(&t, r"^(?:close|quit) (?:the )?([\p{L}\p{N}][\p{L}\p{N} ._-]{0,39}?)(?: app)?$") {
        let name = g[1].to_lowercase();
        let windows = h.desk().ok()?.windows().ok()?;
        let mut exact = windows.iter().filter(|w| w.app.to_lowercase() == name || w.exe.trim_end_matches(".exe") == name);
        let w = exact.next()?;
        if w.locked || w.app.is_empty() || exact.any(|other| other.exe != w.exe) {
            return None;
        }
        return Some(tools::call(h, "quit_app", &Args(json!({"name":name}))));
    }
    if has(&t, r"^(?:un-?mute|turn (?:the )?sound (?:back )?on)(?: (?:the )?(?:sound|pc|computer))?$") {
        return go("set_volume", json!({"mute": false}));
    }
    if has(&t, r"^(?:mute|turn (?:the )?sound off)(?: (?:the )?(?:sound|pc|computer))?$") {
        return go("set_volume", json!({"mute": true}));
    }
    if let Some(g) = groups(&t, r"^(?:set |turn |put )?(?:the )?(?:volume|sound)(?: (?:up|down) to| to| at)? ([0-9]{1,3}) ?(?:%|per ?cent)?$") {
        let n = g[1].parse::<u32>().ok()?;
        return if n <= 100 { go("set_volume", json!({"percent":n})) } else { None };
    }
    let up = has(&t, r"^(?:(?:turn )?(?:the )?(?:volume|sound) up|turn up the (?:volume|sound)|louder|turn it up|make it louder)$");
    if up || has(&t, r"^(?:(?:turn )?(?:the )?(?:volume|sound) down|turn down the (?:volume|sound)|quieter|turn it down|make it quieter)$") {
        let v = h.shell.volume().ok()?.0;
        return Some(tools::call(h, "set_volume", &Args(json!({"percent": if up { (v + 10).min(100) } else { v.saturating_sub(10) }}))));
    }
    if let Some(g) = groups(&t, r"^(play|pause|resume|next|previous|skip|stop)(?: (?:the |this )?(?:music|song|track|video|one))?$") {
        let a = match g[1].to_lowercase().as_str() {
            "stop" if t.len() < 5 => return None,
            "pause" | "stop" => "pause",
            "next" | "skip" => "next",
            "previous" => "previous",
            _ => "play",
        };
        return go("media", json!({"action": a})).map(|r| if r.starts_with("The key was pressed") { format!("I pressed the {a} key.") } else { r });
    }
    if let Some((n, what)) = remind(&t) {
        return go("set_timer", json!({"minutes": n, "label": what}));
    }
    if let Some(g) = groups(&t, &format!(r"^(?:set |start )?(?:a |an )?timer (?:for |of )?{COUNT}$")).or_else(|| groups(&t, &format!(r"^(?:set |start )?(?:a |an )?{COUNT} timer$"))) {
        let n = number(&g[1])? * match g[2].to_lowercase().as_str() { "second" => 1.0 / 60.0, "hour" => 60.0, _ => 1.0 };
        if !(n > 0.0 && n <= 1440.0) { return None; }
        return go("set_timer", json!({"minutes": n}));
    }
    if let Some(text) = note(&t) {
        return go("take_note", json!({"text":text}));
    }
    if let Some(u) = crate::web::asked(&t) {
        return go("open_url", json!({"url": u.to_string()}));
    }
    let g = groups(&t, r"^(?:open|start|launch|go to)(?: up)? (?:the |my )?(.{2,40}?)(?: app| program| website)?$")?;
    let n = g[1].trim().to_lowercase();
    if !t.to_lowercase().starts_with("go to") {
        let d = h.desk().ok()?;
        if let Some(a) = d.apps().ok()?.into_iter().find(|a| a.to_lowercase() == n) {
            let r = tools::call(h, "open_app", &Args(json!({"name":a})));
            return Some(r.lines().next().unwrap_or_default().to_owned());
        }
    }
    let u = HOMES.iter().find(|x| has(&n, &format!("^(?:{})$", x.0))).map(|x| x.1.to_string()).or_else(|| has(&n, r"^(?:[a-z0-9-]+\.)+(?:com|org|net|io|dev|ai|in|co|app|edu|gov|co\.in|co\.uk)$").then(|| format!("https://{n}/")))?;
    go_url(h, &u)
}
fn go_url(h: &mut Hands, u: &str) -> Option<String> {
    Some(tools::call(h, "open_url", &Args(json!({"url": u}))))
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
        Hands::new(Default::default(), Arc::new(crate::fake::TestShell::default()), Arc::new(Quiet), Default::default(), Box::new(|_| Ok(Box::new(crate::fake::TestDesk::default()))))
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
        for q in ["louder", "quieter", "volume 35%", "mute", "unmute", "next", "previous", "pause", "play", "close Test", "quit Test", "set a timer for 3 minutes", "open Downloads"] {
            assert!(act(&mut h, q).is_some(), "{q}");
        }
        assert_eq!(note("note that Meet at five").as_deref(), Some("Meet at five"));
        assert_eq!(folder("Open my Downloads folder").as_deref(), Some("~/Downloads"));
    }
    #[test]
    fn leave_to_the_brain() {
        let mut h = hands();
        for q in ["play dead", "open the door", "close to home", "note the difference between cats and dogs", "next week",
            "mute?", "could you unmute", "volume 120", "volume up 10", "volume -20", "maybe louder", "quieter and pause",
            "previous appointment", "play it twice", "pause the timer", "next and previous", "mute then open Downloads",
            "quit Te", "close Test if idle", "close Test?", "close all", "do not quit Test", "open Downloads and Documents",
            "open the Downloads file", "note that maybe tomorrow", "note that why is it late", "note that the train is late; mute",
            "note that lunch is ready. Open Downloads", "note that x, send it", "note that", "make a note that", "take a note that:", "note that a and b", "note that x\nplay",
            "set a timer for 0 minutes", "set a timer for 30 hours", "set a timer for five", "timer for 3 minutes or 4", "lock the screen"] {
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
        let mut h = Hands::new(Default::default(), Arc::new(crate::fake::TestShell::default()), Arc::new(Quiet), Default::default(), Box::new(move |_| Ok(Box::new(TwoDesk(wins.clone())))));
        assert_eq!(act(&mut h, "close Dup"), None);
        assert_eq!(act(&mut h, "close Admin"), None);
    }
}
