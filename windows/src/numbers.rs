//! "Show numbers": a small number on everything that can be pressed in the window in front, and then you say the one you mean. No brain is asked, so it helps just where a name isn't enough: icons without one, or five buttons called the same.
//! A number belongs to the very thing it was put on. When that thing has moved, changed or got covered, nothing is pressed.
use crate::desk::{Item, Press, Rect, Sign};
use crate::screen;
use crate::text::{first, groups, has, swap, words};
use crate::tools::Hands;
use std::time::Instant;

#[derive(Debug, PartialEq)]
enum Want {
    Show,
    Hide,
    Press(usize, Press),
}
/// What got the numbers, in their order.
#[derive(Default)]
pub struct Tags {
    win: u64,
    app: String,
    list: Vec<Item>,
    since: Option<Instant>,
}
const SMALL: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

/// 1 to 999, in figures or in words. Nothing when anything else is in it: a number is never guessed out of a sentence.
fn number(t: &str) -> Option<usize> {
    let t = t.trim().to_lowercase();
    // What a number alone is often heard as.
    if let Some(n) = [("won", 1), ("to", 2), ("too", 2), ("for", 4), ("fore", 4), ("ate", 8)].iter().find(|x| x.0 == t) {
        return Some(n.1);
    }
    if has(&t, r"^\d{1,3}$") {
        return t.parse().ok().filter(|n| *n > 0);
    }
    if let Some(g) = groups(&t, r"^(\d):(\d\d)$") {
        // "One thirty" is written down as a time.
        return format!("{}{}", g[1], g[2]).parse().ok().filter(|n| *n > 0);
    }
    let t = t.replace('-', " ").replace("fourty", "forty");
    let w: Vec<&str> = t.split_whitespace().collect();
    if w.is_empty() || w.len() > 5 {
        return None;
    }
    let small = |w: &str| if w == "oh" { Some(0) } else { SMALL.iter().position(|s| *s == w) };
    let tens = |w: &str| TENS.iter().position(|s| *s == w).map(|i| (i + 2) * 10);
    let two = |w: &[&str]| match w {
        [a] => small(a).or(tens(a)),
        [a, b] => {
            let b = small(b).filter(|b| *b < 10)?;
            match tens(a) {
                Some(t) => (b > 0).then_some(t + b),
                None => ["zero", "oh"].contains(a).then_some(b),
            }
        }
        _ => None,
    };
    if let Some(i) = w.iter().position(|w| *w == "hundred") {
        let h = match (i, w[0]) {
            (0, _) | (1, "a") => 1,
            (1, x) => small(x).filter(|h| (1..10).contains(h))?,
            _ => return None,
        };
        let rest = &w[i + 1..];
        let rest = match rest {
            ["and"] => return None,
            ["and", r @ ..] => r,
            r => r,
        };
        return if rest.is_empty() { Some(h * 100) } else { two(rest).filter(|n| *n > 0).map(|n| h * 100 + n) };
    }
    if let Some(n) = two(&w) {
        return (n > 0).then_some(n);
    }
    // "One twenty three", "two oh five".
    let h = small(w[0]).filter(|h| (1..10).contains(h) && w.len() > 1)?;
    two(&w[1..]).filter(|n| *n > 9 || w[1] == "oh").map(|n| h * 100 + n)
}
/// Nothing when it is about something else. A bare number means something only while numbers show.
fn meant(raw: &str, up: bool) -> Option<Want> {
    let t = swap(raw.trim(), r"[.!?,]+$", "").to_lowercase();
    let t = swap(&t, r"^(?:(?:hey|hi|ok|okay|so|um|uh|well|now|alright|all right|yes|yeah|ronin|just|please|can you|could you|will you|would you)[,.]* +)+", "");
    let t = swap(&t, r"(?:,? (?:please|for me|right now|now|ronin))+$", "");
    if has(&t, r"^(?:show|display|give|put up|bring up|turn on)(?: me)?(?: the| all the| all)? numbers?(?: again)?(?: on (?:the |my |this )?(?:screen|buttons?|page|window|everything))?$") {
        return Some(Want::Show);
    }
    if has(&t, r"^(?:hide|remove|clear|take away|take off|turn off|no more|get rid of)(?: the| all the| all| these| those)? numbers?(?: again)?$") {
        return Some(Want::Hide);
    }
    if !up {
        return None;
    }
    let g = groups(&t, r"^(?:(double|right)[- ]?click(?: on)? |(?:(?:left[- ]?)?click|press|tap|hit|push|choose|pick|select|take|open|go to|go for)(?: on)? )?(?:the )?(?:(?:number|button|no\.?|#) ?)?(.+)$")?;
    let how = match g[1].as_str() {
        "double" => Press::Twice,
        "right" => Press::Right,
        _ => Press::Once,
    };
    number(&g[2]).map(|n| Want::Press(n, how))
}
/// Esc took them away. A number said after that means nothing any more.
pub static GONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// What you typed, when it is about the numbers.
pub fn hear(h: &mut Hands, t: &str) -> Option<String> {
    if GONE.swap(false, std::sync::atomic::Ordering::SeqCst) {
        h.screen.tags = Tags::default()
    }
    let fresh = h.screen.tags.since.is_some_and(|s| s.elapsed().as_secs() < 200);
    let up = fresh && h.desk().is_ok_and(|d| d.numbered());
    let late = !up && h.screen.tags.since.is_some_and(|s| s.elapsed().as_secs() < 60);
    let Some(want) = meant(t, up || late) else {
        // You went on to something else.
        if up {
            h.screen.tags = Tags::default();
            let _ = h.desk().map(|d| d.sign(0, Sign::Clear));
        }
        return None;
    };
    match want {
        Want::Hide => {
            let had = up;
            h.screen.tags = Tags::default();
            let _ = h.desk().map(|d| d.sign(0, Sign::Clear));
            Some(if had { "The numbers are gone." } else { "There are no numbers up." }.into())
        }
        Want::Show => Some(h.step(show).unwrap_or("Stopped.".into())),
        Want::Press(..) if late => {
            h.screen.tags = Tags::default();
            Some("The window changed, so the numbers are gone and I pressed nothing. Say \"show numbers\" again.".into())
        }
        Want::Press(n, how) => Some(h.step(|h| press(h, n, how)).unwrap_or("Stopped.".into())),
    }
}
fn show(h: &mut Hands) -> String {
    h.screen.tags = Tags::default();
    let Some(w) = screen::ahead(h).filter(|w| !w.locked) else { return "There is no window in front that I can number.".into() };
    h.front.step("Numbering the buttons");
    if let Err(e) = screen::again(h, w.id) {
        return e;
    }
    let mut l: Vec<Item> = h.screen.now().map_or(vec![], |s| pressable(&s.look.items));
    let Ok(d) = h.desk() else { return String::new() };
    l.retain(|i| d.clear_at(w.id, i.at.0 + i.at.2 / 2, i.at.1 + i.at.3 / 2));
    let mut l = lined(l);
    l.truncate(250);
    if l.is_empty() {
        return format!("I see nothing in {} that I can put a number on.", w.app);
    }
    d.sign(w.id, Sign::Numbers(l.iter().map(|i| i.at).collect()));
    let n = l.len();
    h.screen.tags = Tags { win: w.id, app: w.app, list: l, since: Some(Instant::now()) };
    if n == 1 { "There is only number 1.".into() } else { format!("Say or type a number from 1 to {n}.") }
}
fn press(h: &mut Hands, n: usize, how: Press) -> String {
    let t = std::mem::take(&mut h.screen.tags);
    let Some(i) = t.list.get(n - 1).cloned() else {
        let all = t.list.len();
        h.screen.tags = t;
        return if all == 1 { "There is only number 1.".into() } else { format!("There is no {n}. They go from 1 to {all}.") };
    };
    const AGAIN: &str = "I pressed nothing. Say \"show numbers\" again.";
    let _ = h.desk().map(|d| d.sign(0, Sign::Clear));
    if has(&i.name, r"\b(?:pay|buy|purchase|place (?:your |the )?order|order now|checkout|donate|subscribe)\b") {
        return format!("That one is about paying, so I pressed nothing. If you want it, say \"click {}\".", first(&i.name, 60));
    }
    if screen::again(h, t.win).is_err() {
        return format!("That window is gone. {AGAIN}");
    }
    let near = |a: Rect, b: Rect| [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)].iter().all(|(a, b)| (a - b).abs() < 4);
    let Some(now) = h.screen.now().and_then(|s| s.look.items.iter().find(|x| x.kind == i.kind && x.name == i.name && near(x.at, i.at)).cloned()) else {
        return format!("The window changed meanwhile. {AGAIN}");
    };
    let name = if i.name.trim().is_empty() || words(&i.name).len() > 5 { format!("number {n}") } else { i.name.trim().to_string() };
    h.front.step(&format!("Pressing {name}"));
    match screen::touch(h, t.win, &now, how) {
        Err(e) => format!("I couldn't press number {n}: {e}"),
        Ok(_) if now.writes => format!("The cursor is in {name}."),
        Ok(_) => format!("{} {name} in {}.", match how { Press::Once => "Clicked", Press::Twice => "Double-clicked", Press::Right => "Right-clicked" }, t.app),
    }
}
/// What a hand would press, each thing once.
fn pressable(l: &[Item]) -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    for i in l {
        let fits = i.enabled && !i.password && (i.works || i.writes) && i.at.2 >= 5 && i.at.3 >= 5;
        if !fits || !["button", "link", "field", "checkbox", "radio", "menu", "tab", "item", "combo", "slider", "row", "cell", "image", "text", screen::WORD].contains(&i.kind.as_str()) || screen::person(&i.name) {
            continue;
        }
        let same = |a: &Item| (a.at.0 - i.at.0).abs() < 4 && (a.at.1 - i.at.1).abs() < 4 && (a.at.2 - i.at.2).abs() < 8 && (a.at.3 - i.at.3).abs() < 8;
        // A link around a button of the same size is one thing to the eye. The inner one stays.
        match out.iter().rposition(same) {
            Some(k) => out[k] = i.clone(),
            None => out.push(i.clone()),
        }
    }
    out
}
/// In the order one reads: things whose middles are nearly level belong to one line. Closing the window is what nobody wants by mistake, so that comes last.
fn lined(mut l: Vec<Item>) -> Vec<Item> {
    let mid = |i: &Item| i.at.1 + i.at.3 / 2;
    l.sort_by_key(mid);
    let mut rows: Vec<Vec<Item>> = vec![];
    for i in l {
        match rows.last_mut() {
            Some(r) if (mid(&i) - mid(&r[0])).abs() <= (i.at.3.min(r[0].at.3) / 2).clamp(4, 20) => r.push(i),
            _ => rows.push(vec![i]),
        }
    }
    let (corner, mut out): (Vec<Item>, Vec<Item>) = rows
        .into_iter()
        .flat_map(|mut r| {
            r.sort_by_key(|i| i.at.0);
            r
        })
        .partition(|i| has(&i.name, r"^(?:close|minimi[sz]e|maximi[sz]e|restore)$"));
    out.extend(corner);
    out
}

/// How big the badge of a number is. `k` is the scale of the screen.
pub fn size(n: usize, k: f32) -> (i32, i32) {
    let w = [17.0, 23.0, 30.0][n.to_string().len().min(3) - 1];
    ((w * k) as i32, (16.0 * k) as i32)
}
/// Where each badge goes: on its own thing, and neither on another badge nor on the middle of something else.
pub fn places(l: &[Rect], all: Rect, k: f32) -> Vec<Rect> {
    let over = |a: Rect, b: Rect| -> i64 {
        let x = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
        let y = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
        if x > 0 && y > 0 { x as i64 * y as i64 } else { 0 }
    };
    let holds = |r: Rect, p: (i32, i32)| p.0 >= r.0 - 1 && p.1 >= r.1 - 1 && p.0 <= r.0 + r.2 + 1 && p.1 <= r.1 + r.3 + 1;
    let mids: Vec<(i32, i32)> = l.iter().map(|r| (r.0 + r.2 / 2, r.1 + r.3 / 2)).collect();
    let mut out: Vec<Rect> = vec![];
    for (i, &f) in l.iter().enumerate() {
        let (w, h) = size(i + 1, k);
        let (right, bottom, y, mx) = (f.0 + f.2, f.1 + f.3, mids[i].1 - h / 2, mids[i].0 - w / 2);
        let bit = |n: f32| (n * k) as i32;
        // Beside the words of it first, half over its left edge; then its corners; last of all right on it.
        let mut spots = if f.3 > bit(60.0) { vec![] } else { vec![(f.0 - w + bit(5.0), y)] };
        spots.extend([(f.0 - w / 2, f.1 - h / 2), (right - w / 2, f.1 - h / 2), (f.0 - w / 2, bottom - h / 2), (right - w / 2, bottom - h / 2), (right - bit(5.0), y), (mx, f.1 - h + bit(4.0)), (mx, bottom - bit(4.0)), (f.0 + 1, y), (right - w - 1, y), (mx, y)]);
        let mut best = ((f.0, f.1, w, h), i64::MAX);
        for (n, (x, y)) in spots.into_iter().enumerate() {
            let r = (x.min(all.0 + all.2 - w).max(all.0), y.min(all.1 + all.3 - h).max(all.1), w, h);
            let mut cost = n as i64 + out.iter().map(|o| over(*o, r) * 10).sum::<i64>();
            cost += mids.iter().enumerate().filter(|(j, m)| *j != i && holds(r, **m)).count() as i64 * 300;
            if over(f, r) < 1 {
                cost += 2000;
            }
            if holds(r, mids[i]) {
                cost += 6;
            }
            if cost < best.1 {
                best = (r, cost);
            }
        }
        out.push(best.0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_in_words() {
        for (t, n) in [("7", 7), ("seven", 7), ("twenty-one", 21), ("Forty Two", 42), ("fourty two", 42), ("one hundred and three", 103), ("a hundred", 100), ("hundred", 100), ("one twenty three", 123), ("two oh five", 205), ("1:30", 130), ("to", 2), ("for", 4), ("nineteen", 19), ("ninety", 90)] {
            assert_eq!(number(t), Some(n), "{t}");
        }
        for t in ["zero", "0", "seven eight", "twenty ten", "seven mails", "one of them", "hundred and", "", "1234", "twenty zero", "a"] {
            assert_eq!(number(t), None, "{t}");
        }
    }
    #[test]
    fn what_was_meant() {
        for t in ["show numbers", "Show me the numbers.", "ok show numbers please", "Ronin, show numbers on the screen", "show number"] {
            assert_eq!(meant(t, false), Some(Want::Show), "{t}");
        }
        for t in ["seven", "7", "number seven", "click on 7", "press number 7", "7 please", "okay, seven", "tap the number seven", "open 7"] {
            assert_eq!(meant(t, true), Some(Want::Press(7, Press::Once)), "{t}");
            assert_eq!(meant(t, false), None, "{t}");
        }
        assert_eq!(meant("double click 12", true), Some(Want::Press(12, Press::Twice)));
        assert_eq!(meant("right-click twelve", true), Some(Want::Press(12, Press::Right)));
        assert_eq!(meant("hide the numbers.", true), Some(Want::Hide));
        for t in ["open numbers", "show page numbers", "show me the numbers in this sheet", "open seven mails", "show the numbers of last month", "set a timer for 7 minutes", "volume 30", "scroll down", "stop", "yes", "add two numbers", "open the second one", "what is seven times eight"] {
            assert_eq!(meant(t, true), None, "{t}");
        }
    }
    #[test]
    fn badges_keep_apart() {
        // A toolbar, a list, and a big field below: each badge touches its own thing and no other badge.
        let mut l: Vec<Rect> = (0..12).map(|i| (100 + i * 34, 60, 30, 28)).collect();
        l.extend((0..15).map(|i| (110, 120 + i * 22, 300, 20)));
        l.push((100, 480, 500, 200));
        for k in [1.0, 1.5] {
            let p = places(&l, (90, 40, 700, 700), k);
            for (i, a) in p.iter().enumerate() {
                let hit = |x: Rect, y: Rect| x.0 < y.0 + y.2 && y.0 < x.0 + x.2 && x.1 < y.1 + y.3 && y.1 < x.1 + x.3;
                assert!(hit(*a, l[i]), "{i} beside its thing");
                assert!(a.0 >= 90 && a.1 >= 40);
                assert!(p.iter().skip(i + 1).filter(|b| hit((a.0 + 1, a.1 + 1, a.2 - 2, a.3 - 2), **b)).count() < 1 + (k > 1.0) as usize, "{i} on another at {k}");
            }
        }
    }
    #[test]
    fn shown_and_pressed() {
        use crate::{fake, wire::Stop};
        use std::sync::Arc;
        struct Quiet;
        impl crate::tools::Front for Quiet {
            fn step(&self, _: &str) {}
            fn words(&self, _: &str) {}
            fn confirm(&self, _: &str, _: &str, _: bool) -> bool { false }
            fn command(&self, _: &str) -> bool { false }
        }
        let mut h = Hands::new(Stop::default(), Arc::new(fake::TestShell::default()), Arc::new(Quiet), Default::default(), Arc::new(|_| Ok(Box::new(fake::TestDesk::default()))));
        let mut say = |t: &str| crate::quick::act(&mut h, t);
        assert_eq!(say("2"), None);
        // The field, Send and the box to tick. Never the password.
        assert_eq!(say("show numbers").unwrap(), "Say or type a number from 1 to 3.");
        assert_eq!(say("nine").unwrap(), "There is no 9. They go from 1 to 3.");
        assert_eq!(say("click three").unwrap(), "Clicked Dark mode in Test.");
        assert_eq!(say("three"), None);
        say("show numbers");
        assert_eq!(say("hide numbers").unwrap(), "The numbers are gone.");
        assert_eq!(say("1"), None);
    }
}
