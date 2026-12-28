//! Which name was meant when a word was misheard: "new time" is "new tab", "audio browser" the browser called Ardia, "design sink" the entry "Design sync" in the window.
//! It compares how words sound, not how they are written. All of this is only a guess, so little is replaced on the spot.
use crate::text::{groups, has, re, swap};

/// How letters are said one by one, from a to z.
const SAID: [&str; 26] = ["ay", "bee", "see", "dee", "ee", "ef", "jee", "aych", "iy", "jay", "kay", "el", "em", "en", "oh", "pee", "kew", "ar", "es", "tee", "yoo", "vee", "dabelyoo", "eks", "wiy", "zed"];
const NUMBERS: [&str; 13] = ["zero", "won", "to", "three", "for", "five", "six", "seven", "ate", "nine", "ten", "eleven", "twelve"];
/// From spelling to sound. Capitals stand for sounds that have no letter of their own.
const SPELLING: &[(&str, &str)] = &[
    (r"tion\b", "Sn"), ("ph", "f"), ("tch|ch", "C"), ("sh", "S"), (r"\bkn", "n"), (r"\bwr", "r"), ("wh", "w"), ("igh", "i"), ("ough", "o"), ("augh", "o"), ("th", "T"), ("ck", "k"), ("qu", "kw"), ("x", "ks"),
    (r"ng\b", "N"), ("c(?=[eiy])", "s"), ("c", "k"), ("dg", "j"), (r"(?<=[bcdfgklmnprstvzCST])e\b", ""), (r"\by", "Y"), (r"mb\b", "m"), ("z", "s"),
];
/// Sounds that are taken for each other, and how far apart they are.
const NEAR: &[(&str, f64)] = &[
    ("bp", 0.2), ("bm", 0.5), ("pm", 0.6), ("fv", 0.2), ("bv", 0.3), ("pf", 0.4), ("bf", 0.5), ("vw", 0.3), ("td", 0.2), ("tT", 0.3), ("dT", 0.3), ("sS", 0.3), ("sT", 0.4), ("fT", 0.4), ("CS", 0.3), ("Cj", 0.2), ("tC", 0.4), ("Sj", 0.4), ("sC", 0.5),
    ("kg", 0.2), ("nm", 0.3), ("nN", 0.2), ("lr", 0.5), ("lw", 0.4), ("rw", 0.5), ("Vr", 0.4), ("Vh", 0.3), ("Vw", 0.4), ("VY", 0.3), ("Vl", 0.6), ("kt", 0.7), ("pt", 0.7), ("pk", 0.7), ("gd", 0.7), ("bd", 0.7), ("dn", 0.7),
];
/// Roughly how it sounds: consonants by their sound, every vowel as V. "Ardia" is VrdV, "audio" VdV.
pub fn of(s: &str) -> Vec<char> {
    let mut t = String::new();
    for w in s.split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’').filter(|w| !w.is_empty()) {
        let n = w.chars().count();
        let inner: String = w.chars().skip(1).take(n.saturating_sub(2)).collect();
        // "RDR" is said letter by letter, and "2" is said "to".
        if let Some(x) = w.parse::<usize>().ok().and_then(|i| NUMBERS.get(i)) {
            t += x;
        } else if (2..=4).contains(&n) && w.bytes().all(|b| b.is_ascii_uppercase()) && !inner.contains(['A', 'E', 'I', 'O', 'U']) {
            w.bytes().for_each(|b| t += SAID[(b - b'A') as usize]);
        } else {
            t.extend(w.to_lowercase().chars().filter(|c| c.is_alphabetic()));
        }
        t.push(' ');
    }
    for (a, b) in SPELLING {
        t = swap(&t, &format!("(?-i:{a})"), b);
    }
    let mut out: Vec<char> = vec![];
    for c in t.chars().filter(|c| *c != ' ') {
        let c = if "aeiouy".contains(c) { 'V' } else { c };
        if out.last() != Some(&c) {
            out.push(c)
        }
    }
    out
}
fn change(a: char, b: char) -> f64 {
    if a == b {
        return 0.0;
    }
    NEAR.iter().find(|(p, _)| p.contains(a) && p.contains(b)).map_or(1.0, |p| p.1)
}
fn drop(c: char) -> f64 {
    match c {
        'V' | 'h' => 0.25,
        'r' => 0.4,
        'w' | 'Y' | 'l' => 0.6,
        _ => 0.8,
    }
}
/// 0 is the same sound, 1 has nothing in common.
pub fn far(a: &[char], b: &[char]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 1.0;
    }
    let all = |l: &[char]| l.iter().map(|c| drop(*c)).sum::<f64>();
    let mut row = vec![0.0];
    for c in b {
        row.push(row[row.len() - 1] + drop(*c))
    }
    for x in a {
        let mut next = vec![row[0] + drop(*x)];
        for (j, y) in b.iter().enumerate() {
            next.push((row[j] + change(*x, *y)).min(row[j + 1] + drop(*x)).min(next[j] + drop(*y)))
        }
        row = next;
    }
    (row[b.len()] / all(a).max(all(b))).min(1.0)
}
pub fn gap(a: &str, b: &str) -> f64 {
    far(&of(a), &of(b))
}
pub fn key(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
/// The words of a sentence and where they stand.
fn split(s: &str) -> Vec<(usize, usize)> {
    re(r"[\p{L}\p{N}]+(?:['’]\p{L}+)?").find_iter(s).flatten().map(|m| (m.start(), m.end())).collect()
}
fn words(s: &str) -> Vec<String> {
    split(s).iter().map(|&(a, b)| key(&s[a..b])).collect()
}
/// Names worth listening for: said in one to five words, no sentences, no bare numbers.
pub fn names<'a>(l: impl IntoIterator<Item = &'a str>, most: usize) -> Vec<String> {
    let (mut seen, mut out) = (std::collections::HashSet::new(), vec![]);
    for x in l {
        let n = swap(&swap(x, r"\s*[(\[|•·–—:].*$|[^\p{L}\p{N} '&.+-]", ""), r"\s+", " ").trim().to_string();
        let k = key(&n);
        if k.chars().filter(|c| c.is_alphabetic()).count() < 3 || n.chars().count() > 40 || n.split(' ').count() > 5 || !seen.insert(k) {
            continue;
        }
        out.push(n);
        if out.len() == most {
            break;
        }
    }
    out
}

/// What comes right behind these is a name.
const POINT: &str = r"^(?:(?:can|could|will|would|please|just|now|okay|ok|you|so|and|then|hey|ronin)[, ]+)*(?:click|press|tap|select|choose|pick|hit|open|show|launch|start|close|quit|go to|goto|switch to|click on|tap on|press on)(?: me)?(?: on)? (?:(?:the|my|a|an|on|to) )*";
/// "Open my audio browser": when nothing there is called so, the one that sounds like it was meant.
/// `there` are the names in the window, `apps` the programs on this PC.
pub fn point(s: &str, there: &[String], apps: &[String]) -> String {
    let same = s.to_string();
    let Some(head) = groups(s, POINT).map(|g| g[0].clone()).filter(|h| h.len() < s.len()) else { return same };
    let (verb, rest) = (head.to_lowercase(), &s[head.len()..]);
    let w = split(rest);
    // "My default browser" is not a name.
    if w.is_empty() || has(rest, r"^(?:\S+ ){1,2}browser\b") {
        return same;
    }
    let opens = ["open", "launch", "start", "go", "switch", "quit", "close"].iter().any(|v| verb.contains(v));
    let all: Vec<&String> = there.iter().chain(if opens { apps } else { &[] }).collect();
    let keys: Vec<String> = all.iter().map(|n| key(n)).collect();
    let mut best: Option<(usize, usize, f64)> = None;
    let mut second = 1.0f64;
    // How many of the words are the name: up to the end, or to where the sentence goes on.
    for m in 1..=w.len().min(5) {
        let said = &rest[w[0].0..w[m - 1].1];
        if keys.contains(&key(said)) {
            return same;
        }
        if m < w.len() && !has(&rest[w[m].0..w[m].1], r"^(?:and|then|for|please|browser|app|button|tab|page|menu|icon|on|in|at|to|now)$") {
            continue;
        }
        let v = of(said);
        if v.iter().all(|c| *c == 'V') {
            continue;
        }
        for (n, name) in all.iter().enumerate().filter(|(n, _)| keys[*n].chars().count() >= 4) {
            let g = far(&v, &of(name));
            if best.is_none_or(|b| g < b.2) {
                if let Some(b) = best.filter(|b| keys[b.1] != keys[n]) {
                    second = b.2
                }
                best = Some((m, n, g))
            } else if g < second && best.is_some_and(|b| keys[b.1] != keys[n]) {
                second = g
            }
        }
    }
    let Some((m, n, g)) = best else { return same };
    let name = all[n];
    // One that sends, deletes or pays is never put there: that is for the brain to think about.
    let near = if has(name, r"\b(?:send|delete|remove|buy|pay|order|post|publish|submit|check ?out|erase|sign out|log out|quit)\b") { -1.0 } else if verb.contains("start") { 0.12 } else { 0.3 };
    if g > near || (second - g <= 0.08 && g >= 0.1) {
        return same;
    }
    let said = &rest[w[0].0..w[m - 1].1];
    if crate::terms::steers(said) || crate::quick::home(said) {
        return same;
    }
    format!("{head}{name}{}", &rest[w[m - 1].1..])
}
/// A short command with one word misheard, such as "new time". `fits` says whether a sentence is a command.
pub fn command(s: &str, fits: impl Fn(&str) -> bool) -> Option<String> {
    let w: Vec<&str> = s.split_whitespace().collect();
    if !(2..=6).contains(&w.len()) || fits(s) {
        return None;
    }
    let mut best: Option<(String, f64)> = None;
    for i in 0..w.len() {
        let v = of(w[i]);
        if v.len() < 2 {
            continue;
        }
        for x in ["tab", "page", "scroll", "zoom", "refresh", "reload", "next", "previous", "new", "down", "up", "back", "forward", "top", "bottom"] {
            let g = far(&v, &of(x));
            if x.eq_ignore_ascii_case(w[i]) || g > 0.34 || best.as_ref().is_some_and(|b| g >= b.1) {
                continue;
            }
            let mut t = w.clone();
            t[i] = x;
            let c = t.join(" ");
            if fits(&c) {
                best = Some((c, g))
            }
        }
    }
    best.map(|b| b.0)
}
/// Whether nearly all words of `t` stand in `said`, in that order: then it is his own voice out of the speakers.
pub fn within(t: &str, said: &str) -> bool {
    let (a, b) = (words(t), words(said));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let mut row = vec![0usize; b.len() + 1];
    for x in &a {
        let mut before = 0;
        for j in 0..b.len() {
            let k = row[j + 1];
            row[j + 1] = if *x == b[j] || x.len() > 3 && gap(x, &b[j]) < 0.2 { before + 1 } else { k.max(row[j]) };
            before = k;
        }
    }
    row[b.len()] as f64 >= a.len() as f64 * if a.len() < 4 { 1.0 } else { 0.75 }
}
/// You talked while he still did: his words come first, then yours. This is your part, if there is one.
pub fn after(t: &str, said: &str) -> Option<String> {
    let (at, w, b) = (split(t), words(t), words(said));
    if w.len() < 3 {
        return None;
    }
    let new = |x: &String| !b.contains(x);
    for k in (0..w.len()).filter(|&k| new(&w[k]) && w.len() - k >= 2) {
        let n = w[k..].iter().filter(|x| new(x)).count();
        if n >= 2 && n * 2 >= w.len() - k {
            return Some(t[at[k].0..].to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn alike() {
        assert_eq!(of("Ardia").iter().collect::<String>(), "VrdV");
        assert_eq!(of("audio").iter().collect::<String>(), "VdV");
        assert_eq!(of("2"), of("to"));
        for (a, b, near) in [("time", "tab", true), ("sink", "sync", true), ("audio", "ardia", true), ("slack", "calendar", false), ("photo", "foto", true)] {
            assert_eq!(gap(a, b) <= 0.34, near, "{a} {b} {}", gap(a, b));
        }
        assert_eq!((gap("", "a"), gap("tab", "tab")), (1.0, 0.0));
    }
    #[test]
    fn the_name_that_was_meant() {
        let there = l(&["Design sync", "Settings", "Delete all", "Inbox"]);
        let apps = l(&["Ardia", "Notepad", "Spotify", "Calculator"]);
        for (s, want) in [
            ("Click on design sink.", "Click on Design sync."),
            ("open my audio", "open my Ardia"),
            ("Open Notepad.", "Open Notepad."),
            ("open spotty fly and play something", "open Spotify and play something"),
            ("Click delete hall", "Click delete hall"),
            ("open the audio browser", "open the audio browser"),
            ("open youtube", "open youtube"),
            ("what is the weather", "what is the weather"),
            ("open", "open"),
        ] {
            assert_eq!(point(s, &there, &apps), want);
        }
    }
    #[test]
    fn a_command_with_one_wrong_word() {
        let fits = |s: &str| ["new tab", "scroll down", "next page"].contains(&s);
        assert_eq!(command("new time", fits).as_deref(), Some("new tab"));
        assert_eq!(command("scroll town", fits).as_deref(), Some("scroll down"));
        assert_eq!(command("new tab", fits), None);
        assert_eq!(command("buy milk", fits), None);
    }
    #[test]
    fn his_own_voice_is_not_you() {
        let his = "I found three files in your downloads and opened the newest one.";
        assert!(within("found three files in your downloads", his));
        assert!(!within("close that and open my mail", his));
        assert_eq!(after("the newest one now close it please", his).as_deref(), Some("now close it please"));
        assert_eq!(after("found three files", his), None);
        assert_eq!(names(["File", "OK", "12:30", "Design sync (3)", "A sentence with far too many words in it", "file"], 9), ["File", "Design sync"]);
    }
}
