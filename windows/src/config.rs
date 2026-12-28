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
    pub careful: bool,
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
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The first is used; the next ones step in when it can't be reached.
    pub minds: Vec<Mind>,
    /// The key that opens the panel.
    pub hotkey: String,
    /// Ask before every change in a window, not only the serious ones.
    pub careful: bool,
    /// Read answers aloud with the voice of Windows.
    pub speak: bool,
    /// Start with Windows.
    pub startup: bool,
    /// The panel shows each small step while he works, not only that he works.
    pub steps: bool,
    /// His own pointer shows where he is about to click.
    pub pointer: bool,
    pub strong: Strong,
    /// Your phone may give commands, over Tailscale.
    pub phone: bool,
    /// The PC doesn't go to sleep while it listens for the phone.
    pub awake: bool,
}
impl Default for Config {
    fn default() -> Self {
        Config { minds: vec![], hotkey: "ctrl+alt+space".into(), careful: false, speak: false, startup: false, steps: true, pointer: true, strong: Strong::Ask, phone: false, awake: false }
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
                .map(|m| Mind { name: s(m, "name"), url: s(m, "url"), model: s(m, "model"), kind: Some(s(m, "kind")).filter(|k| ["anthropic", "claude", "chatgpt"].contains(&k.as_str())).unwrap_or("openai".into()), careful: m["careful"] == true })
                .filter(|m| !m.name.is_empty() && !m.url.is_empty())
                .collect()
        });
        let strong = match &v["strong"] {
            Value::Bool(false) => Strong::Never,
            o if o["name"].is_string() => Strong::One { name: s(o, "name"), model: s(o, "model") },
            _ => Strong::Ask,
        };
        Config { minds, strong, phone: v["phone"] == true, awake: v["awake"] == true, hotkey: v["hotkey"].as_str().map_or(d.hotkey, String::from), careful: v["careful"] == true, speak: v["speak"] == true, startup: v["startup"] == true, steps: v["steps"] != false, pointer: v["pointer"] != false }
    }
    pub fn json(&self) -> Value {
        let minds: Vec<Value> = self.minds.iter().map(|m| json!({"name": m.name, "url": m.url, "model": m.model, "kind": m.kind, "careful": m.careful})).collect();
        let strong = match &self.strong {
            Strong::Ask => Value::Null,
            Strong::Never => json!(false),
            Strong::One { name, model } => json!({"name": name, "model": model}),
        };
        json!({"minds": minds, "strong": strong, "hotkey": self.hotkey, "careful": self.careful, "speak": self.speak, "startup": self.startup, "steps": self.steps, "pointer": self.pointer, "phone": self.phone, "awake": self.awake})
    }
    pub fn load() -> Config {
        std::fs::read_to_string(dir().join("config.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).map_or(Config::default(), |v| Config::from(&v))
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
