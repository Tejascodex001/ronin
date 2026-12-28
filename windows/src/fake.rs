//! A computer that isn't there: for the tests, and for trying Ronin out on a Mac. Nothing real is opened, thrown away or typed into.
use crate::config;
use crate::desk::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

#[derive(Default)]
pub struct TestShell {
    /// Where the tests put what is thrown away.
    pub bin: Option<std::path::PathBuf>,
    recording: Mutex<Option<std::path::PathBuf>>,
    clip: Mutex<String>,
    sound: Mutex<(u32, bool)>,
    light: Mutex<u32>,
    pub keys: Mutex<HashMap<String, String>>,
    /// What the index answers, whatever it is asked.
    pub index: Option<String>,
}
impl TestShell {
    /// In a trial the keys lie in a file, so that the next run finds them.
    fn kept() -> Option<std::path::PathBuf> {
        config::trial().filter(|_| std::env::var_os("RONIN_KEYS").is_some()).map(|t| t.join("keys.json"))
    }
}
impl Shell for TestShell {
    fn record(&self, start: Option<(&Path, bool)>) -> Res<crate::recorder::State> {
        use crate::recorder::State;
        let mut on = self.recording.lock().unwrap();
        Ok(match start {
            Some(_) if on.is_some() => State::Busy,
            Some((p, _)) => {
                *on = Some(p.into());
                State::Started
            }
            None => on.take().map_or(State::Off, |p| State::Saved(p, 2)),
        })
    }
    fn open_url(&self, url: &str) -> Res<()> {
        println!("  opened: {url}");
        Ok(())
    }
    fn open_url_in(&self, url: &str, exe: &str) -> Res<()> {
        println!("  opened in {exe}: {url}");
        if exe == "opera.exe" { Err("Windows could not open that.".into()) } else { Ok(()) }
    }
    fn open_file(&self, p: &Path) -> Res<()> {
        println!("  opened: {}", p.display());
        Ok(())
    }
    fn index(&self, _: &str) -> Res<String> {
        self.index.clone().ok_or("There is no index here.".into())
    }
    fn trash(&self, p: &Path) -> Res<()> {
        let bin = self.bin.clone().or_else(|| Some(config::trial()?.join("Bin"))).ok_or("There is no Recycle Bin here.")?;
        std::fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let to = (0..).map(|n| bin.join(if n == 0 { name.clone() } else { format!("{n} {name}") })).find(|t| !t.exists()).unwrap();
        std::fs::rename(p, to).map_err(|e| e.to_string())
    }
    fn clipboard(&self) -> Res<String> {
        Ok(self.clip.lock().unwrap().clone())
    }
    fn set_clipboard(&self, t: &str) -> Res<()> {
        *self.clip.lock().unwrap() = t.into();
        Ok(())
    }
    fn volume(&self) -> Res<(u32, bool)> {
        Ok(*self.sound.lock().unwrap())
    }
    fn set_volume(&self, percent: Option<u32>, mute: Option<bool>) -> Res<()> {
        let mut s = self.sound.lock().unwrap();
        *s = (percent.unwrap_or(s.0), mute.unwrap_or(s.1));
        Ok(())
    }
    fn light(&self) -> Res<u32> {
        Ok(*self.light.lock().unwrap())
    }
    fn set_light(&self, percent: u32) -> Res<()> {
        *self.light.lock().unwrap() = percent;
        Ok(())
    }
    fn lock(&self) -> Res<()> {
        Ok(())
    }
    fn media(&self, _: &str) -> Res<()> {
        Ok(())
    }
    fn notify(&self, title: &str, text: &str) {
        println!("  note: {title} | {text}");
    }
    fn key(&self, name: &str) -> Option<String> {
        // For a try on a real calendar.
        if let Some(f) = Self::kept() {
            return std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<HashMap<String, String>>(&t).ok()).and_then(|m| m.get(name).cloned());
        }
        self.keys.lock().unwrap().get(name).cloned().or_else(|| std::env::var("RONIN_CALENDAR").ok().filter(|_| name == "calendar"))
    }
    fn set_key(&self, name: &str, key: Option<&str>) -> Res<()> {
        let mut k = self.keys.lock().unwrap();
        if let Some(t) = Self::kept().and_then(|f| std::fs::read_to_string(f).ok()) {
            *k = serde_json::from_str(&t).unwrap_or_default();
        }
        match key {
            Some(v) => k.insert(name.into(), v.into()),
            None => k.remove(name),
        };
        if let Some(f) = Self::kept() {
            let _ = std::fs::write(f, serde_json::json!(*k).to_string());
        }
        Ok(())
    }
}

/// One window with a field, a button to send, one to tick, and the text of RONIN_SCREEN.
#[derive(Default)]
pub struct TestDesk {
    field: String,
    ticked: bool,
    sent: u32,
    numbers: bool,
    silent: bool,
    /// So many looks fail, because the window is still starting.
    busy: u32,
}
impl TestDesk {
    /// It names nothing, and only its picture has words.
    #[cfg(test)]
    pub fn silent() -> Self {
        TestDesk { silent: true, busy: 4, ..Default::default() }
    }
    fn win() -> Win {
        Win { id: 1, app: "Test".into(), exe: "test.exe".into(), title: "Test".into(), front: true, ..Default::default() }
    }
}
impl Desk for TestDesk {
    fn windows(&mut self) -> Res<Vec<Win>> {
        Ok(vec![Self::win()])
    }
    fn look(&mut self, _: u64) -> Res<Look> {
        if self.busy > 0 {
            self.busy -= 1;
            return Err(if self.busy % 2 == 0 { "That window is not responding." } else { "The last window is still busy. Try again shortly." }.into());
        }
        if self.silent {
            let items = vec![Item { id: 1, kind: "button".into(), name: "Close".into(), enabled: true, works: true, at: (300, 0, 40, 20), ..Default::default() }];
            return Ok(Look { win: Self::win(), url: None, items, cut: false });
        }
        let it = |id, kind: &str, name: &str| Item { id, kind: kind.into(), name: name.into(), enabled: true, works: kind != "text", at: (10, 30 * id as i32, 200, 20), ..Default::default() };
        let mut items = vec![
            Item { writes: true, focused: true, value: self.field.clone(), ..it(1, "field", "Message") },
            it(2, "button", "Send"),
            Item { state: if self.ticked { "on" } else { "off" }.into(), ..it(3, "checkbox", "Dark mode") },
            it(4, "text", &format!("Sent: {}", self.sent)),
            Item { password: true, writes: true, ..it(5, "field", "Password") },
        ];
        items.extend(std::env::var("RONIN_SCREEN").unwrap_or_default().lines().enumerate().map(|(n, l)| it(10 + n as u32, "text", l)));
        Ok(Look { win: Self::win(), url: None, items, cut: false })
    }
    fn frame(&mut self, _: u64) -> Res<Rect> {
        Ok((0, 0, 400, 300))
    }
    fn picture(&mut self, _: u64, _: u32) -> Res<Vec<u8>> {
        // The smallest picture there is: one white dot. What comes behind it only makes it another one.
        let mut p = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 0x3a, 0x7e, 0x9b, 0x55, 0, 0, 0, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0x0f, 0, 1, 1, 1, 0, 0x1b, 0xb6, 0xee, 0x56, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82];
        if self.silent {
            p.push(self.sent as u8)
        }
        Ok(p)
    }
    fn press(&mut self, _: u64, item: u32, _: Press) -> Res<bool> {
        match item {
            2 => {
                self.sent += 1;
                self.field.clear();
            }
            3 => self.ticked = !self.ticked,
            _ => {}
        }
        Ok(false)
    }
    fn words(&mut self, _: u64) -> Res<Vec<(String, Rect)>> {
        let l = [("Close", (302, 2, 30, 16)), ("Start game", (100, 100, 80, 20)), ("Delete saved game", (100, 140, 120, 20)), ("x", (5, 5, 9, 9))];
        let l = l.into_iter().map(|(t, at)| (t.to_string(), at)).chain([(format!("Level {}", self.sent), (100, 200, 60, 20))]);
        Ok(if self.silent { l.collect() } else { vec![] })
    }
    fn press_at(&mut self, _: u64, x: i32, y: i32, _: Press) -> Res<bool> {
        self.sent += ((100..180).contains(&x) && (100..120).contains(&y)) as u32;
        Ok(false)
    }
    fn write(&mut self, _: u64, item: u32, text: &str, replace: bool) -> Res<String> {
        if item != 1 {
            return Err("That can't be written in.".into());
        }
        if replace {
            self.field.clear();
        }
        self.field += text;
        Ok(self.field.clone())
    }
    fn type_text(&mut self, _: u64, text: &str) -> Res<()> {
        self.field += text;
        Ok(())
    }
    fn keys(&mut self, _: u64, keys: &str) -> Res<()> {
        if keys == "enter" {
            self.press(1, 2, Press::Once)?;
        }
        Ok(())
    }
    fn scroll(&mut self, _: u64, _: Option<u32>, _: Way, _: u32) -> Res<()> {
        Ok(())
    }
    fn sign(&mut self, _: u64, s: Sign) {
        self.numbers = matches!(s, Sign::Numbers(_));
    }
    fn numbered(&mut self) -> bool {
        self.numbers
    }
    fn page(&mut self, _: u64) -> Res<crate::desk::Page> {
        Ok(crate::desk::Page { url: "https://mail.example/inbox".into(), title: "Inbox".into(), text: "Ann\u{fffc}\n\n\n\n Lunch on Friday?".into(), links: vec![("Ann: Lunch on Friday?".into(), "https://mail.example/1".into()), ("Next".into(), "https://mail.example/2".into())] })
    }
    fn reveal(&mut self, _: u64, words: &str) -> Res<String> {
        if words.eq_ignore_ascii_case("prices") { Ok("Our prices".into()) } else { Err(format!("Nothing here says \"{words}\".")) }
    }
    fn wheel(&mut self, _: u64, _: Way, _: Far) -> Res<()> {
        Ok(())
    }
    fn place(&mut self, _: u64, spot: Spot) -> Res<()> {
        if spot == Spot::Other { Err("There is only one screen.".into()) } else { Ok(()) }
    }
    fn system(&mut self, _: &str) -> Res<()> {
        Ok(())
    }
    fn drag(&mut self, _: u64, _: (i32, i32), _: (i32, i32)) -> Res<()> {
        Ok(())
    }
    fn front(&mut self, _: u64) -> Res<()> {
        Ok(())
    }
    fn close(&mut self, _: u64) -> Res<()> {
        Ok(())
    }
    fn apps(&mut self) -> Res<Vec<String>> {
        Ok(vec!["Test".into()])
    }
    fn open_app(&mut self, name: &str) -> Res<Win> {
        if name.eq_ignore_ascii_case("test") {
            Ok(Self::win())
        } else {
            Err(format!("There is no program \"{name}\"."))
        }
    }
    fn user_busy(&mut self) -> bool {
        false
    }
}
