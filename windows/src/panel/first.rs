//! What someone sees who has no brain for Ronin yet: who should think, and the shortest way there.
use super::settings::{COMPANIES, PRESETS};
use super::*;
use crate::{brain, config, local, login};

/// The numbers of the two questions the panel asks by itself. The engine counts from 1 and never gets here.
const WHO: u64 = u64::MAX;
const COMPANY: u64 = u64::MAX - 1;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    /// A preset, with its button pressed too.
    Preset(usize),
    Near,
    Key,
}
/// The ways there are, the easiest first. `free` is how big the download is, and `Err` when it can't run here.
fn ways(free: &Res<String>, have: bool) -> Vec<(Way, &'static str, String)> {
    let mut l = vec![
        (Way::Preset(1), "My Claude plan", "sign in on their page".to_string()),
        (Way::Preset(2), "My ChatGPT plan", "sign in on their page".into()),
    ];
    if let Ok(size) = free {
        l.push((Way::Preset(0), "A free one on this PC", if have { "private, already here".into() } else { format!("private, {size} to download") }));
    }
    l.push((Way::Key, "A key from an AI company", "OpenAI, Gemini, Anthropic and others".into()));
    l.push((Way::Near, "A model I run myself", "Ollama, LM Studio and the like".into()));
    l
}
fn here() -> Vec<(Way, &'static str, String)> {
    ways(&local::offer(), local::installed())
}
impl Question {
    /// Asked by the panel itself, so the engine knows nothing of it.
    pub(super) fn own(&self) -> bool {
        self.id >= COMPANY
    }
}
impl Panel {
    /// The first time Ronin is opened. Whoever said "Later" once is not asked again until something needs a brain.
    pub(super) fn greet(&mut self) {
        if self.config.minds.is_empty() && self.question.is_none() && self.settings.is_none() && !DEMO.load(Ordering::Relaxed) && !config::dir().join("config.json").exists() {
            self.who("Who should do the thinking for Ronin?\n\nOpening apps, timers, the volume and more work without. For everything else he needs a brain.")
        }
    }
    /// True when this answer only says that there is no brain. Then the question for one stands in its place.
    pub(super) fn lacks(&mut self, answer: &str) -> bool {
        let none = answer.trim() == brain::NONE && self.config.minds.is_empty() && self.settings.is_none();
        if none {
            self.who("That needs a brain, and Ronin has none yet.\n\nWho should do the thinking?")
        }
        none
    }
    fn who(&mut self, body: &str) {
        self.list(WHO, body, here().into_iter().map(|w| (w.1.to_string(), w.2)).collect())
    }
    fn list(&mut self, id: u64, body: &str, options: Vec<(String, String)>) {
        self.offer(&options);
        self.question = Some(Question { id, body: body.into(), serious: false, options, since: Instant::now() });
        self.layout();
        self.draw();
    }
    /// What was picked in one of the two lists. 0 is "Later".
    pub(super) fn picked(&mut self, id: u64, n: usize) -> Res<()> {
        let Some(n) = n.checked_sub(1) else {
            self.answer = "That is fine. Try “volume 30”, “open Downloads” or “set a timer for five minutes”.\n\nA brain can be added in Settings at any time.".into();
            if !DEMO.load(Ordering::Relaxed) && !config::dir().join("config.json").exists() {
                self.config.save().map_err(|_| "Cannot save settings.")?;
            }
            return Ok(());
        };
        if id == COMPANY {
            self.edit()?;
            return self.key_for(COMPANIES.start + n);
        }
        match here().get(n).map(|w| w.0) {
            Some(Way::Key) => self.list(COMPANY, "Whose key do you have?", PRESETS[COMPANIES].iter().map(|p| (p.0.to_string(), String::new())).collect()),
            Some(Way::Near) => {
                self.edit()?;
                self.look()?
            }
            Some(Way::Preset(p)) => {
                self.edit()?;
                self.first = self.start(p)?
            }
            None => {}
        }
        Ok(())
    }
    /// The brain picked on the first page is signed in or downloaded: it is kept, with nothing more to press.
    pub(super) fn arrived(&mut self) -> Res<()> {
        let Some(m) = self.first.take() else { return Ok(()) };
        if self.settings.is_some() {
            self.keep()?
        } else if !self.config.minds.iter().any(|x| x.name == m.name) {
            // Settings were closed while it was coming.
            self.config = Config::load();
            self.config.minds.push(m.clone());
            self.config.save().map_err(|_| "Cannot save settings.")?;
            self.send(Order::Reload);
        }
        self.step = "Ronin".into();
        self.answer = format!("**Ready.** {} does the thinking from now on.\n\nTry one of these:\n\n- What did I work on this week?\n- Find the newest PDF in Downloads and tell me what it says\n- Remind me at 5 to call the bank", if login::who(&m).is_some() || local::ours(&m) { m.name.as_str() } else { "It" });
        self.layout();
        self.draw();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_ways_to_a_brain() {
        let l = ways(&Ok("2.6 GB".into()), false);
        assert_eq!(l.len(), 5);
        assert_eq!((l[2].0, l[2].2.as_str()), (Way::Preset(0), "private, 2.6 GB to download"));
        assert!(ways(&Ok("0.0 GB".into()), true)[2].2.contains("already here"));
        assert!(ways(&Err("Too small.".into()), false).iter().all(|w| w.0 != Way::Preset(0)));
        assert_eq!(PRESETS[1].2, "claude");
        assert_eq!(PRESETS[2].2, "chatgpt");
        assert!(PRESETS[COMPANIES].iter().all(|p| p.1.starts_with("https://")));
    }
}
