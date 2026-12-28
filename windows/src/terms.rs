//! Your own words: names and terms that hearing gets wrong, and how they are usually misheard.
//! They help in three places: he listens for them, wrong spellings are put right before he acts, and the brain knows them.
//! Kept as plain text, one per line, so it can be edited by hand: `Kubernetes: cooper netties`
use crate::desk::Res;
use crate::text::{first, has, re, safe, swap};
use std::path::PathBuf;

const MOST: usize = 300;
/// These steer him. Turning one of them into something else could make "stop" stop working, so they are never replaced.
const KEPT: &[&str] = &["yes", "yeah", "yep", "no", "nope", "ok", "okay", "stop", "wait", "cancel", "sure", "don't", "do it", "go ahead", "hold on", "never mind", "delete", "send", "ronin"];
pub fn steers(w: &str) -> bool {
    KEPT.contains(&w.trim().to_lowercase().as_str())
}
#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    pub write: String,
    pub heard: Vec<String>,
}
pub fn file() -> PathBuf {
    crate::config::dir().join("words.txt")
}
pub fn all() -> Vec<Term> {
    std::fs::read_to_string(file()).map_or(vec![], |t| parse(&t))
}
fn clean(s: &str) -> String {
    first(&swap(&s.replace([':', ','], ""), r"\s+", " "), 60).trim().to_string()
}
fn usable(h: &str, w: &str) -> bool {
    h.chars().filter(|c| c.is_alphabetic()).count() >= 3 && !steers(h) && h != w
}
fn join(l: &mut Vec<Term>, w: &str, heard: &[String]) {
    let i = l.iter().position(|t| t.write.to_lowercase() == w.to_lowercase()).unwrap_or_else(|| {
        l.push(Term { write: String::new(), heard: vec![] });
        l.len() - 1
    });
    l[i].write = w.into();
    for h in heard.iter().map(|h| clean(h)).filter(|h| usable(h, w)) {
        if l[i].heard.len() < 20 && !l[i].heard.iter().any(|x| x.to_lowercase() == h.to_lowercase()) {
            l[i].heard.push(h)
        }
    }
}
fn parse(s: &str) -> Vec<Term> {
    let mut out = vec![];
    for line in s.trim_start_matches('\u{feff}').lines().filter(|l| !l.trim_start().starts_with('#')) {
        let (w, h) = line.split_once(':').unwrap_or((line, ""));
        let w = clean(w);
        if !w.is_empty() && out.len() < MOST {
            join(&mut out, &w, &h.split(',').map(String::from).collect::<Vec<_>>());
        }
    }
    out
}
/// Adds a word, or new ways it is misheard.
pub fn add(write: &str, heard: &[String]) -> Res<()> {
    let w = clean(write);
    if w.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return Err("A word needs at least two letters.".into());
    }
    if let Some(bad) = heard.iter().map(|h| clean(h)).find(|h| !h.is_empty() && *h != w && !usable(h, &w)) {
        return Err(format!("\"{bad}\" can't be replaced: it is too short, or a word that steers Ronin."));
    }
    let mut l = all();
    if l.len() >= MOST && !l.iter().any(|t| t.write.to_lowercase() == w.to_lowercase()) {
        return Err(format!("The list is full ({MOST} words)."));
    }
    join(&mut l, &w, heard);
    save(&l)
}
pub fn remove(w: &str) -> Res<()> {
    let mut l = all();
    l.retain(|t| t.write != w);
    save(&l)
}
fn save(l: &[Term]) -> Res<()> {
    let t: String = l.iter().map(|t| if t.heard.is_empty() { format!("{}\n", t.write) } else { format!("{}: {}\n", t.write, t.heard.join(", ")) }).collect();
    let (d, new) = (crate::config::dir(), crate::config::dir().join("words.new"));
    std::fs::create_dir_all(d).and_then(|_| std::fs::write(&new, t)).and_then(|_| std::fs::rename(&new, file())).map_err(|e| format!("The word list could not be saved: {e}"))
}
/// For the brain, which can guess the rest: "cooper netties cluster" is clear enough next to Kubernetes.
pub fn note() -> String {
    let l: Vec<String> = all().into_iter().take(100).map(|t| t.write).collect();
    if l.is_empty() {
        return String::new();
    }
    format!("Names and terms the user uses. Hearing may have spelled them wrongly, so read words that sound like one of them that way: {}.", l.join(", "))
}

/// Without the dots, commas and dashes that are left over at the start.
pub fn tidy(s: &str) -> String {
    swap(s.trim(), r"^[\s.,;:!?…-]+", "").to_string()
}
/// Whether a sentence sounds as if more is coming.
pub fn unfinished(s: &str) -> bool {
    // A dot or a question mark also stands where somebody only takes a breath: "list the?", "the current window has..."
    has(s, r"(?:\.{2,}|…)$|\b(?:the|an|my|your|and|or|but|because)[.?!]$")
        || has(s, r"\b(?:called|named|titled|saying)[.?!]?$") && !has(s, r"\b(?:what|how|who)\b")
        || has(s, r"(?:\b(?:and|or|but|so|to|the|a|an|my|your|in|on|of|for|with|from|like|that|if|because|then|is|are|was|i|you|it|can|could|please|want|also|um|uh)|,)$")
}
/// A short command that is complete as it stands, so there is no need to wait for more.
pub fn whole(s: &str) -> bool {
    has(s, r"^(?:(?:hey|ok|okay|ronin|please|now|just)[, ]+)*(?:scroll (?:up|down)(?: a (?:bit|little)| more)?|(?:a (?:bit|little) )?more|(?:open (?:a )?)?new tab|(?:next|previous) tab|go (?:back|forward)|reload|refresh|zoom (?:in|out)|stop|cancel|never ?mind|yes|no|yeah|nope|pause|resume|mute|unmute|play it|pause it|louder|quieter|go ahead|do it|hello|thanks?|thank you|(?:turn )?(?:the )?volume (?:up|down))[.!?]*$")
}
/// Puts misheard words right. Whole words only and in one pass, so what was put right is never changed again.
pub fn fix(s: &str, l: &[Term]) -> String {
    let mut to: Vec<(String, &str)> = vec![];
    let mut shapes: Vec<String> = vec![];
    for t in l {
        for h in &t.heard {
            to.push((crate::sound::key(h), &t.write));
            shapes.push(h.split_whitespace().map(safe).collect::<Vec<_>>().join(r"[\s-]+"));
        }
    }
    // "tail scale" and "anti-gravity": the same letters, only cut up. Short words turn up by chance, so they are left alone.
    for t in l.iter().filter(|t| !t.write.contains(' ')) {
        let k: Vec<char> = t.write.chars().filter(|c| c.is_alphanumeric()).collect();
        if k.len() >= 6 {
            to.push((crate::sound::key(&t.write), &t.write));
            shapes.push(k.iter().map(|c| safe(&c.to_string())).collect::<Vec<_>>().join(r"[\s-]?"));
        }
    }
    if shapes.is_empty() {
        return s.into();
    }
    shapes.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let p = format!(r"(?<![\p{{L}}\p{{N}}_@./-])(?:{})(?![\p{{L}}\p{{N}}_@/-]|\.[\p{{L}}\p{{N}}])", shapes.join("|"));
    let (mut out, mut at) = (String::new(), 0);
    for m in re(&p).find_iter(s).flatten() {
        let k = crate::sound::key(m.as_str());
        let Some(w) = to.iter().find(|x| x.0 == k).map(|x| x.1) else { continue };
        // The same word in small letters may be an ordinary one, such as "notion".
        if m.as_str().to_lowercase() == w.to_lowercase() {
            continue;
        }
        out += &s[at..m.start()];
        out += w;
        at = m.end();
    }
    out + &s[at..]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_that_are_misheard() {
        let l = parse("# mine\nKubernetes: cooper netties, cuber needs\nTailscale\nSlack: stop, sl\nZerodha: zero dhar\nkubernetes: QB nets\n");
        assert_eq!((l.len(), l[0].heard.len(), l[2].heard.len()), (4, 3, 0));
        for (s, want) in [
            ("open cooper netties dashboard", "open kubernetes dashboard"),
            ("is tail scale on? Tail-Scale is", "is Tailscale on? Tailscale is"),
            ("the invoice from zero dhar.", "the invoice from Zerodha."),
            ("write to me@zero dhar.com or a/tail scale", "write to me@zero dhar.com or a/tail scale"),
            ("tailscale and stop", "tailscale and stop"),
            ("supercooper netties", "supercooper netties"),
        ] {
            assert_eq!(fix(s, &l), want);
        }
        assert_eq!(fix("nothing", &[]), "nothing");
    }
    #[test]
    fn where_a_sentence_ends() {
        for s in ["open my mail and", "list the?", "the window has...", "make a folder called", "I want to"] {
            assert!(unfinished(s), "{s}");
        }
        for s in ["Open my mail.", "what is it called?", "scroll down", "Turn it off."] {
            assert!(!unfinished(s), "{s}");
        }
        assert!(whole("okay, scroll down a bit.") && whole("Stop!") && !whole("stop the music in the kitchen"));
        assert_eq!(tidy("… , so open it."), "so open it.");
        assert!(steers(" Stop") && !steers("tab"));
    }
}
