use super::*;
use crate::{local, login};
pub(super) const PRESETS: [(&str, &str, &str); 13] = [
    ("On this PC (private)", "", ""),
    ("Claude (your login)", login::AT, "claude"),
    ("ChatGPT (your login)", login::AT, "chatgpt"),
    ("OpenAI", "https://api.openai.com/v1", "gpt-5.4-mini"),
    (
        "Anthropic",
        "https://api.anthropic.com/v1",
        "claude-haiku-5-5",
    ),
    (
        "Gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
        "gemini-3.5-flash-lite",
    ),
    (
        "OpenRouter",
        "https://openrouter.ai/api/v1",
        "openai/gpt-5.4-mini",
    ),
    ("DeepSeek", "https://api.deepseek.com/v1", "deepseek-flash"),
    (
        "Mistral",
        "https://api.mistral.ai/v1",
        "mistral-small-latest",
    ),
    ("xAI", "https://api.x.ai/v1", "grok-4.7"),
    (
        "Groq",
        "https://api.groq.com/openai/v1",
        "openai/gpt-oss-20b",
    ),
    (
        "Together",
        "https://api.together.xyz/v1",
        "deepseek-ai/DeepSeek-V4.1-Flash-1017",
    ),
    ("Ollama", "http://localhost:11434/v1", "qwen3:4b"),
];
/// Those of `PRESETS` that want a key.
pub(super) const COMPANIES: std::ops::Range<usize> = 3..12;
pub(super) const LIST: i32 = 30;
const UP: i32 = 31;
const DOWN: i32 = 32;
const REMOVE: i32 = 33;
pub(super) const PRESET: i32 = 34;
pub(super) const ADD: i32 = 35;
const NAME: i32 = 36;
const URL: i32 = 37;
const MODEL: i32 = 38;
pub(super) const KIND: i32 = 39;
const KEY: i32 = 40;
const HOTKEY: i32 = 41;
const CAREFUL: i32 = 42;
const SPEAK: i32 = 43;
const START: i32 = 44;
const TRY: i32 = 45;
const SAVE: i32 = 46;
const BACK: i32 = 47;
const FETCH: i32 = 49;
const PLANS: i32 = 56;
const KNOWN: i32 = 57;
const NEAR: i32 = 58;
pub(super) const LAST: i32 = NEAR;
pub(super) const NOTE: i32 = 48;

pub(super) struct Editor {
    minds: Vec<Mind>,
    keys: Vec<String>,
    index: usize,
}
pub(super) fn is_button(id: i32) -> bool {
    matches!(id, UP | DOWN | REMOVE | FETCH | PLANS | KNOWN | NEAR | ADD | BACK | TRY | SAVE)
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
    fn private(&self) -> bool {
        self.minds.get(self.index).is_some_and(local::ours)
    }
    fn login(&self) -> Option<&Mind> {
        self.minds.get(self.index).filter(|m| login::who(m).is_some())
    }
    fn status(&self, h: HWND, fetching: bool, note: &str) {
        let mut line = note.to_owned();
        if self.private() {
            let button = ctrl(h, FETCH);
            let (caption, enabled) = if fetching {
                ("Stop".into(), true)
            } else if local::installed() {
                ("Remove".into(), true)
            } else {
                match local::offer() {
                    Ok(size) => (format!("Get it ({size})"), true),
                    Err(e) => {
                        line = e;
                        ("Get it".into(), false)
                    }
                }
            };
            set(button, &caption);
            unsafe {
                let _ = EnableWindow(button, enabled);
            }
        }
        if self.login().is_some() {
            set(ctrl(h, FETCH), if fetching { "Stop" } else { "Sign in" });
            unsafe {
                let _ = EnableWindow(ctrl(h, FETCH), true);
            }
            if line.is_empty() {
                line = "This uses the plan you already pay for, with its own limit. You sign in on the company's own page; Ronin never sees the password.".into()
            }
        }
        if line.is_empty() {
            line = "Ronin tries the first brain first. Leave a saved key blank to keep it.".into()
        }
        set(ctrl(h, NOTE), &line);
    }
    fn read(&mut self, h: HWND) {
        if let Some(m) = self.minds.get_mut(self.index) {
            let val = |id| text(ctrl(h, id)).trim().to_owned();
            m.name = val(NAME);
            if local::ours(m) {
                return;
            }
            m.model = val(MODEL);
            if login::who(m).is_some() {
                return;
            }
            m.url = val(URL);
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
    /// One more brain, after the example with this number.
    fn add(&mut self, n: usize) {
        let (name, url, model) = PRESETS[n.min(PRESETS.len() - 1)];
        self.index = self.minds.len();
        self.minds.push(if url.is_empty() {
            local::mind()
        } else if url == login::AT {
            if model == "claude" { login::Who::Claude } else { login::Who::ChatGpt }.mind(&self.minds)
        } else {
            Mind {
                name: name.into(),
                url: url.into(),
                model: model.into(),
                kind: if name == "Anthropic" { "anthropic" } else { "openai" }.into(),
                ..Default::default()
            }
        });
        self.keys.push(String::new());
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
                let _ = EnableWindow(
                    ctrl(h, id),
                    mind.is_some()
                        && !(matches!(id, URL | MODEL | KIND | KEY)
                            && mind.is_some_and(local::ours))
                        && !(matches!(id, URL | KIND) && self.login().is_some()),
                );
            }
        }
        let m = mind.cloned().unwrap_or_default();
        for (id, v) in [
            (NAME, m.name),
            (URL, if self.login().is_some() { "Your login".into() } else { m.url }),
            (MODEL, m.model),
            (KEY, String::new()),
        ] {
            set(ctrl(h, id), &v)
        }
        // None of the two fits a login, so nothing is chosen then.
        select(h, KIND, if self.login().is_some() { usize::MAX } else { (m.kind == "anthropic") as _ });
    }
}
pub(super) fn layout(h: HWND, w: i32, b: i32, editor: &Editor) {
    let r = geometry::rows(b);
    let top = if r.compact { 4 } else { 12 };
    let second = if r.compact { 37 } else { 52 };
    place(h, LIST, 18, top + 2, w - 260, 240);
    place(h, UP, w - 234, top, 55, 30);
    place(h, DOWN, w - 175, top, 68, 30);
    place(h, REMOVE, w - 103, top, 86, 30);
    place(h, PRESET, 18, second + 2, w - 234, 300);
    place(h, ADD, w - 206, second, 68, 30);
    place(h, NEAR, w - 132, second, 114, 30);
    let offline = editor.private() || editor.login().is_some();
    if !offline {
        show(ctrl(h, FETCH), false);
    }
    for (i, id) in [NAME, URL, MODEL, KIND, KEY, HOTKEY]
        .into_iter()
        .enumerate()
    {
        let label = 50 + i as i32;
        let (row, x, end) = if r.compact && i >= 2 {
            let (x, end) = if i % 2 == 0 {
                (18, w / 2 - 6)
            } else {
                (w / 2 + 6, w - 18)
            };
            (1 + i as i32 / 2, x, end)
        } else {
            (i as i32, 18, w - 18)
        };
        let y = r.fields + r.pitch * row;
        if id == KEY && offline {
            show(ctrl(h, KEY), false);
            show(ctrl(h, label), false);
            place(h, FETCH, x, y, end - x, 28);
            continue;
        }
        let gap = if r.compact { 78 } else { 96 };
        place(h, label, x, y + 3, gap - 2, 24);
        place(
            h,
            id,
            x + gap,
            y,
            end - x - gap,
            if id == KIND { 110 } else { 27 },
        );
    }
    place(h, CAREFUL, 18, r.checks, 148, 28);
    place(h, SPEAK, 170, r.checks, 128, 28);
    place(h, START, 302, r.checks, w - 316, 28);
    place(h, NOTE, 18, r.note, w - 36, r.buttons - r.note - 4);
    for (i, id) in [BACK, TRY, SAVE].into_iter().enumerate() {
        place(h, id, w - 318 + 102 * i as i32, r.buttons, 96, 34)
    }
    place(h, PLANS, 18, r.buttons, 86, 34);
    place(h, KNOWN, 110, r.buttons, 80, 34);
}
impl Panel {
    pub(super) fn fetched(&mut self, text: String, done: bool) {
        self.fetching = !done;
        self.fetch_note = text;
        if let Some(e) = &self.settings {
            e.status(self.h, self.fetching, &self.fetch_note)
        }
    }
    pub(super) fn edit(&mut self) -> Res<()> {
        if self.settings.is_some() {
            return Ok(());
        }
        let h = self.h;
        for id in ASK..=ANSWER {
            show(ctrl(h, id), false)
        }
        label(combo(h, LIST)?, "Brains in order");
        for (id, s) in [(UP, "Up"), (DOWN, "Down"), (REMOVE, "Unlist")] {
            button(h, id, s)?;
        }
        let preset = combo(h, PRESET)?;
        label(preset, "Preset");
        for (name, _, _) in PRESETS {
            append(preset, name)
        }
        select(h, PRESET, 0);
        button(h, ADD, "&Add")?;
        button(h, NEAR, "Look nea&r me")?;
        for (i, (id, label)) in [
            (NAME, "&Name"),
            (URL, "Add&ress"),
            (MODEL, "&Model"),
            (KIND, "&Kind"),
            (KEY, "New key"),
            (HOTKEY, "S&hortcut"),
        ]
        .into_iter()
        .enumerate()
        {
            child(h, 50 + i as i32, w!("STATIC"), label, 0)?;
            if id == KEY {
                button(h, FETCH, "Get it")?;
            }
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
            w!("EDIT"),
            "",
            WS_TABSTOP.0 | WS_VSCROLL.0 | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
        )?;
        label(ctrl(h, NOTE), "Status");
        button(h, PLANS, "S&chedule")?;
        button(h, KNOWN, "Memor&y")?;
        button(h, BACK, "Cancel")?;
        button(h, TRY, "Save + &try")?;
        button(h, SAVE, "&Save")?;
        let editor = Editor {
            minds: self.config.minds.clone(),
            keys: vec![String::new(); self.config.minds.len()],
            index: 0,
        };
        editor.refresh(h);
        editor.status(h, self.fetching, &self.fetch_note);
        self.settings = Some(editor);
        self.theme(true);
        Ok(())
    }
    pub(super) fn leave_settings(&mut self) {
        if self.settings.take().is_none() {
            return;
        }
        for id in LIST..=LAST {
            unsafe {
                if let Ok(c) = GetDlgItem(Some(self.h), id) {
                    let _ = DestroyWindow(c);
                }
            }
        }
        self.layout();
        self.draw();
        focus(ctrl(self.h, if self.working { STOP } else { ASK }))
    }
    /// Adds the brain picked on the first page and presses its button. The answer is that brain when something is coming now.
    pub(super) fn start(&mut self, n: usize) -> Res<Option<Mind>> {
        self.added(n);
        let m = self.settings.as_ref().and_then(|e| e.minds.last().cloned());
        self.first = m.clone();
        if n == 0 && local::installed() {
            return self.arrived().map(|_| None);
        }
        if !self.fetching {
            self.change(FETCH)?;
        }
        focus(ctrl(self.h, FETCH));
        Ok(m)
    }
    /// The same for a company: all that is left to do is to paste the key.
    pub(super) fn key_for(&mut self, n: usize) -> Res<()> {
        self.added(n);
        set(ctrl(self.h, NOTE), "Paste your key under New key, then press Save + try. The key stays in Windows' own safe for passwords.");
        focus(ctrl(self.h, KEY));
        Ok(())
    }
    pub(super) fn look(&mut self) -> Res<()> {
        self.change(NEAR)
    }
    pub(super) fn keep(&mut self) -> Res<()> {
        self.change(SAVE)
    }
    fn added(&mut self, n: usize) {
        let h = self.h;
        if let Some(e) = &mut self.settings {
            select(h, PRESET, n);
            e.add(n);
            e.refresh(h);
            e.status(h, self.fetching, &self.fetch_note);
        }
        self.layout();
    }
    /// A model found near you becomes one of your brains, once you save.
    pub(super) fn take(&mut self, f: crate::near::Found, model: &str) {
        let h = self.h;
        let Some(e) = &mut self.settings else { return };
        e.read(h);
        e.index = e.minds.len();
        e.minds.push(f.mind(model, &e.minds));
        e.keys.push(String::new());
        e.refresh(h);
        e.status(h, self.fetching, &self.fetch_note);
        self.layout();
    }
    pub(super) fn change(&mut self, id: i32) -> Res<()> {
        let h = self.h;
        if id == BACK {
            self.first = None;
            self.leave_settings();
            return Ok(());
        }
        if id == PLANS {
            self.planned(ctrl(h, PLANS));
            return Ok(());
        }
        if id == KNOWN {
            self.known(ctrl(h, KNOWN));
            return Ok(());
        }
        if id == NEAR {
            set(ctrl(h, NOTE), "Looking on this PC, and on your own computers if you use Tailscale…");
            self.send(Order::Near);
            return Ok(());
        }
        let Some(e) = &mut self.settings else {
            return Ok(());
        };
        if id == FETCH && e.login().is_some() {
            e.read(h);
            let Some(m) = e.login().cloned() else { return Ok(()) };
            self.fetching = !self.fetching;
            self.fetch_note = if self.fetching { "Asking for the page to sign in…" } else { "Leaving off…" }.into();
            e.status(h, self.fetching, &self.fetch_note);
            self.send(if self.fetching { Order::SignIn(Box::new(m)) } else { Order::Unfetch });
            return Ok(());
        }
        if id == FETCH && e.private() {
            if self.fetching {
                self.send(Order::Unfetch)
            } else if local::installed() {
                if unsafe {
                    MessageBoxW(
                        Some(h),
                        w!("Remove the downloaded brain from this PC?"),
                        w!("Ronin"),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                    )
                } == IDYES
                {
                    self.send(Order::Drop)
                }
            } else {
                local::offer()?;
                self.fetching = true;
                self.fetch_note = "Starting the download…".into();
                e.status(h, true, &self.fetch_note);
                self.send(Order::Fetch)
            }
            return Ok(());
        }
        if !matches!(id, LIST | ADD | UP | DOWN | REMOVE | TRY | SAVE) {
            return Ok(());
        }
        e.read(h);
        let i = e.index;
        match id {
            LIST => e.index = current(h, LIST),
            ADD => e.add(current(h, PRESET)),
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
                    steps: self.config.steps,
                    pointer: self.config.pointer,
                    strong: self.config.strong.clone(),
                    phone: self.config.phone,
                    awake: self.config.awake,
                };
                let shell = WinShell::new();
                for (j, m) in config.minds.iter().enumerate() {
                    if m.name.is_empty()
                        || (!local::ours(m) && login::who(m).is_none() && (m.url.is_empty() || m.model.is_empty()))
                    {
                        return Err("Fill in the name, address and model.".into());
                    }
                    if config.minds[..j]
                        .iter()
                        .any(|v| v.name.eq_ignore_ascii_case(&m.name))
                    {
                        return Err("Give each brain its own name.".into());
                    }
                    if local::ours(m) || login::who(m).is_some() {
                        continue;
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
                    if !local::ours(m) && login::who(m).is_none() && !k.is_empty() {
                        shell.set_key(&m.name, Some(k))?
                    }
                }
                config.save().map_err(|_| "Cannot save settings.")?;
                if key.is_some() {
                    self.shortcut = key
                }
                e.keys.iter_mut().for_each(String::clear);
                set(ctrl(h, KEY), "");
                if !config.speak {
                    win::voice::hush()
                }
                self.config = config;
                self.send(Order::Reload);
                self.send(Order::Tidy);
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
        e.status(h, self.fetching, &self.fetch_note);
        self.layout();
        Ok(())
    }
}
