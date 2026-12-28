//! A key as people write it, and as the browser wants it.
#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub key: String,
    pub code: String,
    pub vk: i64,
    /// CDP modifier bitmask: Alt=1, Ctrl=2, Meta=4, Shift=8.
    pub modifiers: i64,
    pub text: Option<String>,
}

pub fn parse(raw: &str) -> Result<Key, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Tell me which key to press.".into());
    }
    let lower = s.to_lowercase();
    let mut parts: Vec<&str> = lower.split('+').collect();
    let key_part = parts.pop().unwrap_or("");
    let key_part = if key_part.is_empty() && s.ends_with('+') { "+" } else { key_part };

    let mut modifiers = 0i64;
    for m in parts {
        match m.trim() {
            "alt" | "option" => modifiers |= 1,
            "ctrl" | "control" => modifiers |= 2,
            "meta" | "cmd" | "command" => modifiers |= 4,
            "shift" => modifiers |= 8,
            "" => {}
            other => return Err(format!("Unknown modifier key \"{other}\".")),
        }
    }

    let (key, code, vk, text) = match key_part.trim() {
        "enter" | "return" => ("Enter".into(), "Enter".into(), 13, Some("\r".into())),
        "tab" => ("Tab".into(), "Tab".into(), 9, None),
        "escape" | "esc" => ("Escape".into(), "Escape".into(), 27, None),
        "space" | " " => (" ".into(), "Space".into(), 32, Some(" ".into())),
        "backspace" => ("Backspace".into(), "Backspace".into(), 8, None),
        "delete" | "del" => ("Delete".into(), "Delete".into(), 46, None),
        "up" | "arrowup" => ("ArrowUp".into(), "ArrowUp".into(), 38, None),
        "down" | "arrowdown" => ("ArrowDown".into(), "ArrowDown".into(), 40, None),
        "left" | "arrowleft" => ("ArrowLeft".into(), "ArrowLeft".into(), 37, None),
        "right" | "arrowright" => ("ArrowRight".into(), "ArrowRight".into(), 39, None),
        "home" => ("Home".into(), "Home".into(), 36, None),
        "end" => ("End".into(), "End".into(), 35, None),
        "pageup" => ("PageUp".into(), "PageUp".into(), 33, None),
        "pagedown" => ("PageDown".into(), "PageDown".into(), 34, None),
        k if k.chars().count() == 1 => {
            let ch = k.chars().next().unwrap();
            let shifted = (modifiers & 8) != 0;
            let disp = if shifted { ch.to_ascii_uppercase() } else { ch };
            let code = if ch.is_ascii_alphabetic() {
                format!("Key{}", ch.to_ascii_uppercase())
            } else if ch.is_ascii_digit() {
                format!("Digit{ch}")
            } else {
                String::new()
            };
            let vk = ch.to_ascii_uppercase() as i64;
            let plain = (modifiers & (1 | 2 | 4)) == 0;
            (disp.to_string(), code, vk, plain.then(|| disp.to_string()))
        }
        other => return Err(format!("Unknown key \"{other}\".")),
    };
    Ok(Key { key, code, vk, modifiers, text })
}

