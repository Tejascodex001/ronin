use super::*;
const PRESETS: [(&str, &str, &str); 10] = [
    ("OpenAI", "https://api.openai.com/v1", "gpt-4.1-mini"),
    (
        "Anthropic",
        "https://api.anthropic.com/v1",
        "claude-sonnet-4-6",
    ),
    (
        "Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
        "gemini-2.5-flash",
    ),
    (
        "OpenRouter",
        "https://openrouter.ai/api/v1",
        "openai/gpt-4.1-mini",
    ),
    ("DeepSeek", "https://api.deepseek.com/v1", "deepseek-chat"),
    (
        "Mistral",
        "https://api.mistral.ai/v1",
        "mistral-small-latest",
    ),
    ("xAI", "https://api.x.ai/v1", "grok-4"),
    (
        "Groq",
        "https://api.groq.com/openai/v1",
        "llama-3.3-70b-versatile",
    ),
    (
        "Together",
        "https://api.together.xyz/v1",
        "meta-llama/Llama-3.3-70B-Instruct-Turbo",
    ),
    ("Ollama", "http://localhost:11434/v1", "llama3.2"),
];
pub(super) const LIST: i32 = 30;
const UP: i32 = 31;
const DOWN: i32 = 32;
const REMOVE: i32 = 33;
const PRESET: i32 = 34;
const ADD: i32 = 35;
const NAME: i32 = 36;
const URL: i32 = 37;
const MODEL: i32 = 38;
const KIND: i32 = 39;
const KEY: i32 = 40;
const HOTKEY: i32 = 41;
const CAREFUL: i32 = 42;
const SPEAK: i32 = 43;
const START: i32 = 44;
const TRY: i32 = 45;
const SAVE: i32 = 46;
const BACK: i32 = 47;
pub(super) const NOTE: i32 = 48;

pub(super) struct Editor {
    minds: Vec<Mind>,
    keys: Vec<String>,
    index: usize,
}
fn append(c: HWND, s: &str) {
    send(c, CB_ADDSTRING, 0, HSTRING::from(s).as_ptr() as _);
}
fn combo(h: HWND, id: i32) -> Res<HWND> {
    child(
        h,
        id,
        w!("COMBOBOX"),
        "",
        WS_TABSTOP.0 | WS_VSCROLL.0 | CBS_DROPDOWNLIST as u32,
    )
}
fn current(h: HWND, id: i32) -> usize {
    send(ctrl(h, id), CB_GETCURSEL, 0, 0).max(0) as usize
}
fn select(h: HWND, id: i32, i: usize) {
    send(ctrl(h, id), CB_SETCURSEL, i, 0);
}
impl Editor {
    fn read(&mut self, h: HWND) {
        if let Some(m) = self.minds.get_mut(self.index) {
            let val = |id| text(ctrl(h, id)).trim().to_owned();
            m.name = val(NAME);
            m.url = val(URL);
            m.model = val(MODEL);
            m.kind = if current(h, KIND) == 1 {
                "anthropic"
            } else {
                "openai"
            }
            .into();
            let k = val(KEY);
            if !k.is_empty() {
                self.keys[self.index] = k
            }
        }
    }
    fn refresh(&self, h: HWND) {
        send(ctrl(h, LIST), CB_RESETCONTENT, 0, 0);
        for m in &self.minds {
            append(ctrl(h, LIST), &m.name)
        }
        select(h, LIST, self.index);
        let mind = self.minds.get(self.index);
        for id in [UP, DOWN, REMOVE, NAME, URL, MODEL, KIND, KEY, TRY] {
            unsafe {
                let _ = EnableWindow(ctrl(h, id), mind.is_some());
            }
        }
        let m = mind.cloned().unwrap_or_default();
        for (id, v) in [
            (NAME, m.name),
            (URL, m.url),
            (MODEL, m.model),
            (KEY, String::new()),
        ] {
            set(ctrl(h, id), &v)
        }
        select(h, KIND, (m.kind == "anthropic") as _);
    }
}
pub(super) fn layout(h: HWND, w: i32, b: i32) {
    place(h, LIST, 18, 14, w - 260, 240);
    place(h, UP, w - 234, 12, 55, 30);
    place(h, DOWN, w - 175, 12, 68, 30);
    place(h, REMOVE, w - 103, 12, 86, 30);
    place(h, PRESET, 18, 54, w - 150, 300);
    place(h, ADD, w - 122, 52, 104, 30);
    for (i, id) in [NAME, URL, MODEL, KIND, KEY, HOTKEY]
        .into_iter()
        .enumerate()
    {
        let y = 96 + 35 * i as i32;
        place(h, 50 + i as i32, 18, y, 94, 24);
        place(
            h,
            id,
            114,
            y - 3,
            w - 132,
            if id == KIND { 110 } else { 27 },
        );
    }
    place(h, CAREFUL, 18, 309, 154, 28);
    place(h, SPEAK, 178, 309, 130, 28);
    place(h, START, 312, 309, w - 326, 28);
    place(h, NOTE, 18, 344, w - 36, (b - 402).max(24));
    for (i, id) in [BACK, TRY, SAVE].into_iter().enumerate() {
        place(h, id, w - 346 + 110 * i as i32, b - 50, 106, 34)
    }
}
impl Panel {
    pub(super) fn edit(&mut self) -> Res<()> {
        if self.settings.is_some() {
            return Ok(());
        }
        let h = self.h;
        for id in ASK..=ANSWER {
            show(ctrl(h, id), false)
        }
        label(combo(h, LIST)?, "Brains in order");
        for (id, s) in [
            (UP, "Up"),
            (DOWN, "Down"),
            (REMOVE, "Remove"),
            (ADD, "&Add"),
            (BACK, "Cancel"),
            (TRY, "Save + &try"),
            (SAVE, "&Save"),
        ] {
            button(h, id, s)?;
        }
        let preset = combo(h, PRESET)?;
        label(preset, "Preset");
        for (name, _, _) in PRESETS {
            append(preset, name)
        }
        select(h, PRESET, 0);
        for (i, (id, label)) in [
            (NAME, "&Name"),
            (URL, "Address"),
            (MODEL, "&Model"),
            (KIND, "&Kind"),
            (KEY, "New key"),
            (HOTKEY, "&Shortcut"),
        ]
        .into_iter()
        .enumerate()
        {
            child(h, 50 + i as i32, w!("STATIC"), label, 0)?;
            if id == KIND {
                let c = combo(h, KIND)?;
                append(c, "openai");
                append(c, "anthropic");
            } else {
                child(
                    h,
                    id,
                    w!("EDIT"),
                    "",
                    WS_BORDER.0
                        | WS_TABSTOP.0
                        | ES_AUTOHSCROLL as u32
                        | if id == KEY { ES_PASSWORD as _ } else { 0 },
                )?;
            }
        }
        for (id, name) in [
            (NAME, "Name"),
            (URL, "Address"),
            (MODEL, "Model"),
            (KIND, "Kind"),
            (KEY, "New key"),
            (HOTKEY, "Shortcut"),
        ] {
            label(ctrl(h, id), name)
        }
        set(ctrl(h, HOTKEY), &self.config.hotkey);
        for (id, label, v) in [
            (CAREFUL, "Ask each time", self.config.careful),
            (SPEAK, "Read aloud", self.config.speak),
            (START, "Start with Windows", self.config.startup),
        ] {
            let c = child(
                h,
                id,
                w!("BUTTON"),
                label,
                WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
            )?;
            send(c, BM_SETCHECK, v as _, 0);
        }
        child(
            h,
            NOTE,
            w!("STATIC"),
            "Ronin tries the first brain first. Leave a saved key blank to keep it.",
            0,
        )?;
        let editor = Editor {
            minds: self.config.minds.clone(),
            keys: vec![String::new(); self.config.minds.len()],
            index: 0,
        };
        editor.refresh(h);
        self.settings = Some(editor);
        self.theme();
        Ok(())
    }
    pub(super) fn leave_settings(&mut self) {
        if self.settings.take().is_none() {
            return;
        }
        for id in LIST..=55 {
            unsafe {
                if let Ok(c) = GetDlgItem(Some(self.h), id) {
                    let _ = DestroyWindow(c);
                }
            }
        }
        self.layout();
        self.draw();
        focus(ctrl(self.h, ASK))
    }
    pub(super) fn change(&mut self, id: i32) -> Res<()> {
        let h = self.h;
        if id == BACK {
            self.leave_settings();
            return Ok(());
        }
        let Some(e) = &mut self.settings else {
            return Ok(());
        };
        if !matches!(id, LIST | ADD | UP | DOWN | REMOVE | TRY | SAVE) {
            return Ok(());
        }
        e.read(h);
        let i = e.index;
        match id {
            LIST => e.index = current(h, LIST),
            ADD => {
                let (name, url, model) = PRESETS[current(h, PRESET).min(PRESETS.len() - 1)];
                e.index = e.minds.len();
                e.minds.push(Mind {
                    name: name.into(),
                    url: url.into(),
                    model: model.into(),
                    kind: if name == "Anthropic" {
                        "anthropic"
                    } else {
                        "openai"
                    }
                    .into(),
                });
                e.keys.push(String::new());
            }
            REMOVE if i < e.minds.len() => {
                e.minds.remove(i);
                e.keys.remove(i);
                e.index = i.min(e.minds.len().saturating_sub(1));
            }
            UP | DOWN if i < e.minds.len() => {
                let j = if id == UP {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(e.minds.len() - 1)
                };
                e.minds.swap(i, j);
                e.keys.swap(i, j);
                e.index = j;
            }
            SAVE | TRY => {
                let on = |id| send(ctrl(h, id), BM_GETCHECK, 0, 0) == 1;
                let config = Config {
                    minds: e.minds.clone(),
                    hotkey: text(ctrl(h, HOTKEY)).trim().into(),
                    startup: on(START),
                    careful: on(CAREFUL),
                    speak: on(SPEAK),
                };
                let shell = WinShell::new();
                for (j, m) in config.minds.iter().enumerate() {
                    if m.name.is_empty() || m.url.is_empty() || m.model.is_empty() {
                        return Err("Fill in the name, address and model.".into());
                    }
                    if config.minds[..j]
                        .iter()
                        .any(|v| v.name.eq_ignore_ascii_case(&m.name))
                    {
                        return Err("Give each brain its own name.".into());
                    }
                    if e.keys[j].is_empty()
                        && shell.key(&m.name).is_some()
                        && !self
                            .config
                            .minds
                            .iter()
                            .any(|v| v.name == m.name && v.url == m.url)
                    {
                        return Err("Enter a fresh key for a new address.".into());
                    }
                }
                let key = if self.config.hotkey != config.hotkey || self.shortcut.is_none() {
                    Some(shortcut(h, &config.hotkey)?)
                } else {
                    None
                };
                if config.startup != self.config.startup {
                    win::startup(config.startup)?
                }
                for (m, k) in config.minds.iter().zip(&e.keys) {
                    if !k.is_empty() {
                        shell.set_key(&m.name, Some(k))?
                    }
                }
                config.save().map_err(|_| "Cannot save settings.")?;
                if key.is_some() {
                    self.shortcut = key
                }
                e.keys.iter_mut().for_each(String::clear);
                set(ctrl(h, KEY), "");
                self.config = config;
                self.send(Order::Reload);
                if id == TRY {
                    if let Some(m) = self.config.minds.get(i) {
                        self.send(Order::Try(m.name.clone()));
                        set(ctrl(h, NOTE), "Trying this brain…")
                    }
                } else {
                    self.leave_settings()
                }
                return Ok(());
            }
            _ => {}
        }
        e.refresh(h);
        Ok(())
    }
}
