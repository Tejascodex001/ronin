//! What is known about the job in hand: your words, what he read, and what you agreed to.
use std::collections::HashSet;

const KEEP: usize = 50_000;
#[derive(Default, Clone)]
pub struct Talk {
    /// Your last message.
    pub asked: String,
    /// All you said in this talk, in small letters and with "/" in paths.
    pub wish: String,
    /// What strangers' text he read, the same way.
    pub outside: String,
    /// What stood on the screen, the same way.
    pub on_screen: String,
    pub saw_outside: bool,
    /// He saw something of yours: a file, a window, the clipboard.
    pub saw_private: bool,
    /// Files, places and commands you said yes to.
    pub okayed: HashSet<String>,
    /// Sites he has open already.
    pub been: HashSet<String>,
}
impl Talk {
    pub fn say(&mut self, t: &str) {
        self.asked = t.to_string();
        let line = format!("\n{}", crate::paths::slashed(t));
        // A request that is no quick one comes by twice, and is kept once.
        if self.wish.ends_with(&line) {
            return;
        }
        self.wish.push_str(&line);
        // In a talk without end the oldest words go. What he no longer knows you said, he asks about.
        if self.wish.len() > 2 * KEEP {
            // Cut between messages: half a word could name another site ("notevil.com" -> "evil.com").
            self.wish = crate::text::last(&self.wish, KEEP).split_once('\n').map_or(String::new(), |x| format!("\n{}", x.1));
        }
    }
    pub fn been(&self, host: &str) -> bool {
        let h = host.trim_start_matches("www.");
        self.been.iter().any(|b| b.trim_start_matches("www.") == h)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_request_is_kept_once() {
        let mut t = Talk::default();
        for s in ["open x.com", "open x.com", "now y.com", "now y.com", "open x.com"] {
            t.say(s);
        }
        assert_eq!(t.wish, "\nopen x.com\nnow y.com\nopen x.com");
        // The end of another message is no repeat.
        t.say("x.com");
        assert!(t.wish.ends_with("\nopen x.com\nx.com"));
    }
    #[test]
    fn long_talks_forget_whole_messages() {
        for pad in 0..12 {
            let mut t = Talk::default();
            t.say(&"x".repeat(pad));
            for i in 0..12_000 {
                t.say(["notevil.com", "notevil.com "][i % 2]);
                assert!(t.wish.len() <= 2 * KEEP);
            }
            assert!(t.wish.len() > KEEP - 20 && t.wish.starts_with('\n'));
            assert!(t.wish[1..].split('\n').all(|l| l.trim_end() == "notevil.com" || l.chars().all(|c| c == 'x')));
            t.say(&"y".repeat(3 * KEEP));
            assert_eq!(t.wish, "");
        }
    }
}
