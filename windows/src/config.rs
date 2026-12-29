//! Settings, in one small JSON file: %APPDATA%\Ronin\config.json. Keys never stand in it, they are in the Credential Manager.
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Mind {
    /// Shown to the user, and the name its key is kept under.
    pub name: String,
    /// Such as https://api.openai.com/v1 or http://localhost:11434/v1
    pub url: String,
    pub model: String,
    /// "openai" (chat completions, which nearly all speak) or "anthropic". "claude" and "chatgpt" go through a login, see login.rs.
    pub kind: String,
    /// Ask before every change in a window while this one answers.
    pub ask: Asks,
    /// It stays in the list, but nobody asks it.
    pub off: bool,
    /// Whether it can see pictures. None: he finds out.
    pub eyes: Option<bool>,
    /// It may click by pointing at a picture.
    pub aims: bool,
    /// Whether the server is yours. None: its address tells. Only changes how he tells you where your words go.
    pub own: Option<bool>,
}
/// When he asks for a Yes while this brain answers.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Asks {
    Never,
    /// Deleting, sending, buying, unusual commands.
    #[default]
    Serious,
    Always,
}
impl Asks {
    pub const ALL: [Asks; 3] = [Asks::Never, Asks::Serious, Asks::Always];
    pub fn id(self) -> &'static str {
        match self {
            Asks::Never => "never",
            Asks::Serious => "serious",
            Asks::Always => "always",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Asks::Never => "Never",
            Asks::Serious => "Only for serious things",
            Asks::Always => "Always",
        }
    }
}
/// Who does long jobs and programming.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Strong {
    /// The app asks you the first time.
    #[default]
    Ask,
    /// Whoever does the rest.
    Never,
    One { name: String, model: String },
}
/// The quick model for everyday words, see sense.rs. Nothing comes with the app: everybody picks one, or none.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Small {
    /// "" nobody picked yet, "ours" the one that was tested, "file" a model file of yours, "server" one that runs somewhere else, "off" none.
    pub from: String,
    pub file: String,
    pub url: String,
    pub model: String,
    /// Found out by trying it: an ordinary chat model is asked in another way, and `sure` is how sure this one must be. 0 is "not tried yet", and then it is not used.
    pub chat: bool,
    pub sure: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The first is used; the next ones step in when it can't be reached.
    pub minds: Vec<Mind>,
    /// The key that opens the panel.
    pub hotkey: String,
    /// Ask before every change in a window, not only the serious ones, whoever answers. The settings know it for each brain.
    pub careful: bool,
    /// Read the short result aloud, or everything he writes.
    pub speak: bool,
    pub speak_all: bool,
    /// "ronin", "windows" or your own "server".
    pub voice_from: String,
    pub voice: i32,
    pub pitch: f64,
    pub metallic: bool,
    pub windows_voice: String,
    pub voice_url: String,
    pub voice_model: String,
    pub voice_name: String,
    /// In hands-free mode, take requests only in the voice you taught him.
    pub only_me: bool,
    /// Start with Windows.
    pub startup: bool,
    /// The panel shows each small step while he works, not only that he works.
    pub steps: bool,
    /// How long his own pointer takes to where he is about to click: 1 is usual, 0.5 quick, 2 slow, and with 0 it doesn't show.
    pub pointer: f32,
    /// Where you put his icon. None: in the corner.
    pub spot: Option<(i32, i32)>,
    /// The microphone goes on when you open him.
    pub listen: bool,
    /// You have seen the first page of the settings.
    pub welcomed: bool,
    /// Who programs, and who does long jobs.
    pub coding: Strong,
    pub long: Strong,
    /// Your phone may give commands, over Tailscale.
    pub phone: bool,
    /// The PC doesn't go to sleep while it listens for the phone.
    pub awake: bool,
    pub lend: bool,
    /// He asks nothing and goes everywhere.
    pub overdrive: bool,
    /// Look for new versions once a day.
    pub updates: bool,
    pub small: Small,
    pub coder: String,
    pub coder_model: String,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            speak_all: false, voice_from: "ronin".into(), voice: 6, pitch: 0.96, metallic: true, only_me: false,
            windows_voice: String::new(), voice_url: String::new(), voice_model: String::new(), voice_name: String::new(),
            lend: false, overdrive: false, updates: true, small: Small::default(), coder: "claudeAgent".into(), coder_model: "claude-opus-5-6".into(), minds: vec![], hotkey: "ctrl+alt+space".into(), careful: false, speak: false, startup: false, steps: true, pointer: 1.0, spot: None, listen: false, welcomed: false, coding: Strong::Ask, long: Strong::Ask, phone: false, awake: false }
    }
}
/// Ronin's own folder. RONIN_TRIAL puts it somewhere else for the tests.
pub fn dir() -> PathBuf {
    if let Some(t) = trial() {
        return t;
    }
    match std::env::var_os("APPDATA") {
        Some(a) if cfg!(windows) => PathBuf::from(a).join("Ronin"),
        _ => crate::paths::home().join(".ronin-rust"),
    }
}
pub fn trial() -> Option<PathBuf> {
    std::env::var_os("RONIN_TRIAL").filter(|t| !t.is_empty()).map(PathBuf::from)
}
/// Set by the flags the tests use. The app itself never listens to the test settings.
static TESTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn testing() -> bool {
    TESTING.load(std::sync::atomic::Ordering::Relaxed)
}
pub fn test() {
    TESTING.store(true, std::sync::atomic::Ordering::Relaxed)
}
impl Config {
    pub fn from(v: &Value) -> Config {
        let d = Config::default();
        let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").trim().to_string();
        let minds = v["minds"].as_array().map_or(vec![], |a| {
            a.iter()
                .map(|m| Mind { name: s(m, "name"), url: s(m, "url"), model: s(m, "model"), kind: Some(s(m, "kind")).filter(|k| ["anthropic", "claude", "chatgpt"].contains(&k.as_str())).unwrap_or("openai".into()), ask: Asks::ALL.into_iter().find(|a| m["ask"] == a.id()).unwrap_or(if m["careful"] == true || v["careful"] == true { Asks::Always } else { Asks::Serious }), off: m["on"] == false, eyes: m["eyes"].as_bool(), aims: m["aims"].as_bool().unwrap_or(["anthropic", "claude"].contains(&m["kind"].as_str().unwrap_or(""))), own: m["own"].as_bool() })
                .filter(|m| !m.name.is_empty() && !m.url.is_empty())
                .collect()
        });
        // Before, one choice was for both.
        let who = |k: &str| match v.get(k).unwrap_or(&v["strong"]) {
            Value::Bool(false) => Strong::Never,
            o if o["name"].is_string() => Strong::One { name: s(o, "name"), model: s(o, "model") },
            _ => Strong::Ask,
        };
        let q = &v["small"];
        let small = Small { from: s(q, "from"), file: s(q, "file"), url: s(q, "url"), model: s(q, "model"), chat: q["chat"] == true, sure: q["sure"].as_f64().unwrap_or(0.0) };
        Config {
            speak_all: v["speakAll"] == true, only_me: v["onlyMe"] == true,
            voice_from: match v["voiceFrom"].as_str() { Some("windows") => "windows", Some("server") => "server", _ => "ronin" }.into(),
            voice: v["voice"].as_i64().filter(|n| matches!(n, 6 | 7 | 9)).unwrap_or(6) as i32,
            pitch: v["pitch"].as_f64().unwrap_or(d.pitch).clamp(0.5, 2.0), metallic: v["metallic"] != false,
            windows_voice: s(v, "windowsVoice"), voice_url: s(v, "voiceURL"), voice_model: s(v, "voiceModel"), voice_name: s(v, "voiceName"),
            small, lend: v["lend"] == true, overdrive: v["overdrive"] == true, updates: v["updates"] != false, coder: v["coder"].as_str().map_or(d.coder, String::from), coder_model: v["coderModel"].as_str().map_or(d.coder_model, String::from), minds, coding: who("coding"), long: who("long"), phone: v["phone"] == true, awake: v["awake"] == true, hotkey: v["hotkey"].as_str().map_or(d.hotkey, String::from), careful: v["careful"] == true && v["minds"].as_array().is_none_or(Vec::is_empty), speak: v["speak"] == true, startup: v["startup"] == true, steps: v["steps"] != false, pointer: v["pointer"].as_f64().map_or(if v["pointer"] == false { 0.0 } else { 1.0 }, |n| n.clamp(0.0, 4.0) as f32), spot: v["spot"][0].as_i64().zip(v["spot"][1].as_i64()).map(|(x, y)| (x as i32, y as i32)), listen: v["listen"] == true, welcomed: v["welcomed"].as_bool().unwrap_or(v["minds"].as_array().is_some_and(|l| !l.is_empty())) }
    }
    pub fn json(&self) -> Value {
        let minds: Vec<Value> = self.minds.iter().map(|m| json!({"name": m.name, "url": m.url, "model": m.model, "kind": m.kind, "ask": m.ask.id(), "on": !m.off, "eyes": m.eyes, "aims": m.aims, "own": m.own})).collect();
        let who = |s: &Strong| match s {
            Strong::Ask => Value::Null,
            Strong::Never => json!(false),
            Strong::One { name, model } => json!({"name": name, "model": model}),
        };
        let q = &self.small;
        json!({
            "speakAll": self.speak_all, "voiceFrom": self.voice_from, "voice": self.voice, "pitch": self.pitch, "metallic": self.metallic, "onlyMe": self.only_me,
            "windowsVoice": self.windows_voice, "voiceURL": self.voice_url, "voiceModel": self.voice_model, "voiceName": self.voice_name,
            "small": {"from": q.from, "file": q.file, "url": q.url, "model": q.model, "chat": q.chat, "sure": q.sure}, "lend": self.lend, "overdrive": self.overdrive, "updates": self.updates, "coder": self.coder, "coderModel": self.coder_model, "minds": minds, "coding": who(&self.coding), "long": who(&self.long), "hotkey": self.hotkey, "careful": self.careful, "speak": self.speak, "startup": self.startup, "steps": self.steps, "pointer": self.pointer, "spot": self.spot.map(|s| [s.0, s.1]), "listen": self.listen, "welcomed": self.welcomed, "phone": self.phone, "awake": self.awake})
    }
    pub fn load() -> Config {
        std::fs::read_to_string(dir().join("config.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).map_or(Config::default(), |v| Config::from(&v))
    }
    /// The same for those who do the work: a brain that is switched off isn't there for them.
    pub fn used() -> Config {
        let mut c = Config::load();
        c.minds.retain(|m| !m.off);
        c
    }
    /// Written beside the old file first, so a crash can't leave half of it.
    pub fn save(&self) -> std::io::Result<()> {
        let (d, f) = (dir(), dir().join("config.json"));
        std::fs::create_dir_all(&d)?;
        let new = d.join("config.new");
        std::fs::write(&new, serde_json::to_string_pretty(&self.json()).unwrap_or_default())?;
        std::fs::rename(new, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_kept_comes_back() {
        let m = |n: &str| Mind { name: n.into(), url: "https://a.b/v1".into(), model: "x".into(), kind: "openai".into(), ..Default::default() };
        let c = Config { small: Small { from: "server".into(), url: "u".into(), sure: 0.9, chat: true, ..Default::default() }, minds: vec![m("A"), Mind { off: true, ask: Asks::Never, ..m("B") }], pointer: 0.5, spot: Some((-20, 900)), listen: true, welcomed: true, ..Default::default() };
        assert_eq!(Config::from(&c.json()), c);
    }
    #[test]
    fn voice_settings() {
        let c = Config { speak_all: true, only_me: true, voice_from: "server".into(), voice: 9, pitch: 0.91, metallic: false,
            windows_voice: "David".into(), voice_url: "http://localhost:9000".into(), voice_model: "v".into(), voice_name: "en".into(), ..Default::default() };
        assert_eq!(Config::from(&c.json()), c);
        let c = Config::from(&json!({"speak": true}));
        assert_eq!(c, Config { speak: true, ..Default::default() });
    }
    #[test]
    fn an_older_file_is_understood() {
        let l = json!([{"name": "A", "url": "https://a.b", "model": "x"}]);
        let c = Config::from(&json!({"minds": l, "careful": true, "pointer": false}));
        assert!(c.minds[0].ask == Asks::Always && !c.careful && !c.minds[0].off && c.welcomed);
        assert_eq!((c.pointer, c.spot), (0.0, None));
        assert_eq!(Config::from(&json!({"pointer": true})).pointer, 1.0);
        assert!(!Config::from(&json!({})).welcomed);
    }
}
