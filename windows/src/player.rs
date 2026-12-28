//! The YouTube video in your browser: a time to go to, its speed and its subtitles, by the player's own buttons. What he says is read back from the player.
use crate::desk::{Item, Press, Win};
use crate::everyday::browser;
use crate::screen;
use crate::text::{groups, has, swap, Args};
use crate::tools::Hands;
use std::time::Duration;

pub const TUBE: &str = "(On a YouTube video: a time to go to, speed and subtitles with video_player, which is sure and quick. Quality: click Settings in the player, then Quality, then the value. Comments load only when you go there: scroll {\"to\":\"Comments\"}, and back to the video with {\"to\":\"top\"}.)";

/// "2:00", "1:05:30", "90", "90s", "2 minutes": seconds.
fn seconds(s: &str) -> Option<i64> {
    let mut t = s.trim().to_lowercase();
    for (w, n) in [("half a minute", "30 seconds"), ("a minute and a half", "90 seconds"), ("a couple of", "2"), ("a few", "5")] {
        t = t.replace(w, n);
    }
    for (i, w) in ["an?|one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].iter().enumerate() {
        t = swap(&t, &format!(r"\b(?:{w})\b"), &(i + 1).to_string());
    }
    for (w, n) in [("fifteen", "15"), ("twenty", "20"), ("thirty", "30"), ("forty", "40"), ("sixty", "60"), ("ninety", "90")] {
        t = swap(&t, &format!(r"\b{w}\b"), n);
    }
    if has(&t, r"^\d+(?::\d{1,2}){1,2}$") {
        return t.split(':').try_fold(0i64, |a, p| Some(a.checked_mul(60)? + p.parse::<i64>().ok()?));
    }
    if let Ok(n) = t.parse::<f64>() {
        return Some(n as i64);
    }
    let g = groups(&t, r"^(?:(\d+) ?h(?:ours?|rs?)?)?[ ,]*(?:(\d+) ?m(?:in(?:ute)?s?)?)?[ ,]*(?:and )?(?:(\d+) ?s(?:ec(?:ond)?s?)?)?$")?;
    let n = |i: usize| g[i].parse::<i64>().unwrap_or(0);
    (!format!("{}{}{}", g[1], g[2], g[3]).is_empty()).then(|| n(1) * 3600 + n(2) * 60 + n(3))
}
/// The time in "skip to 2 minutes into this video" is "120", in "go back ten seconds" it is "-10". A bare number could be anything.
pub fn moment(said: &str) -> Option<String> {
    let t = swap(&said.to_lowercase(), "[.!?]+$", "");
    let t = swap(&t, "^(?:please|can you|could you) | please$", "");
    let t = swap(&t, " (?:in|into|of|on|from) (?:the|this|that) (?:video|clip|film)$|^(?:in|on) (?:the|this|that) video,? ", "");
    let sign = |back: &str| if back.is_empty() { "+" } else { "-" };
    let (way, time) = if let Some(g) = groups(&t, r"^(?:skip|jump|go|seek)(?: (?:the|this|that) video)?(?: ahead| forward| back)? to (?:the )?(.+?)(?: mark)?$") {
        ("", g[1].clone())
    } else if let Some(g) = groups(&t, r"^(?:skip|jump|go) (?:(?:ahead|forward|forwards)|(back|backwards?)) (?:by )?(.+)$") {
        (sign(&g[1]), g[2].clone())
    } else if let Some(g) = groups(&t, r"^(?:skip|jump|go) (?:by )?(.+?) (?:(?:ahead|forward|forwards)|(back|backwards?))$") {
        (sign(&g[2]), g[1].clone())
    } else if let Some(g) = groups(&t, r"^(?:(rewind)|fast[ -]?forward|skip)(?: by)? (.+)$") {
        (sign(&g[1]), g[2].clone())
    } else {
        return None;
    };
    if !has(&time, r":|\b(?:h|m|s|sec|secs|seconds?|min|mins|minutes?|hours?)\b") {
        return None;
    }
    seconds(&time).filter(|n| *n > 0 || way.is_empty()).map(|n| format!("{way}{n}"))
}
fn told(n: i64) -> String {
    if n >= 3600 { format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60) } else { format!("{}:{:02}", n / 60, n % 60) }
}
/// The line under the video says "2 minutes 5 seconds of 6 minutes 10 seconds", in a video with chapters with a name beside it.
fn clock(l: &[Item]) -> Option<(i64, i64)> {
    let i = l.iter().find(|i| i.kind == "slider" && i.name.to_lowercase().contains("seek"))?;
    const T: &str = r"((?:\d+ hours? ?)?(?:\d+ minutes? ?)?(?:\d+ seconds?)?)";
    let g = groups(&i.value.to_lowercase(), &format!(r"(?:^|\W){T} ?of {T}"))?;
    Some((seconds(g[1].trim())?, seconds(g[2].trim()).filter(|e| *e > 0)?))
}
/// The player's own Settings. The page has one more, above the video.
fn gear(l: &[Item]) -> Option<u32> {
    let from = l.iter().position(|i| i.kind == "slider" && i.name.to_lowercase().contains("seek"))?;
    l[from..].iter().find(|i| ["button", "menu"].contains(&&i.kind[..]) && i.name == "Settings").map(|i| i.id)
}
struct Player<'a> {
    h: &'a mut Hands,
    id: u64,
}
enum Face {
    Shut,
    /// The line "Playback speed 1.5".
    Menu(u32, Option<f64>),
    /// The panel behind it with "1.50x", the usual speeds and a plus and a minus.
    Panel(f64),
}
fn face(l: &[Item]) -> Face {
    for i in l {
        if ["menu", "item", "button"].contains(&&i.kind[..]) && i.name.starts_with("Playback speed") {
            let t = i.name[14..].trim();
            return Face::Menu(i.id, if t.starts_with("Normal") { Some(1.0) } else { t.parse().ok() });
        }
        if i.kind == "text" {
            if let Some(n) = groups(if i.value.is_empty() { &i.name } else { &i.value }, r"^(\d(?:\.\d+)?) ?[x×]$").and_then(|g| g[1].parse().ok()) {
                return Face::Panel(n);
            }
        }
    }
    Face::Shut
}
/// The number a speed's button begins with.
fn number(i: &Item) -> Option<f64> {
    let t = if i.name.is_empty() { &i.value } else { &i.name };
    t.split([' ', 'x', '×']).next()?.parse().ok()
}
const STOPPED: &str = "Stopped by the user.";
impl Player<'_> {
    fn look(&mut self) -> Vec<Item> {
        let id = self.id;
        self.h.desk().and_then(|d| d.look(id)).map_or(vec![], |l| l.items)
    }
    fn hit(&mut self, i: u32) {
        let id = self.id;
        let _ = self.h.desk().and_then(|d| d.press(id, i, Press::Once));
    }
    fn gear(&mut self) {
        if let Some(i) = gear(&self.look()) {
            self.hit(i)
        }
    }
    fn nap(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { ms }))
    }
    fn halted(&self) -> bool {
        self.h.stop.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn seek(&mut self, to: &str) -> String {
        const NONE: &str = "The tab in front is no YouTube video that I can move. Click on the line under the video instead.";
        let now = clock(&self.look());
        let sign = if to.starts_with('+') { 1 } else if to.starts_with('-') { -1 } else { 0 };
        let Some(n) = seconds(to.trim_start_matches(['+', '-'])) else { return format!("\"{to}\" is no time. Say it as 2:00.") };
        if sign != 0 && now.is_none() {
            return "I could not read where the video is now. Move the mouse over the player and look, or give a time from the start.".into();
        }
        let goal = if sign == 0 { n } else { now.unwrap().0 + sign * n }.max(0);
        if let Some((_, e)) = now.filter(|c| goal >= c.1) {
            return format!("Nothing was changed: the video is only {} long.", told(e));
        }
        self.h.front.step(&format!("Going to {}", told(goal)));
        // The same tab: another copy of the video would play over this one.
        if self.go(goal).is_err() {
            return NONE.into();
        }
        for _ in 0..40 {
            self.nap(200);
            if self.halted() {
                return STOPPED.into();
            }
            if let Some(c) = clock(&self.look()).filter(|c| c.0 >= goal - 1 && c.0 <= goal + 12) {
                return format!("The player is at {} of {}.", told(c.0), told(c.1));
            }
        }
        match clock(&self.look()) {
            Some(c) => format!("The player shows {}, not {}. There may be an advertisement first. Look before you say it is done.", told(c.0), told(goal)),
            None => format!("The video is loading at {}, but I could not read its clock. There may be an advertisement first. Look before you say it is done.", told(goal)),
        }
    }
    /// The page's address with this time in it. No script may do it on Windows, so it goes in at the top like you would.
    fn go(&mut self, goal: i64) -> Result<(), String> {
        let id = self.id;
        let mut u = url::Url::parse(&self.h.desk()?.page(id)?.url).map_err(|e| e.to_string())?;
        if u.path() != "/watch" || !u.host_str().is_some_and(|h| h.ends_with("youtube.com")) {
            return Err("No video.".into());
        }
        let keep: Vec<(String, String)> = u.query_pairs().filter(|q| !["t", "start"].contains(&&q.0[..])).map(|q| (q.0.into(), q.1.into())).collect();
        u.query_pairs_mut().clear().extend_pairs(keep).append_pair("t", &format!("{goal}s"));
        screen::calm(self.h)?;
        self.h.desk()?.keys(id, "ctrl+l")?;
        self.nap(150);
        if !self.look().iter().any(|i| i.focused && i.writes && has(&i.name, "address|search")) {
            return Err("No address line.".into());
        }
        let d = self.h.desk()?;
        d.type_text(id, u.as_str())?;
        // What the browser adds by itself behind it is taken away.
        d.keys(id, "delete")?;
        d.keys(id, "enter")
    }
    fn speed(&mut self, v: f64) -> String {
        self.h.front.step(&format!("Setting the speed to {v}"));
        let (mut read, mut tried, mut opened) = (None, None, 0);
        for _ in 0..40 {
            if self.halted() {
                return STOPPED.into();
            }
            let l = self.look();
            match face(&l) {
                Face::Shut => {
                    read = None;
                    opened += 1;
                    if opened > 3 {
                        return "The player's menu did not open. Click Settings in the player and look.".into();
                    }
                    if let Some(i) = gear(&l) {
                        self.hit(i)
                    }
                    for _ in 0..6 {
                        self.nap(120);
                        if !matches!(face(&self.look()), Face::Shut) {
                            break;
                        }
                    }
                    continue;
                }
                Face::Menu(line, n) => {
                    read = n;
                    if n.is_none_or(|n| (n - v).abs() >= 0.02) {
                        self.hit(line);
                        self.nap(300);
                        continue;
                    }
                }
                Face::Panel(n) => {
                    read = Some(n);
                    if (n - v).abs() >= 0.02 {
                        let near = [1.0, 1.25, 1.5, 2.0].into_iter().min_by(|a: &f64, b: &f64| (a - v).abs().total_cmp(&(b - v).abs())).unwrap();
                        if tried != Some(near) && (near - v).abs() < (n - v).abs() {
                            tried = Some(near);
                            if let Some(i) = l.iter().find(|i| i.kind == "button" && number(i) == Some(near)) {
                                self.hit(i.id);
                                self.nap(250);
                                continue;
                            }
                        }
                        let way = if n < v { "increase playback" } else { "decrease playback" };
                        if let Some(i) = l.iter().find(|i| i.kind == "button" && i.name.to_lowercase().starts_with(way)) {
                            self.hit(i.id);
                            self.nap(90);
                            continue;
                        }
                    }
                }
            }
            break;
        }
        self.gear();
        match read {
            Some(n) if (n - v).abs() < 0.03 => format!("The player now shows {n} times speed."),
            Some(n) => format!("The player shows {n} times speed, not {v}. Tell the user."),
            None => "I could not read the speed back. Look before you say it is done.".into(),
        }
    }
    fn entries(&mut self) -> Vec<Item> {
        self.look().into_iter().filter(|i| ["menu", "radio", "item"].contains(&&i.kind[..])).collect()
    }
    fn open(&mut self) -> Vec<Item> {
        for _ in 0..3 {
            let l = self.entries();
            if main(&l) {
                return l;
            }
            self.gear();
            for _ in 0..6 {
                self.nap(120);
                if main(&self.entries()) {
                    self.nap(150);
                    return self.entries();
                }
            }
        }
        vec![]
    }
    /// By the menu, never by the CC button: that one says "unavailable" until it is pressed, also where there are fifty languages.
    fn subtitles(&mut self, said: &str) -> String {
        let want = said.trim().to_lowercase();
        let (off, any) = (["off", "false", "no"].contains(&&want[..]), ["on", "true", "yes"].contains(&&want[..]));
        self.h.front.step(&format!("Turning subtitles {}", if off { "off" } else { "on" }));
        let fits = |v: &str| if off { v == "Off" } else if any { v != "Off" } else { v.to_lowercase().starts_with(&want) };
        let mut l = self.open();
        // The line comes a moment after the video itself.
        for _ in 0..10 {
            if captions(&l).is_some() || !main(&l) {
                break;
            }
            self.nap(200);
            l = self.entries();
        }
        if l.is_empty() {
            return "The player's menu did not open, so the subtitles are as they were. Click Settings in the player and look.".into();
        }
        let Some((line, v)) = captions(&l) else {
            self.gear();
            return "This video has no subtitles: the player's menu has no line for them.".into();
        };
        let mut miss = String::new();
        if !fits(&v) {
            self.hit(line);
            let mut names = vec![];
            for _ in 0..10 {
                self.nap(120);
                names = self.entries();
                if names.iter().any(|i| i.name == "Off") && !main(&names) {
                    break;
                }
            }
            let langs: Vec<&Item> = names.iter().filter(|i| !["Off", "Auto-translate"].contains(&&i.name[..]) && !i.name.is_empty()).collect();
            let pick = if off { names.iter().find(|i| i.name == "Off") } else if any { langs.iter().find(|i| i.name.starts_with("English")).or(langs.first()).copied() } else { langs.iter().find(|i| i.name.to_lowercase().starts_with(&want)).copied() };
            if let Some(i) = pick {
                self.hit(i.id);
                self.nap(350);
            } else {
                miss = format!("There are none in {said}. There are: {}.", langs.iter().take(60).map(|i| i.name.as_str()).collect::<Vec<_>>().join(", "));
            }
        }
        let end = captions(&self.open()).map(|c| c.1);
        self.gear();
        match end {
            _ if !miss.is_empty() => miss,
            Some(v) if fits(&v) => if v == "Off" { "Subtitles are off.".into() } else { format!("Subtitles are on, in {v}.") },
            Some(v) => format!("The menu still shows subtitles {v}. Look before you say it is done."),
            None => "I could not read the subtitles back. Look before you say it is done.".into(),
        }
    }
}
fn main(l: &[Item]) -> bool {
    l.iter().any(|i| i.name.starts_with("Playback speed"))
}
fn captions(l: &[Item]) -> Option<(u32, String)> {
    l.iter().find(|i| i.name.starts_with("Subtitles/CC")).map(|i| (i.id, i.name[12..].trim().into()))
}
pub fn act(h: &mut Hands, a: &Args) -> String {
    let (to, subtitles) = (a.text("to"), a.text("subtitles"));
    let speed = a.text("speed").parse::<f64>().ok();
    let l = match screen::windows(h) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let mine: Vec<&Win> = l.iter().filter(|w| browser(&w.exe) && !w.locked).collect();
    let Some(w) = mine.iter().find(|w| w.front).or(mine.iter().find(|w| !w.minimised)).or(mine.first()) else { return "No browser is open.".into() };
    let mut p = Player { id: w.id, h };
    if !w.title.contains("YouTube") || gear(&p.look()).is_none() {
        return "The window in front shows no YouTube video, so I can't set it this way. Look at the player with look_at_screen and use its own buttons.".into();
    }
    let mut said = vec![];
    if !to.is_empty() {
        said.push(p.seek(&to));
        if p.halted() {
            return said.remove(0);
        }
    }
    if let Some(v) = speed {
        if !(0.25..=2.0).contains(&v) {
            said.push("The player goes from 0.25 to 2 times.".into());
            return said.join(" ");
        }
        said.push(p.speed(v));
        if p.halted() {
            return STOPPED.into();
        }
    }
    if !subtitles.is_empty() {
        said.push(p.subtitles(&subtitles));
    }
    if said.is_empty() { "Say what to set: a time, speed or subtitles.".into() } else { said.join(" ") }
}
/// "Skip to 2 minutes", "go back ten seconds": the video in front, at once. With no video there the brain looks what is meant.
pub fn quick(h: &mut Hands, to: &str) -> Option<String> {
    let r = act(h, &Args(serde_json::json!({"to": to})));
    (!has(&r, "shows no YouTube|is no YouTube|is no time|No browser|not responding|still busy")).then(|| swap(&r, r"^The player is at (\S+) of .*$", "It's at $1 now."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::*;
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    /// A pretend player: the menu, the panel with the speeds, and the languages behind it.
    #[derive(Default)]
    struct Tube {
        at: i64,
        speed: f64,
        cc: &'static str,
        face: u8,
        typed: String,
    }
    #[derive(Clone)]
    struct Desk1(Arc<Mutex<Tube>>);
    fn i(id: u32, kind: &str, name: &str, value: &str) -> Item {
        Item { id, kind: kind.into(), name: name.into(), value: value.into(), ..Default::default() }
    }
    impl Desk for Desk1 {
        fn windows(&mut self) -> Res<Vec<Win>> {
            Ok(vec![Win { id: 7, exe: "msedge.exe".into(), app: "Microsoft Edge".into(), title: "A song - YouTube".into(), front: true, ..Default::default() }])
        }
        fn look(&mut self, _: u64) -> Res<Look> {
            let t = self.0.lock().unwrap();
            let mut l = vec![Item { focused: true, writes: true, ..i(1, "field", "Address and search bar", "") }, i(2, "button", "Settings", ""), i(3, "slider", "Seek slider", &format!("{} minutes {} seconds of 6 minutes 10 seconds", t.at / 60, t.at % 60)), i(4, "button", "Settings", "")];
            l.extend(match t.face {
                1 => vec![i(5, "menu", &format!("Playback speed {}", if t.speed == 1.0 { "Normal".into() } else { t.speed.to_string() }), ""), i(6, "menu", &format!("Subtitles/CC (12) {}", t.cc).replace(" (12)", ""), "")],
                2 => vec![i(7, "text", &format!("{:.2}x", t.speed), ""), i(8, "button", "1.0", ""), i(9, "button", "1.5", ""), i(10, "button", "Increase playback speed", ""), i(11, "button", "Decrease playback speed", "")],
                3 => vec![i(12, "radio", "Off", ""), i(13, "radio", "Hindi", ""), i(14, "radio", "English (auto-generated)", ""), i(15, "menu", "Auto-translate", "")],
                _ => vec![],
            });
            Ok(Look { items: l, ..Default::default() })
        }
        fn press(&mut self, _: u64, n: u32, _: Press) -> Res<bool> {
            let mut t = self.0.lock().unwrap();
            match n {
                4 => t.face = if t.face == 0 { 1 } else { 0 },
                5 => t.face = 2,
                6 => t.face = 3,
                8 => t.speed = 1.0,
                9 => t.speed = 1.5,
                10 => t.speed += 0.05,
                11 => t.speed -= 0.05,
                12..=14 => (t.cc, t.face) = (["Off", "Hindi", "English (auto-generated)"][n as usize - 12], 1),
                _ => return Err("Wrong button.".into()),
            }
            Ok(false)
        }
        fn page(&mut self, _: u64) -> Res<Page> {
            Ok(Page { url: "https://www.youtube.com/watch?v=abc&t=5s&list=x".into(), ..Default::default() })
        }
        fn type_text(&mut self, _: u64, s: &str) -> Res<()> {
            self.0.lock().unwrap().typed = s.into();
            Ok(())
        }
        fn keys(&mut self, _: u64, k: &str) -> Res<()> {
            let mut t = self.0.lock().unwrap();
            if k == "enter" {
                t.at = groups(&t.typed, r"^https://www\.youtube\.com/watch\?v=abc&list=x&t=(\d+)s$").ok_or("Wrong address.")?[1].parse().unwrap();
                t.face = 0;
            }
            Ok(())
        }
        fn picture(&mut self, _: u64, _: u32) -> Res<Vec<u8>> { unreachable!() }
        fn press_at(&mut self, _: u64, _: i32, _: i32, _: Press) -> Res<bool> { unreachable!() }
        fn write(&mut self, _: u64, _: u32, _: &str, _: bool) -> Res<String> { unreachable!() }
        fn scroll(&mut self, _: u64, _: Option<u32>, _: Way, _: u32) -> Res<()> { unreachable!() }
        fn drag(&mut self, _: u64, _: (i32, i32), _: (i32, i32)) -> Res<()> { unreachable!() }
        fn front(&mut self, _: u64) -> Res<()> { Ok(()) }
        fn close(&mut self, _: u64) -> Res<()> { unreachable!() }
        fn apps(&mut self) -> Res<Vec<String>> { Ok(vec![]) }
        fn open_app(&mut self, _: &str) -> Res<Win> { unreachable!() }
        fn user_busy(&mut self) -> bool { false }
    }
    #[test]
    fn a_player_is_set_by_its_own_buttons() {
        let t = Arc::new(Mutex::new(Tube { at: 125, speed: 1.0, cc: "Off", ..Default::default() }));
        let d = Desk1(t.clone());
        let mut h = Hands::new(Default::default(), Arc::new(crate::fake::TestShell::default()), Arc::new(crate::cli::Lines { yes: true }), Default::default(), Arc::new(move |_| Ok(Box::new(d.clone()))));
        let mut go = |a| act(&mut h, &Args(a));
        assert_eq!(go(json!({"to": "+30"})), "The player is at 2:35 of 6:10.");
        assert_eq!(go(json!({"to": "7:00"})), "Nothing was changed: the video is only 6:10 long.");
        assert_eq!(go(json!({"speed": 1.4})), "The player now shows 1.4 times speed.");
        assert_eq!(go(json!({"speed": 1, "subtitles": "on"})), "The player now shows 1 times speed. Subtitles are on, in English (auto-generated).");
        assert_eq!(go(json!({"subtitles": "Hindi"})), "Subtitles are on, in Hindi.");
        assert_eq!(go(json!({"subtitles": "Dutch"})), "There are none in Dutch. There are: Hindi, English (auto-generated).");
        assert_eq!(go(json!({"subtitles": "off"})), "Subtitles are off.");
        assert_eq!(go(json!({"speed": 3})), "The player goes from 0.25 to 2 times.");
        assert_eq!(quick(&mut h, "60"), Some("It's at 1:00 now.".into()));
    }
    #[test]
    fn the_time_you_mean() {
        for (s, w) in [("skip to 2 minutes into this video", "120"), ("go back ten seconds", "-10"), ("skip ahead 30 seconds", "+30"), ("jump to 1:05:30", "3930"), ("rewind a minute and a half", "-90"), ("fast forward 2 minutes", "+120"), ("go to the 3 minute mark", "180"), ("skip 30 seconds forward", "+30")] {
            assert_eq!(moment(s).as_deref(), Some(w), "{s}");
        }
        for s in ["go back", "skip to the next song", "go to 5", "skip this one", "go back to the first page", "jump to the comments"] {
            assert_eq!(moment(s), None, "{s}");
        }
        assert_eq!(clock(&[i(1, "slider", "Seek slider", "Intro, 2 minutes 5 seconds of 1 hour 6 minutes 10 seconds")]), Some((125, 3970)));
        assert_eq!(told(3970), "1:06:10");
    }
}
