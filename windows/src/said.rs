//! What a sentence you said aloud is for: a request, an answer to a question, a word to be quiet, or nothing at all.
use crate::{everyday, sound, terms};
use crate::text::{has, swap};

/// What goes on while you talk.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// What he says aloud right now, or said a moment ago, and how many seconds ago he ended.
    pub his: String,
    pub ended: f32,
    /// He works on something.
    pub working: bool,
    /// He waits for a Yes or No; `true`: about something serious.
    pub question: Option<bool>,
    /// What he lets you pick from.
    pub options: Vec<String>,
    /// The microphone stays on, so others may be heard too.
    pub open: bool,
    /// A browser is in front, so "new time" is a new tab.
    pub browser: bool,
    /// The names in the window in front, and the programs on this PC.
    pub there: Vec<String>,
    pub apps: Vec<String>,
    pub terms: Vec<terms::Term>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Nothing,
    Stop,
    Reply(bool),
    /// The one with this number out of his list, from 1. 0: none of them.
    Pick(usize),
    /// Only to be shown.
    Tell(&'static str),
    Ask(String),
}
/// "Stop", also as "okay, can you stop". Alone it is now and then heard as "stock".
pub fn halts(t: &str) -> bool {
    has(t, r"^(?:(?:no|hey|ronin|ok|okay|please|just|can|could|you|now)[,. ]+)*(?:stop|wait|hold on|cancel|be quiet|quiet|enough)\b(?:[,. ]+(?:it|that|this|now|please|there|talking|a (?:second|moment|minute)))*[.!? ]*$|^stock[.!? ]*$")
}
/// "Keep listening" and "stop listening": the microphone stays on, or goes off.
pub fn live(t: &str) -> Option<bool> {
    let t = t.trim();
    const NICE: &str = r"^(?:(?:hey|ok|okay|ronin|please|now|just|can you|you can)[,. ]+)*";
    if has(t, &format!(r"{NICE}(?:keep listening|listen to me|start listening|go hands[- ]?free|hands[- ]?free(?: on)?)(?: now| please| to me)*[.!? ]*$")) {
        return Some(true);
    }
    has(t, &format!(r"{NICE}(?:stop listening|don'?t listen|hands[- ]?free off|(?:turn|switch) (?:off )?(?:the |your )?(?:mic|microphone)(?: off)?)(?: now| please| to me| any ?more)*[.!? ]*$")).then_some(false)
}
/// "Hello?", "can you hear me?"
fn calls(t: &str) -> bool {
    has(t, r"^(?:(?:hey|hi|hello|ok|okay|so|ronin|yo)[,.!? ]*)*(?:(?:can |do |did |are )?you (?:hear|hearing|listening to|there)(?: (?:me|now))?(?: now)?|(?:am i|i'?m|i am) (?:audible|loud and clear)|are you (?:there|listening|awake))[.!? ]*$")
}
fn yes(t: &str) -> Option<bool> {
    if has(t, r"^(?:(?:yes|yeah|yep|sure|ok|okay|do it|go ahead|please|ronin)[,. ]*)+[!.]*$") {
        return Some(true);
    }
    has(t, r"^(?:(?:no|nope|don'?t|do not|cancel|stop|please|ronin|do it|send it)[,. ]*)+[!.]*$").then_some(false)
}
/// Which of these you said: by its name, a part of it, its number, or what sounds nearly like it.
pub fn pick(said: &str, all: &[String]) -> Option<usize> {
    let t = swap(said.trim(), r"[.!?]+$", "");
    if has(&t, r"^(?:(?:no|nope|none|neither|nothing|cancel|never ?mind|don'?t|of|them|these|please|thanks|thank you)[,. ]*)+$") {
        return Some(0);
    }
    let t = swap(&t, r"^(?:(?:please|use|pick|choose|open|take|i mean|the|option|number)[, ]+)+|(?: (?:one|please))+$", "");
    let (k, names) = (sound::key(&t), all.iter().map(|n| sound::key(n)).collect::<Vec<_>>());
    if let Some(i) = names.iter().position(|n| *n == k) {
        return Some(i + 1);
    }
    const NUMBERS: [&[&str]; 10] = [&["one", "first"], &["two", "to", "too", "second"], &["three", "third"], &["four", "for", "fourth"], &["five", "fifth"], &["six", "sixth"], &["seven", "seventh"], &["eight", "eighth"], &["nine", "ninth"], &["ten", "tenth"]];
    let n = k.parse().ok().or_else(|| NUMBERS.iter().position(|w| w.contains(&&k[..])).map(|i| i + 1)).or_else(|| (k == "last").then_some(all.len()));
    if let Some(n) = n.filter(|n| (1..=all.len()).contains(n)) {
        return Some(n);
    }
    if k.chars().count() < 3 {
        return None;
    }
    // A part of a name counts only when it fits a single one.
    let part = |f: &dyn Fn(&String) -> bool| { let l: Vec<usize> = (0..names.len()).filter(|i| f(&names[*i])).collect(); (l.len() == 1).then(|| l[0] + 1) };
    if names.iter().filter(|n| n.contains(&k)).count() > 1 && names.iter().filter(|n| n.starts_with(&k)).count() != 1 {
        return None;
    }
    part(&|n| n.starts_with(&k)).or_else(|| part(&|n| n.contains(&k))).or_else(|| part(&|n| n.len() > 3 && k.contains(n.as_str()))).or_else(|| {
        let mut l: Vec<(f64, usize)> = all.iter().enumerate().map(|(i, n)| (sound::gap(n, &t), i + 1)).collect();
        l.sort_by(|a, b| a.0.total_cmp(&b.0));
        (l[0].0 < 0.25 && l.get(1).is_none_or(|x| x.0 > l[0].0 + 0.1)).then(|| l[0].1)
    })
}
/// His own voice out of the speakers. The end of what he said may come a while after it, as one long sentence.
fn echo(t: &str, s: &Scene) -> bool {
    !s.his.is_empty() && s.ended < if t.split_whitespace().count() > 5 { 12.0 } else { 1.5 } && sound::within(t, &s.his)
}
/// Words you spoke into his: he is to be quiet at once, before your sentence is over.
pub fn cuts_in(part: &str, s: &Scene) -> bool {
    if s.his.is_empty() || s.ended > 0.0 {
        return false;
    }
    let mine: Vec<String> = crate::text::words(&s.his);
    let new = crate::text::words(part).into_iter().filter(|w| !mine.contains(w));
    let new: Vec<String> = new.collect();
    new.iter().any(|w| ["stop", "wait", "quiet", "enough"].contains(&w.as_str())) || !sound::within(part, &s.his) && new.len() >= 2
}
/// Puts right what was misheard: your own words, a command with one wrong word, a name that is there.
fn clear(t: &str, s: &Scene) -> String {
    let t = terms::fix(t, &s.terms);
    let bare = t.trim_end_matches(['.', '!', '?', ' ']).to_lowercase();
    let known = |c: &str| everyday::roll(c, None).is_some() || everyday::level(c).is_some() || s.browser && everyday::browser_key(c).is_some();
    sound::command(&bare, known).unwrap_or_else(|| sound::point(&t, &s.there, &s.apps))
}
pub fn meant(raw: &str, s: &Scene) -> Do {
    let raw = terms::tidy(raw);
    if !raw.chars().any(|c| c.is_alphanumeric()) {
        return Do::Nothing;
    }
    let mut t = raw.clone();
    if s.open {
        // You began while he still talked: the end of the sentence is yours.
        let yours = if s.his.is_empty() || s.ended > 12.0 { None } else { sound::after(&raw, &s.his) };
        match yours {
            Some(y) => t = y,
            None if echo(&raw, s) => return Do::Nothing,
            None => {}
        }
        if has(&t, r"^(?:(?:h+m+|u[hm]+|a+h+|o+h+|e+r+m*)[,.!? ]*)+$") {
            return Do::Nothing;
        }
    }
    if !s.options.is_empty() {
        match pick(&t, &s.options) {
            Some(n) => return Do::Pick(n),
            None if halts(&t) => return Do::Stop,
            None if t.split_whitespace().count() < 6 => return Do::Tell("I don't see that one in the list."),
            None => {}
        }
    } else if let Some(serious) = s.question {
        match yes(&t) {
            // Somebody else in the room, or the TV, could have said it.
            Some(true) if serious && s.open => return Do::Tell("This one is serious. Click Yes, or hold the key and say yes."),
            Some(y) => return Do::Reply(y),
            None if t.split_whitespace().count() < 3 => return Do::Tell("Say yes or no."),
            None => {}
        }
    }
    if halts(&t) && (s.working || s.open || !s.his.is_empty()) {
        return Do::Stop;
    }
    if calls(&t) {
        return Do::Tell(if s.working { "Yes, I hear you. I'm still on it." } else { "Yes, I hear you." });
    }
    // One small word left over from a breath or from the room is no request, and must not go along with what he is doing.
    if s.open && has(&t, r"^(?:i|a|an|it|is|to|the|and|or|so|but|of|in|on|at|for|with|you|he|she|we|they|my|that|this|if|as|be|was)[,.!? ]*$") {
        return Do::Nothing;
    }
    if s.working && has(&t, r"^(?:(?:h+m+|u[hm]+|ah|oh|ok|okay|yeah|yes|yep|right|so|and|in|to|the|or|no|well|like|good|nice|great|cool|thanks|thank you)[,.!? ]*){1,3}$") {
        return Do::Nothing;
    }
    Do::Ask(clear(&t, s))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(s: &str) -> Do {
        Do::Ask(s.into())
    }
    #[test]
    fn one_of_a_list() {
        let l: Vec<String> = ["Visual Studio 2022", "Visual Studio Code", "Obsidian"].map(String::from).into();
        for (t, want) in [("Visual Studio Code.", Some(2)), ("the second one", Some(2)), ("To.", Some(2)), ("Number three", Some(3)), ("code", Some(2)), ("visual studio", None), ("Obsidian please", Some(3)), ("obsidien", Some(3)), ("None of them.", Some(0)), ("the last one", Some(3)), ("seven", None), ("make it blue", None)] {
            assert_eq!(pick(t, &l), want, "{t}");
        }
        let s = Scene { open: true, working: true, question: Some(false), options: l, ..Default::default() };
        assert_eq!((meant("The first one.", &s), meant("stop", &s), meant("Zebra.", &s)), (Do::Pick(1), Do::Stop, Do::Tell("I don't see that one in the list.")));
    }
    #[test]
    fn what_you_said_is_for() {
        let open = Scene { open: true, ..Default::default() };
        let busy = Scene { working: true, ..open.clone() };
        for (t, s, want) in [
            ("Open Notepad.", &open, ask("Open Notepad.")),
            ("...", &open, Do::Nothing),
            ("hmm.", &open, Do::Nothing),
            ("And.", &open, Do::Nothing),
            ("Okay.", &busy, Do::Nothing),
            ("Okay, can you stop please.", &busy, Do::Stop),
            ("Stock.", &busy, Do::Stop),
            ("Stop the music", &busy, ask("Stop the music")),
            ("make it blue instead", &busy, ask("make it blue instead")),
            ("Can you hear me?", &open, Do::Tell("Yes, I hear you.")),
        ] {
            assert_eq!(meant(t, s), want, "{t}");
        }
    }
    #[test]
    fn listening_or_not() {
        for (t, want) in [("Okay, keep listening.", Some(true)), ("stop listening now", Some(false)), ("switch off the microphone", Some(false)), ("stop", None), ("listen to me sing", None), ("turn off the light", None)] {
            assert_eq!(live(t), want, "{t}");
        }
    }
    #[test]
    fn yes_and_no() {
        let q = |serious, open| Scene { question: Some(serious), open, working: true, ..Default::default() };
        assert_eq!(meant("Yes, go ahead.", &q(false, true)), Do::Reply(true));
        assert_eq!(meant("yes", &q(true, false)), Do::Reply(true));
        // The TV must not pay for anything.
        assert!(matches!(meant("yes", &q(true, true)), Do::Tell(_)));
        assert_eq!(meant("No, don't.", &q(true, true)), Do::Reply(false));
        assert!(matches!(meant("the green", &q(false, true)), Do::Tell(_)));
        assert_eq!(meant("use the green one", &q(false, true)), ask("use the green one"));
    }
    #[test]
    fn his_voice_and_yours() {
        let mut s = Scene { his: "I found three files in your downloads and opened the newest one.".into(), open: true, ..Default::default() };
        assert_eq!(meant("I found three files in your downloads", &s), Do::Nothing);
        assert_eq!(meant("opened the newest one now close it please", &s), ask("now close it please"));
        assert!(cuts_in("three files wait", &s) && cuts_in("close it please", &s) && !cuts_in("in your downloads", &s) && !cuts_in("", &s));
        s.ended = 5.0;
        assert!(!cuts_in("close it please", &s));
        // The same words later are yours.
        assert_eq!(meant("the newest one", &s), ask("the newest one"));
    }
    #[test]
    fn misheard() {
        let s = Scene { browser: true, there: vec!["Design sync".into()], apps: vec!["Spotify".into()], terms: vec![terms::Term { write: "Zerodha".into(), heard: vec!["zero dhar".into()] }], ..Default::default() };
        for (a, b) in [("New time.", "new tab"), ("Scroll town.", "scroll down"), ("Find the invoice from zero dhar.", "Find the invoice from Zerodha."), ("Click on design sink.", "Click on Design sync."), ("What time is it?", "What time is it?")] {
            assert_eq!(meant(a, &s), ask(b));
        }
        assert_eq!(meant("New time.", &Scene::default()), ask("New time."));
    }
}
