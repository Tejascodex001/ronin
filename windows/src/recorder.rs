//! Records the whole screen, until you say stop. The same words and rules as on the Mac.
use crate::{config, paths, pc, plan, text::{has, Args}, tools::Hands};
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicBool, Ordering::SeqCst}, Mutex};

pub enum State {
    Started,
    Busy,
    Off,
    /// Where it is, and how many seconds it took.
    Saved(PathBuf, u64),
    /// It had ended by itself.
    Over(PathBuf),
}
/// He records right now, so "pause it" can't mean the music.
pub static ON: AtomicBool = AtomicBool::new(false);
/// The last recording he ended, for "open that video".
static LAST: Mutex<Option<PathBuf>> = Mutex::new(None);
/// What a brain is told about an answer he gave without one.
pub fn noted(did: &str) -> String {
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    last.as_ref().filter(|_| did.starts_with("Stopped.")).map_or(did.into(), |p| format!("{did} The file: {}", p.display()))
}
/// "Start recording my screen", "stop the video recording": true to begin, false to end, nothing for anything else.
pub fn meant(t: &str) -> Option<bool> {
    let what = r"(?:the |a |my |this |that |new )*(?:(?:screen|video|display)[ -]?)*record(?:ing|er)?(?: (?:of )?(?:a |the |my |this )*(?:screen|video|display))?";
    if has(t, &format!("^(?:start|begin) {what}$")) || has(t, "^record (?:the |my |this )?(?:whole |entire )?(?:screen|display)$") {
        return Some(true);
    }
    has(t, &format!("^(?:stop|end|finish) {what}$")).then_some(false)
}
/// Where your own recordings go: the folder of the Snipping Tool when it is there.
fn folder() -> PathBuf {
    let own = paths::known("Videos").join("Screen Recordings");
    config::trial().unwrap_or_else(|| if own.is_dir() { own } else { paths::known("Desktop") })
}
fn file(dir: &Path) -> PathBuf {
    let now = pc::unix();
    let t = now + pc::zone(now);
    let (y, m, d) = plan::date(t / 86400);
    dir.join(format!("Screen Recording {y}-{m:02}-{d:02} at {:02}.{:02}.{:02}.mp4", t / 3600 % 24, t / 60 % 60, t % 60))
}
pub fn work(h: &mut Hands, a: &Args) -> String {
    run(h, a.text("action").to_lowercase().starts_with("sta"), a.yes("sound"))
}
pub fn run(h: &mut Hands, start: bool, sound: bool) -> String {
    h.front.step(if start { "Recording the screen" } else { "Ending the recording" });
    let path = file(&folder());
    let place = |p: &Path| p.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
    let state = h.shell.record(start.then_some((&path, sound)));
    ON.store(matches!(state, Ok(State::Started | State::Busy)), SeqCst);
    match state {
        Err(e) => e,
        Ok(State::Off) => "Nothing is being recorded right now. A recording you began in another program has to be ended there.".into(),
        Ok(State::Busy) => "I'm already recording the screen.".into(),
        Ok(State::Started) => format!("Recording the whole screen{}. Say \"stop the recording\" when you're done.", if sound { " with the microphone" } else { ", without sound" }),
        Ok(State::Over(p)) => format!("The recording had ended already. It's in {}.", place(&p)),
        Ok(State::Saved(p, n)) => {
            h.front.thing(&p);
            let time = if n < 60 { format!("{n} seconds") } else { format!("{} minutes {} seconds", n / 60, n % 60) };
            let said = format!("Stopped. {time} are saved in {}.", place(&p));
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(p);
            said
        }
    }
}
#[cfg(test)]
mod tests {
    use crate::{quick, reader::tests::hands, text::Args, tools};
    use serde_json::json;
    #[test]
    fn only_a_clear_request_records() {
        let (mut h, _q) = hands(false);
        for t in ["stop", "don't record my screen", "start recording my screen?", "record my screen if it opens", "record a song", "stop recording and erase it"] {
            assert_eq!(quick::act(&mut h, t), None, "{t}");
        }
        assert!(quick::act(&mut h, "stop recording").unwrap().starts_with("Nothing is being recorded"));
        for t in ["record my screen", "Start recording my display", "begin a screen recording"] {
            assert!(quick::act(&mut h, t).unwrap().contains("without sound"), "{t}");
            assert_eq!(quick::act(&mut h, "pause this video"), None);
            assert!(quick::act(&mut h, "record the entire screen").unwrap().contains("already"));
            assert!(quick::act(&mut h, "stop the video recording").unwrap().starts_with("Stopped. 2 seconds are saved in "));
        }
        assert!(super::noted("Stopped. 2 seconds are saved in Desktop.").ends_with(".mp4"));
        // The user asked a brain for it: nobody is asked again, as on the Mac.
        assert!(tools::call(&mut h, "record_screen", &Args(json!({"action":"start","sound":true}))).contains("with the microphone"));
        assert!(tools::call(&mut h, "record_screen", &Args(json!({"action":"stop"}))).starts_with("Stopped."));
    }
}
