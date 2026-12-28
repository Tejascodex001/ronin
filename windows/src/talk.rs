//! What is known about the job in hand: your words, what he read, and what you agreed to.
use std::collections::HashSet;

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
        self.wish = format!("{}\n{}", self.wish, crate::paths::slashed(t));
    }
    pub fn been(&self, host: &str) -> bool {
        let h = host.trim_start_matches("www.");
        self.been.iter().any(|b| b.trim_start_matches("www.") == h)
    }
}
