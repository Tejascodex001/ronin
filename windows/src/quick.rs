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
    let s = format!("{x:.8}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let (w, f) = s.split_once('.').map_or((s, None), |(w, f)| (w, Some(f)));
    let (sign, w) = w.strip_prefix('-').map_or(("", w), |w| ("-", w));
    let w: Vec<&str> = w.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
    Some(format!("{sign}{}{}", w.join(","), f.map_or(String::new(), |f| format!(".{f}"))))
}
fn maths(t: &str) -> Option<String> {
    let t = swap(t, r"^(?:what(?:'s| is)|how much is|calculate|compute) |[=?.]+$|(?<=\d),(?=\d{3}(?!\d))", "");
    // "2026-12-28" and "24/7" are no sums.
    if has(&t, r"^\d{1,4}([-/])\d{1,2}(\1\d{1,4})?$") {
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
    if has(&t, r"^(?:un-?mute|turn (?:the )?sound (?:back )?on)(?: (?:the )?(?:sound|pc|computer))?$") {
        return go("set_volume", json!({"mute": false}));
    }
    if has(&t, r"^(?:mute|turn (?:the )?sound off)(?: (?:the )?(?:sound|pc|computer))?$") {
        return go("set_volume", json!({"mute": true}));
    }
    if let Some(g) = groups(&t, r"^(?:set |turn )?(?:the )?(?:volume|sound)(?: up| down)?(?: to)? (\d{1,3}) ?(?:%|per ?cent)?$") {
        return go("set_volume", json!({"percent": g[1].parse::<u32>().ok()?.min(100)}));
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
    const COUNT: &str = r"(\d+(?:\.\d+)?|half an?|an?|[a-z]+(?:-five)?)[ -](second|minute|min|hour)s?";
    if let Some(g) = groups(&t, &format!(r"^(?:set |start )?(?:a |an )?timer (?:for |of )?{COUNT}$")).or_else(|| groups(&t, &format!(r"^(?:set |start )?(?:a |an )?{COUNT} timer$"))) {
        let n = number(&g[1])? * match g[2].to_lowercase().as_str() { "second" => 1.0 / 60.0, "hour" => 60.0, _ => 1.0 };
        return go("set_timer", json!({"minutes": n}));
    }
    if let Some(g) = groups(&t, r"^(?:take a |make a )?note(?: that)?[:,]? (.{3,})$").filter(|_| has(&t, "^(?:take|make) |^note:")) {
        return go("take_note", json!({"text": g[1]}));
    }
    if let Some(u) = crate::web::asked(&t) {
        return go("open_url", json!({"url": u.to_string()}));
    }
    let g = groups(&t, r"^(?:open|start|launch|go to)(?: up)? (?:the |my )?(.{2,40}?)(?: app| program| website)?$")?;
    let n = g[1].trim().to_lowercase();
    if !t.to_lowercase().starts_with("go to") {
        let d = h.desk().ok()?;
        if let Some(a) = d.apps().ok()?.into_iter().find(|a| a.to_lowercase() == n) {
            return Some(match d.open_app(&a) {
                Ok(w) => {
                    h.talk.saw_private = true;
                    format!("{} is open.", w.app)
                }
                Err(e) => e,
            });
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
    #[test]
    fn sums() {
        for (q, a) in [("what's 12*7?", "84"), ("What is 15% of 240", "36"), ("1,200 plus 34.5", "1,234.5"), ("2^10", "1,024"), ("(3 + 4) x 5", "35"), ("10 / 4", "2.5"), ("-3 + 1", "-2"), ("7 minus 10", "-3")] {
            assert_eq!(maths(q).as_deref(), Some(a), "{q}");
        }
        for q in ["2026-12-28", "24/7", "what is 5", "1 / 0", "call 555 1234", "12 34 + 1", "(((", "what is love"] {
            assert_eq!(maths(q), None, "{q}");
        }
    }
}
