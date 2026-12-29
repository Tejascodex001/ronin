//! The settings, page by page, with the same words as on the Mac: what stands on each one, and what a click does. How it is drawn is up to panel/form.rs, so all of this can be tried on any computer.
use crate::address::{self, Place};
use crate::art::Sign;
use crate::config::{Asks, Config, Mind, Small, Strong};
use crate::desk::Shell;
use crate::engine::{Event, How as Look, Keeper, Linking, Order, State};
use crate::links::{self, known::{How, Known}, Wish};
use crate::near::Found;
use crate::phone::{link, reach, spaced, Mirror, Phone};
use crate::eyes;
use crate::sense::{self, News};
use crate::wire::Model;
use crate::switch::{self, Job};
use crate::t3::{self, Worker};
use crate::voice::{self, server, Pack};
use crate::{ear, learn, local, login, owner, quirks, terms, tools};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{mpsc::Sender, Arc};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Start,
    General,
    Brain,
    Phone,
    Safety,
    Voice,
    Words,
    Coding,
    Schedules,
    Connections,
    Memory,
}
use Page::*;
impl Page {
    const ALL: [Page; 11] = [Start, General, Brain, Page::Phone, Safety, Voice, Words, Coding, Schedules, Connections, Memory];
    pub fn name(self) -> &'static str {
        match self {
            Start => "Set up",
            General => "General",
            Brain => "Brain",
            Page::Phone => "Phone",
            Safety => "Safety",
            Voice => "Voice",
            Words => "Words",
            Coding => "Coding",
            Schedules => "Schedules",
            Connections => "Connections",
            Memory => "Memory",
        }
    }
    pub fn sign(self) -> Sign {
        match self {
            Start => Sign::Sparkles,
            General => Sign::Gear,
            Brain => Sign::Brain,
            Page::Phone => Sign::Phone,
            Safety => Sign::Hand,
            Voice => Sign::Wave,
            Words => Sign::Letters,
            Coding => Sign::Code,
            Schedules => Sign::Clock,
            Connections => Sign::Link,
            Memory => Sign::Book,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Tone {
    #[default]
    Plain,
    Quiet,
    Red,
    Green,
    Orange,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Mark {
    #[default]
    None,
    Dot(Tone),
    /// A disc with a tick in it.
    Done,
    Warn,
    Sign(Sign),
}
/// What you can type into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Name,
    Url,
    Key,
    Model,
    Login,
    /// What the page of the company shows when it can't hand it over by itself.
    Code,
    Shortcut,
    Word,
    Sounds,
    Client,
    Secret,
    Token,
    OwnName,
    OwnPlace,
    OwnKey,
    QuickUrl,
    QuickModel,
    QuickKey,
    VoiceUrl,
    VoiceName,
    VoiceModel,
    VoiceKey,
}
impl Slot {
    pub fn hidden(self) -> bool {
        matches!(self, Slot::Key | Slot::Secret | Slot::Token | Slot::OwnKey | Slot::QuickKey | Slot::VoiceKey)
    }
}
/// None in the place of an act: it can't be clicked now.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Switch(bool, Act),
    /// One of several, with its name.
    Radio(bool, String, Act),
    /// How far something is, from 0 to 1.
    Bar(f64),
    /// What is chosen, and all there is. A line without words parts them.
    Pick(String, Vec<(String, Option<Act>)>),
    /// The word on it, and what comes down from it.
    Menu(String, Vec<(String, Option<Act>)>),
    /// The same behind three dots.
    More(String, Vec<(String, Option<Act>)>),
    Field(Slot, String, String),
    Button(String, Option<Act>),
    /// The one that Enter presses.
    Main(String, Option<Act>),
    Icon(Sign, String, Option<Act>),
    Link(String, Act),
    Say(Mark, String, Tone),
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Row {
    pub mark: Mark,
    pub title: String,
    pub tone: Tone,
    pub note: String,
    /// One more line, in its own colour.
    pub more: String,
    pub how: Tone,
    /// At the left, instead of a title or behind it.
    pub left: Vec<Part>,
    pub right: Vec<Part>,
    /// It opens and shuts what stands under it.
    pub fold: Option<(bool, Act)>,
    /// It belongs to the row above, so no line parts them.
    pub joined: bool,
    pub bold: bool,
    /// The note is as large as on a page of its own, not as small as under a switch.
    pub wide: bool,
    /// What stands at the right is level with the title, also when the row is wide.
    pub level: bool,
    /// A picture for the camera of a phone, and the same to type.
    pub code: Option<(String, String)>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Group {
    pub head: String,
    pub rows: Vec<Row>,
    pub foot: String,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Get {
    Get,
    Leave,
    Drop,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Go(Page),
    Done,
    /// You were asked, and said yes.
    Sure(Box<Act>),
    Steps(bool),
    Pointer(f32),
    Corner,
    Startup(bool),
    Files(bool),
    Speak(bool),
    SpeakAll(bool),
    /// Where his voice comes from, and which one it is there.
    VoiceFrom(&'static str),
    VoiceIs(i32),
    Metal(bool),
    WindowsVoice(String),
    VoiceName(String),
    VoiceCheck,
    VoiceNoKey,
    HearIt,
    /// The voice model, and the small one that knows voices apart.
    Pack(Pack, Get),
    OnlyMe(bool),
    Read(bool),
    ForgetMe,
    Listen(bool),
    Hearing(Get),
    Newer,
    Update(Get),
    Updates(bool),
    News,
    /// The brain on this PC.
    Own(Get),
    Careful(String, Asks),
    Overdrive(bool),
    Strong(Job, Strong),
    Coder(String),
    CoderModel(String),
    Lend(bool),
    Teach,
    Unteach(String),
    Forget(String),
    Log,
    Ways,
    Reports,
    Run(u64),
    Halt(u64),
    Pause(u64, bool),
    Delete(u64),
    Phone(bool),
    Awake(bool),
    NewCode,
    EndCode,
    Part(String),
    Add,
    Look,
    Take(usize, String),
    Use(String, bool),
    Check(String),
    Change(String),
    Up(String),
    Down(String),
    Remove(String),
    Back,
    Choose(Box<Mind>),
    Try,
    List,
    Save,
    Model(String),
    Ask(Asks),
    More(bool),
    SignIn(login::Who),
    Again(String),
    /// The code for the sign-in was pasted.
    Code,
    LeaveOff,
    Copy(String),
    Open(String),
    Fold(String),
    Connect(&'static str),
    Own2(bool),
    ConnectOwn,
    LinkAgain(String),
    Allow(String),
    Disconnect(String),
    StopLink,
    Heard,
    /// The quick model: which one, getting ours, a file of yours, trying it.
    Quick(&'static str),
    QuickGet(Get),
    QuickFile,
    QuickTake(String),
    QuickLike(String),
    QuickModel(String),
    QuickTry,
    QuickStop,
    QuickNoKey,
    Eyes(Get),
    Sees(Option<bool>),
    Aims(bool),
    Mine(bool),
}
/// What only the panel can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Ask first, with this on the button, and then come back with the act.
    Sure(String, String, String, Act),
    Corner,
    Startup(bool),
    Files(bool),
    HearIt,
    /// Ask the voice server which voices it has.
    Voices,
    Pack(Pack, Get),
    /// Learn your voice, or leave that off.
    Read(bool),
    Hearing(Get),
    /// Look for a new version, fetch it, or leave that off.
    Look,
    Update(Get),
    Phone,
    Log,
    /// Pick a model file, and come back with it.
    Pick,
    /// The settings were changed.
    Kept,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    List,
    Pick,
    Edit,
}
#[derive(Clone, Debug, PartialEq)]
struct Light {
    ok: Option<bool>,
    text: String,
}
struct Company {
    name: &'static str,
    maker: &'static str,
    url: &'static str,
    keys: &'static str,
    about: &'static str,
}
const fn company(name: &'static str, maker: &'static str, url: &'static str, keys: &'static str, about: &'static str) -> Company {
    Company { name, maker, url, keys, about }
}
/// Well-known services, so nobody has to look up an address. Models are asked from the service itself, so nothing here gets old.
const COMPANIES: [Company; 9] = [
    company("OpenAI", "OpenAI", "https://api.openai.com/v1", "https://platform.openai.com/api-keys", ""),
    company("Anthropic", "Anthropic", "https://api.anthropic.com/v1", "https://platform.claude.com/settings/keys", ""),
    company("Google Gemini", "Google", "https://generativelanguage.googleapis.com/v1beta/openai", "https://aistudio.google.com/apikey", "Has a free level. Google may use what you send on the free level to improve its products."),
    company("OpenRouter", "OpenRouter", "https://openrouter.ai/api/v1", "https://openrouter.ai/settings/keys", "One key for the models of many companies."),
    company("DeepSeek", "DeepSeek", "https://api.deepseek.com/v1", "https://platform.deepseek.com/api_keys", ""),
    company("Mistral", "Mistral", "https://api.mistral.ai/v1", "https://console.mistral.ai/api-keys", ""),
    company("xAI Grok", "xAI", "https://api.x.ai/v1", "https://console.x.ai", ""),
    company("Groq", "Groq", "https://api.groq.com/openai/v1", "https://console.groq.com/keys", ""),
    company("Together", "Together AI", "https://api.together.xyz/v1", "https://api.together.ai/settings/api-keys", ""),
];
impl Company {
    fn of(m: &Mind) -> Option<&'static Company> {
        let h = address::host(&m.url);
        COMPANIES.iter().find(|c| address::host(c.url) == h)
    }
    fn mind(&self) -> Mind {
        Mind { name: self.name.into(), url: self.url.into(), kind: if self.name == "Anthropic" { "anthropic" } else { "openai" }.into(), aims: self.name == "Anthropic", ..Default::default() }
    }
}
fn maker(m: &Mind) -> &str {
    match login::who(m) {
        Some(login::Who::Claude) => "Anthropic",
        Some(_) => "OpenAI",
        None => Company::of(m).map_or("", |c| c.maker),
    }
}
/// "Work · Anthropic", unless the name says it already.
fn by(m: &Mind) -> String {
    let k = maker(m).split(' ').next().unwrap_or("").to_lowercase();
    if k.is_empty() || m.name.to_lowercase().contains(&k) { m.name.clone() } else { format!("{} · {}", m.name, maker(m)) }
}
fn about(m: &Mind) -> String {
    let model = if m.model.is_empty() { "The usual model" } else { &m.model };
    let place = match () {
        _ if login::who(m).is_some() => "your login",
        _ if local::ours(m) => "on this PC",
        _ if quirks::here(m) => "on this PC",
        _ if quirks::yours(m) => "your own server",
        _ => "with a key",
    };
    format!("{model} · {place}")
}
/// Where your words go.
fn goes(m: &Mind) -> String {
    match () {
        _ if local::ours(m) => "Everything stays on this PC: what you say, what is on the screen, and the thinking.".into(),
        _ if login::who(m).is_none() && quirks::here(m) => "Stays on this PC.".into(),
        _ if login::who(m).is_none() && quirks::yours(m) => "What you say and what Ronin reads for you goes to your own server, and to no company.".into(),
        _ if maker(m) == "OpenRouter" => "What you say and what Ronin reads for you goes to OpenRouter, which passes it on to the company that runs the model.".into(),
        _ if maker(m).is_empty() => format!("What you say and what Ronin reads for you goes to {}.", Some(address::host(&m.url)).filter(|h| !h.is_empty()).unwrap_or("that server".into())),
        _ => format!("What you say and what Ronin reads for you goes to {} under your account there.", maker(m)),
    }
}
/// "ctrl+alt+space" as it stands on the keys.
pub fn keys(s: &str) -> String {
    let up = |p: &str| p.trim().chars().take(1).flat_map(char::to_uppercase).chain(p.trim().chars().skip(1)).collect::<String>();
    s.split('+').map(up).collect::<Vec<_>>().join("+")
}
/// The same words are used on his card, where they have to say where to go. Here you are there already.
fn here(t: &str) -> String {
    t.replace(" in Settings, Brain", "")
}
fn row(title: impl Into<String>, note: impl Into<String>) -> Row {
    Row { title: title.into(), note: note.into(), ..Default::default() }
}
fn going(t: &str, x: f64, stop: Act) -> Row {
    row(t, "").with(Part::Bar(x)).with(button("Stop", stop))
}
fn quiet(t: impl Into<String>) -> Row {
    Row { title: t.into(), tone: Tone::Quiet, ..Default::default() }
}
fn red(t: impl Into<String>) -> Row {
    Row { more: t.into(), how: Tone::Red, ..Default::default() }
}
fn button(t: &str, a: Act) -> Part {
    Part::Button(t.into(), Some(a))
}
fn when(t: &str, on: bool, a: Act) -> Part {
    Part::Button(t.into(), on.then_some(a))
}
impl Row {
    fn with(mut self, p: Part) -> Row {
        self.right.push(p);
        self
    }
    fn on(self, on: bool, a: impl Fn(bool) -> Act) -> Row {
        self.with(Part::Switch(on, a(!on)))
    }
    fn level(self) -> Row {
        Row { level: true, ..self }
    }
    fn wide(self) -> Row {
        Row { wide: true, ..self }
    }
    fn mark(self, mark: Mark) -> Row {
        Row { mark, ..self }
    }
    fn joined(self) -> Row {
        Row { joined: true, ..self }
    }
}
fn group(head: &str, rows: Vec<Row>, foot: &str) -> Group {
    Group { head: head.into(), rows, foot: foot.into() }
}
/// What else the pages have to know, and the panel finds out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rest {
    /// A new version, how far its download is, and whether he is looking for one.
    pub new: Option<crate::update::New>,
    pub coming: Option<f64>,
    pub looking: bool,
    pub newest: bool,
    /// He is working, so this is no time to start again.
    pub busy: bool,
    /// How far the download of his hearing is.
    pub hearing: Option<String>,
    pub files: bool,
    /// How far the download of a voice model is.
    pub pack: Option<(Pack, f64)>,
    /// How far you are with reading out loud.
    pub read: Option<f64>,
    /// The voices of Windows, and those of your own server.
    pub voices: Vec<(String, String)>,
    pub named: Vec<String>,
    pub voiced: String,
    /// What went wrong with the last switch, and on which page.
    pub trouble: Option<(&'static str, String)>,
}
struct Code {
    text: String,
    until: Instant,
    /// How many phones there were. One more: it worked.
    had: usize,
}
enum Coming {
    Own,
    /// This login, and whether it is a new one.
    Login(Mind, bool),
}
/// What goes on with the quick model.
#[derive(Clone, Debug, PartialEq, Default)]
struct Quick {
    part: Option<f64>,
    trouble: String,
    trying: Option<f64>,
    verdict: Option<(bool, String)>,
    models: Vec<String>,
}
/// What a service is being connected, or how it ended.
#[derive(Clone, Debug, PartialEq)]
struct Tie {
    id: u64,
    name: String,
    over: Option<(bool, String)>,
}
pub struct Pages {
    pub page: Page,
    pub config: Config,
    pub rest: Rest,
    pub plans: Option<Arc<Keeper>>,
    pub phones: Option<Arc<Mirror>>,
    /// The demo has no Tailscale, so it takes this PC for the phone.
    pub demo: bool,
    orders: Sender<Order>,
    shell: Arc<dyn Shell>,
    typed: HashMap<Slot, String>,
    step: Step,
    /// The one being changed, before it is saved, and which one it was.
    mind: Mind,
    was: Option<String>,
    locked: bool,
    models: Vec<Model>,
    word: Option<Light>,
    busy: Option<Look>,
    saving: bool,
    more: bool,
    lights: HashMap<String, Light>,
    found: Option<Vec<Found>>,
    looking: bool,
    coming: Option<Coming>,
    note: String,
    trouble: String,
    code: Option<Code>,
    fresh: Option<String>,
    wrong: String,
    open: Option<&'static str>,
    program: bool,
    tie: Option<Tie>,
    quick: Quick,
    /// How far the download of the sharp eyes is, and what went wrong with it.
    eyes: (Option<f64>, String),
    /// Who can do a job in T3 Code. None: it isn't on this PC.
    pub workers: Option<Vec<Worker>>,
}
impl Pages {
    pub fn new(config: Config, orders: Sender<Order>, shell: Arc<dyn Shell>) -> Pages {
        let page = if config.welcomed { General } else { Start };
        Pages {
            page, config, rest: Rest::default(), plans: None, phones: None, demo: false, orders, shell, typed: HashMap::new(), step: Step::List, mind: Mind::default(), was: None, locked: false, models: vec![], word: None, busy: None, saving: false, more: false,
            lights: HashMap::new(), found: None, looking: false, coming: None, note: String::new(), trouble: String::new(), code: None, fresh: None, wrong: String::new(), open: None, program: false, tie: None, quick: Quick::default(), eyes: Default::default(), workers: None,
        }
    }
    pub fn list(&self) -> Vec<Page> {
        Page::ALL.into_iter().filter(|p| *p != Start || !self.config.welcomed || self.page == Start).collect()
    }
    /// The window opens, so what may have changed since is looked at again.
    pub fn begin(&mut self) {
        self.page = if self.config.welcomed { General } else { Start };
        self.step = Step::List;
        self.typed.clear();
        self.typed.insert(Slot::Shortcut, keys(&self.config.hotkey));
        self.typed.insert(Slot::QuickUrl, self.config.small.url.clone());
        self.typed.insert(Slot::QuickModel, self.config.small.model.clone());
        self.typed.insert(Slot::VoiceUrl, self.config.voice_url.clone());
        self.typed.insert(Slot::VoiceName, self.config.voice_name.clone());
        self.typed.insert(Slot::VoiceModel, self.config.voice_model.clone());
        (self.rest.voiced, self.rest.named) = Default::default();
        self.rest.trouble = None;
        self.lights.clear();
        self.workers = t3::here().then(t3::workers);
    }
    pub fn turn(&mut self, p: Page) {
        self.page = p;
        self.step = Step::List;
        self.wrong.clear();
        if p == Brain {
            for m in self.config.minds.clone().iter().filter(|m| !m.off || login::who(m).is_some()) {
                if !self.lights.contains_key(&m.name) {
                    self.send(Order::Check { mind: Box::new(m.clone()), key: None, how: Look::Knock });
                }
            }
        }
    }
    fn send(&self, o: Order) {
        let _ = self.orders.send(o);
    }
    fn at(&self, s: Slot) -> &str {
        self.typed.get(&s).map_or("", |t| t.trim())
    }
    fn field(&self, s: Slot, hint: &str) -> Part {
        Part::Field(s, self.typed.get(&s).cloned().unwrap_or_default(), hint.into())
    }
    pub fn typed(&self, s: Slot) -> String {
        self.at(s).into()
    }
    /// Something was typed. True: it is a setting.
    pub fn write(&mut self, s: Slot, t: &str) -> bool {
        let was = self.config.clone();
        match s {
            Slot::VoiceUrl => self.config.voice_url = t.trim().into(),
            Slot::VoiceName => self.config.voice_name = t.trim().into(),
            Slot::VoiceModel => self.config.voice_model = t.trim().into(),
            Slot::QuickUrl => (self.config.small.url, self.config.small.sure) = (t.trim().into(), 0.0),
            Slot::QuickModel => (self.config.small.model, self.config.small.sure) = (t.trim().into(), 0.0),
            Slot::Name => self.mind.name = t.into(),
            Slot::Url => self.mind.url = t.into(),
            Slot::Model => self.mind.model = t.into(),
            _ => {}
        }
        self.typed.insert(s, t.into());
        if was.small != self.config.small {
            self.quick.verdict = None;
        }
        was != self.config
    }
    pub fn view(&self) -> Vec<Group> {
        match self.page {
            Start => self.start(),
            General => self.general(),
            Brain => match self.step {
                Step::List => self.brains(),
                Step::Pick => self.pick(),
                Step::Edit => self.edit(),
            },
            Page::Phone => self.phone(),
            Safety => self.safety(),
            Voice => self.voice(),
            Words => self.words(),
            Coding => self.coding(),
            Schedules => self.schedules(),
            Connections => self.connections(),
            Memory => self.memory(),
        }
    }
    fn trouble(&self, of: &str) -> Option<Row> {
        self.rest.trouble.as_ref().filter(|t| t.0 == of).map(|t| red(&*t.1))
    }

    // The pages.

    fn start(&self) -> Vec<Group> {
        let part = |t: &str, about: String, ok: bool, to: Page| Row { mark: if ok { Mark::Done } else { Mark::Sign(Sign::Ring) }, tone: if ok { Tone::Plain } else { Tone::Quiet }, ..row(t, about).with(button(if ok { "Change…" } else { "Choose…" }, Act::Go(to))) };
        let none = self.config.minds.is_empty();
        let brains = if none { "Understands you and does the work. A login you have, a key, or a model of your own.".into() } else { self.config.minds.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ") };
        let mut l = vec![group("", vec![
            Row { bold: true, ..row("Welcome. You choose what Ronin runs on.", "Each part can be changed at any time. Only a brain is needed.").wide() },
            part("1. Brain", brains, !none, Brain),
            part("2. Voice and ears", if self.config.speak { "He speaks. The voice can be his, one of this PC or your own server's." } else { "He listens on this PC and answers in writing. He can also speak, with the voice you like." }.into(), true, Voice),
        ], "")];
        if let Some(w) = &self.workers {
            l[0].rows.push(part("3. Coding", if w.is_empty() { "Not needed. With T3 Code he can hand big jobs to Claude, ChatGPT and others." } else { "Big jobs go to the programs you have in T3 Code." }.into(), !w.is_empty(), Coding));
        }
        l.push(self.everyday());
        l.push(self.sharp());
        l.extend(self.own());
        l.push(self.ears());
        l.push(group("", vec![quiet(if none { "Without a brain he only does simple things.".to_string() } else { format!("Tap {} to open him.", keys(&self.config.hotkey)) }).with(Part::Main("Done".into(), Some(Act::Done)))], ""));
        l
    }
    fn general(&self) -> Vec<Group> {
        let c = &self.config;
        let speeds = [("Quick", 0.5), ("Normal", 1.0), ("Slow", 2.0)];
        let mut options: Vec<(String, Option<Act>)> = speeds.iter().map(|s| (s.0.to_string(), Some(Act::Pointer(s.1)))).collect();
        options.extend([(String::new(), None), ("Off".into(), Some(Act::Pointer(0.0)))]);
        let speed = speeds.iter().find(|s| s.1 == c.pointer).map_or(if c.pointer > 0.0 { "Normal" } else { "Off" }, |s| s.0);
        let mut starting = vec![row("Open Ronin when I log in", "").on(c.startup, Act::Startup)];
        starting.extend(self.trouble("startup"));
        let k = keys(&c.hotkey);
        starting.push(row("Open, stop or close him", "").with(Part::Say(Mark::None, format!("Tap {k}"), Tone::Quiet)));
        starting.push(row("Talk to him", "").with(Part::Say(Mark::None, format!("Hold {k}"), Tone::Quiet)));
        starting.push(row("Shortcut", "").with(self.field(Slot::Shortcut, "Ctrl+Alt+Space")));
        starting.extend(self.trouble("shortcut"));
        let mut files = vec![row("\"Ask Ronin\" in the menu of files", "Right-click a file or folder and ask about it. On Windows 11 it stands under \"Show more options\".").on(self.rest.files, Act::Files)];
        files.extend(self.trouble("files"));
        let mut l = vec![
            group("On screen", vec![
                row("Show the steps while he works", "The small lines such as \"Running a command\". Questions and answers always show.").on(c.steps, Act::Steps),
                row("Ronin's own pointer", "Shows where he goes before he taps. Your own pointer stays free.").with(Part::Pick(speed.into(), options)),
                row("His place on screen", "").with(when("Back to the corner", c.spot.is_some(), Act::Corner)),
            ], ""),
            group("Starting", starting, ""),
            self.updates(),
            self.everyday(),
            self.sharp(),
            group("Files", files, ""),
        ];
        l.extend(self.own());
        let mut lend = vec![row("Let other agents use my PC through him", "Claude Code, Codex and others get his eyes and hands: see a window, click, type, point.").on(c.lend, Act::Lend)];
        if let Some(cmd) = crate::lend::command().filter(|_| c.lend) {
            lend.extend([("Claude Code", "claude mcp add --scope user ronin -- "), ("Codex", "codex mcp add ronin -- "), ("Others: this command", "")].map(|(n, t)| row(n, "").with(button("Copy", Act::Copy(format!("{t}{cmd}"))))));
        }
        l.push(group("Other agents", lend, "Each one needs your Yes when it starts and for every app, and he asks before anything is sent, bought or deleted, in Overdrive too. Your own requests come first, and Esc twice stops them. What they see goes to the company behind that agent."));
        l
    }
    /// Which version this is, and the way to the next one.
    fn updates(&self) -> Group {
        let (r, mine) = (&self.rest, crate::update::MINE);
        let mut l = vec![match (&r.new, r.coming) {
            (Some(n), Some(x)) => going(&format!("Getting Ronin {}", n.version), x, Act::Update(Get::Leave)),
            (Some(n), None) => row(format!("Ronin {} is here", n.version), if r.busy { "He is working. Update when he is done.".into() } else { format!("You have {mine}. He fetches it and starts again.") }).with(button("What's new", Act::News)).with(when("Update now", !r.busy, Act::Update(Get::Get))),
            _ => row(format!("Ronin {mine}"), if r.newest { "This is the newest version." } else { "" }).with(when("Look now", !r.looking, Act::Newer)),
        }];
        l.extend(self.trouble("update"));
        l.push(row("Look for new versions", "Once a day. He asks GitHub for the list of versions and tells it nothing about you.").on(self.config.updates, Act::Updates));
        group("Updates", l, "Nothing is changed before you click. He makes sure that a new version comes from the maker of Ronin. Your settings stay.")
    }
    /// Which small model understands everyday words. Ours, a file of yours, any server, or none.
    fn everyday(&self) -> Group {
        let (c, q) = (&self.config.small, &self.quick);
        let from = if c.from.is_empty() { "off" } else { &c.from };
        let mut l = vec![row("Quick model", "Understands \"the screen hurts my eyes\" or \"let the third Claude answer\" at once, instead of asking a brain.")];
        for (id, t) in [("ours", "Recommended: Ronin Quick, 640 MB, on this PC"), ("file", "A model file of my own"), ("server", "A server, mine or online"), ("off", "None")] {
            l.push(Row { left: vec![Part::Radio(from == id, t.into(), Act::Quick(id))], ..Row::default().joined() });
        }
        let tried = |l: &mut Vec<Row>| {
            if let Some(x) = q.trying {
                return l.push(going("Trying it with sentences I know", x, Act::QuickStop));
            }
            let mut r = match &q.verdict {
                Some((ok, t)) => Row { more: t.clone(), how: if *ok { Tone::Quiet } else { Tone::Red }, ..Default::default() },
                None if c.sure > 0.0 => Row { tone: Tone::Green, ..row("In use", "").mark(Mark::Done) },
                None => Row { more: "Not in use yet. I try it first, with 94 sentences I know.".into(), how: Tone::Quiet, ..Default::default() },
            };
            if from == "server" && sense::key(&*self.shell, &c.url).is_some() {
                r = r.with(button("Remove key", Act::QuickNoKey));
            }
            l.push(r.with(when("Try it", from != "server" || !c.url.is_empty(), Act::QuickTry)));
        };
        match from {
            "ours" => {
                l.push(match q.part {
                    _ if sense::here() => Row { tone: Tone::Green, ..row("Ready", "Ronin Quick, runs on this PC only. It knows English.") }.mark(Mark::Done).with(button("Delete the file", Act::QuickGet(Get::Drop))),
                    Some(x) => going("Getting it", x, Act::QuickGet(Get::Leave)),
                    None => row("Ronin Quick", "Trained for Ronin, in English. Free, runs on this PC only, and what you say stays here.").with(button("Get it, 640 MB", Act::QuickGet(Get::Get))),
                });
                if !q.trouble.is_empty() {
                    l.push(red(&*q.trouble));
                }
            }
            "file" => {
                let name = std::path::Path::new(&c.file).file_name().map_or("No file yet".into(), |n| n.to_string_lossy().into_owned());
                l.push(row(name, "A GGUF file: a decision model, or a small chat model. It runs on this PC, without internet.").with(when(if c.file.is_empty() { "Choose…" } else { "Choose another…" }, q.trying.is_none(), Act::QuickFile)));
                if !c.file.is_empty() {
                    tried(&mut l);
                }
            }
            "server" => {
                let have: Vec<_> = self.config.minds.iter().filter(|m| address::tidy(&m.url).is_some() && login::who(m).is_none() && !local::ours(m)).map(|m| (m.name.clone(), Some(Act::QuickLike(m.name.clone())))).collect();
                if !have.is_empty() {
                    l.push(row("Same server as a brain", "").with(Part::Menu("Pick one".into(), have)));
                }
                l.push(row("Address", "").with(self.field(Slot::QuickUrl, "http://localhost:11434 or https://…")));
                l.push(if q.models.len() > 1 {
                    let now = if c.model.is_empty() { "Pick one" } else { &c.model };
                    row("Model", "").with(Part::Pick(now.into(), q.models.iter().map(|m| (m.clone(), Some(Act::QuickModel(m.clone())))).collect()))
                } else {
                    row("Model", "").with(self.field(Slot::QuickModel, "Empty: I look for it"))
                });
                l.push(row("Key", "").with(self.field(Slot::QuickKey, if sense::key(&*self.shell, &c.url).is_some() { "Saved on this PC" } else { "Only if the server needs one" })));
                tried(&mut l);
                if address::place(&c.url) == Some(address::Place::Outside) {
                    l.push(Row { more: "This server is not yours, as far as I can see. Every short sentence goes there first.".into(), how: Tone::Orange, ..Default::default() });
                }
            }
            _ => {}
        }
        group("Everyday words", l, "Nothing comes with Ronin: you decide. It may change the sound, the music, the screen light and which brain answers, nothing else. Everything it isn't sure about goes to the brain.")
    }
    /// The model that finds things by their looks. Yours to get or leave.
    fn sharp(&self) -> Group {
        let mut l = vec![match self.eyes.0 {
            _ if eyes::here() && self.eyes.0.is_none() => Row { tone: Tone::Green, ..row("Ready", "Holo 3.1 4B, runs on this PC only.") }.mark(Mark::Done).with(button("Delete the files", Act::Eyes(Get::Drop))),
            Some(x) => going("Getting it", x, Act::Eyes(Get::Leave)),
            None => row("Holo 3.1 4B", "Free. Pictures of your windows stay on this PC.").with(button("Get it, 3.4 GB", Act::Eyes(Get::Get))),
        }];
        if !self.eyes.1.is_empty() {
            l.push(red(&*self.eyes.1));
        }
        group("Sharp eyes", l, "Finds buttons that have no name: tools in a photo app, clips in a video, spots in a drawing. Takes about 4 GB of memory while he uses it, and gives it back after two quiet minutes. Without a graphics card he needs much longer for each look.")
    }
    fn try_quick(&mut self) {
        let c = self.config.small.clone();
        let mut key = String::new();
        if c.from == "server" {
            if let Some(k) = self.typed.get(&Slot::QuickKey).map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) {
                if let Err(e) = sense::set_key(&*self.shell, &c.url, &k) {
                    return self.quick.verdict = Some((false, e));
                }
                self.typed.remove(&Slot::QuickKey);
            }
            key = sense::key(&*self.shell, &c.url).unwrap_or_default();
        }
        (self.quick.trying, self.quick.verdict) = (Some(0.0), None);
        self.send(Order::Small(sense::Do::Check(Box::new(c), key)));
    }
    /// Another quick model. It isn't used before it was tried.
    fn quick(&mut self, d: &mut Vec<Deed>, s: Small) {
        self.send(Order::Small(sense::Do::Stop));
        (self.quick.verdict, self.quick.trying) = (None, None);
        self.typed.insert(Slot::QuickUrl, s.url.clone());
        self.typed.insert(Slot::QuickModel, s.model.clone());
        self.keep(d, |c| c.small = Small { sure: 0.0, ..s });
    }
    /// The free brain on this PC, with its download.
    fn own(&self) -> Option<Group> {
        let ready = || Row { tone: Tone::Green, ..row("Ready", "Runs on this PC only.") }.mark(Mark::Done);
        let r = match local::offer() {
            _ if matches!(self.coming, Some(Coming::Own)) => row("Getting it", &*self.note).with(button("Stop", Act::Own(Get::Leave))),
            _ if local::installed() => ready().with(button("Delete the files", Act::Own(Get::Drop))),
            Ok(size) => row(local::mind().model, "Free. What you say and what is on your screen stay on this PC.").with(when(&format!("Get it, {size}"), self.coming.is_none(), Act::Own(Get::Get))),
            Err(_) => return None,
        };
        let mut rows = vec![r];
        if !self.trouble.is_empty() {
            rows.push(red(&*self.trouble));
        }
        Some(group("A brain on this PC", rows, "Thinks without a company and without the internet. It is good for questions and short jobs, and often fails at jobs with many steps; for those take a bigger brain."))
    }
    fn ears(&self) -> Group {
        let r = match &self.rest.hearing {
            Some(far) => row("Getting it", &**far).with(button("Stop", Act::Hearing(Get::Leave))),
            None if ear::here() => Row { tone: Tone::Green, ..row("Ready", format!("{}, runs on this PC only.", ear::name())) }.mark(Mark::Done).with(button("Delete the files", Act::Hearing(Get::Drop))),
            None => row(ear::name(), "Free. Your voice stays on this PC.").with(button(&format!("Get it, {}", ear::size()), Act::Hearing(Get::Get))),
        };
        // Who has the small one may have the good one as well.
        let more = (self.rest.hearing.is_none() && ear::here() && !ear::best() && ear::strong()).then(|| row("Parakeet Ultra", "Hears you better, above all in a noisy room.").with(button(&format!("Get it, {}", ear::size()), Act::Hearing(Get::Get))));
        let foot = if ear::best() || ear::strong() { " Takes about 1.3 GB of memory while he listens, and gives it back after ten quiet minutes. Made by Moondream and NVIDIA." } else { "" };
        group("His hearing", [Some(r), more, self.trouble("hearing")].into_iter().flatten().collect(), &format!("Turns your speech into text. Then hold {} and talk.{foot}", keys(&self.config.hotkey)))
    }
    fn safety(&self) -> Vec<Group> {
        let mut l: Vec<Row> = self.config.minds.iter().map(|m| row(format!("While {} answers", m.name), "").with(asks(m.ask, |v| Act::Careful(m.name.clone(), v)))).collect();
        if l.is_empty() {
            l.push(quiet("Pick a brain first, on the Brain page."));
        }
        let on = self.config.overdrive;
        let foot = if on { "On, at your own risk. The settings below don't count while it is on. He still never shuts down or restarts the PC, erases a disk, or deletes Windows or a whole main folder such as Documents." } else { "For when his questions are in your way. Commands, files, apps, passwords, sending and buying: all without a question, at your own risk." };
        vec![group("", vec![row("Overdrive", "He asks nothing and does everything you say.").on(on, Act::Overdrive)], foot), group("Ask me before he acts", l, "Each brain has its own setting. For one that belongs to a company, asking for serious things is a good start.\n\nSerious things: deleting, sending, buying, replacing files, and commands that change something.\n\nEven with Never, he asks before a serious thing you did not ask for, once he has read a page, mail or file.\n\nWhatever you pick, he always asks before opening a port, sending files away or running code straight from the internet. He never runs commands that could damage Windows, weaken its security or read your passwords.\n\nHe never opens password apps, and only reads your terminal windows.")]
    }
    fn voice(&self) -> Vec<Group> {
        let c = &self.config;
        let pick = |l: &[(&str, Act)], now: &str| Part::Pick(now.into(), l.iter().map(|x| (x.0.into(), Some(x.1.clone()))).collect());
        let what = ["Only the short result", "Everything he writes"];
        let says = Part::Pick(what[c.speak_all as usize].into(), if c.speak { what.iter().enumerate().map(|(i, t)| (t.to_string(), Some(Act::SpeakAll(i == 1)))).collect() } else { vec![] });
        let from = [("Ronin (built in)", "ronin"), ("This PC", "windows"), ("My own voice server", "server")];
        let mut l = vec![row("Voice from", "").with(pick(&from.map(|f| (f.0, Act::VoiceFrom(f.1))), from.iter().find(|f| f.1 == c.voice_from).map_or("", |f| f.0)))];
        let mut foot = "";
        match &*c.voice_from {
            "windows" => {
                let usual = (String::new(), "The usual one".to_string());
                let all: Vec<_> = std::iter::once(&usual).chain(&self.rest.voices).collect();
                let now = all.iter().find(|v| v.0 == c.windows_voice).map_or(&usual.1, |v| &v.1);
                l.push(row("Voice", "").with(Part::Pick(now.clone(), all.iter().map(|v| (v.1.clone(), Some(Act::WindowsVoice(v.0.clone())))).collect())));
            }
            "server" => {
                foot = "Any server that works like OpenAI's speech service will do, such as Svara. What he says is sent to it. If it doesn't answer, he uses the built-in voice.";
                l.push(row("Address", "").with(self.field(Slot::VoiceUrl, "https://… or 192.168.1.20:8080")));
                l.push(if self.rest.named.is_empty() {
                    row("Voice name", "").with(self.field(Slot::VoiceName, "en_female"))
                } else {
                    let now = if c.voice_name.is_empty() { "Pick one" } else { &c.voice_name };
                    row("Voice", "").with(Part::Pick(now.into(), self.rest.named.iter().map(|n| (n.clone(), Some(Act::VoiceName(n.clone())))).collect()))
                });
                l.push(row("Model", "").with(self.field(Slot::VoiceModel, "Only if your server needs it")));
                let has = server::has_key(&*self.shell, &c.voice_url);
                l.push(row("Key", "").with(self.field(Slot::VoiceKey, if has { "Saved in the Credential Manager" } else { "Only if your server needs it" })));
                let mut r = quiet(&*self.rest.voiced);
                if has {
                    r = r.with(button("Remove key", Act::VoiceNoKey))
                }
                l.push(r.with(button("Check", Act::VoiceCheck)));
            }
            _ => {
                if !Pack::Ronin.here() {
                    l.push(self.pack(Pack::Ronin, "His voice", "Until it is on this PC, he speaks with the voice of Windows."));
                }
                l.push(row("Voice", "").with(pick(&voice::VOICES.map(|v| (v.1, Act::VoiceIs(v.0))), voice::VOICES.iter().find(|v| v.0 == c.voice).map_or("", |v| v.1))));
                l.push(row("Metallic edge", "").on(c.metallic, Act::Metal));
            }
        }
        l.push(row("Try it", "").with(button("Hear it", Act::HearIt)));
        l.extend(self.trouble("voice"));
        vec![
            group("Speaking", vec![row("Speak answers out loud", "Off: he only writes, and the voice takes up no memory.").on(c.speak, Act::Speak), row("What he says", "").with(says)], ""),
            group("His voice", l, foot),
            group("Listening", vec![row("Microphone on when I open him", "").on(c.listen, Act::Listen)], "Hands-free, he hears everything said near the PC until you close him, and shows answers instead of speaking. Speech is turned into text on this PC."),
            self.ears(),
            self.only(),
        ]
    }
    /// A model that has to be fetched first.
    fn pack(&self, p: Pack, title: &str, note: &str) -> Row {
        match self.rest.pack {
            Some((q, x)) if p == q => going(title, x, Act::Pack(p, Get::Leave)),
            on => row(title, note).with(when(&format!("Get it, {}", p.size()), on.is_none(), Act::Pack(p, Get::Get))),
        }
    }
    /// "Only my voice": he learns it here, once.
    fn only(&self) -> Group {
        let known = owner::known();
        let mut l = vec![];
        if known {
            l.push(row("Listen only to me", "Hands-free, he leaves alone what others and the TV say.").on(self.config.only_me, Act::OnlyMe));
        }
        let note = if known { "He knows it." } else { "Read a few lines out loud, about 15 seconds." };
        if let Some(x) = self.rest.read {
            l.push(row("Read this out loud", "").with(Part::Bar(x)).with(button("Cancel", Act::Read(false))));
            l.push(row(owner::READ, "").joined());
        } else {
            let mut r = if Pack::Owner.here() { row("Your voice", note).with(button(if known { "Learn it again" } else { "Learn my voice" }, Act::Read(true))) } else { self.pack(Pack::Owner, "Your voice", note) };
            if known {
                r = r.with(button("Forget it", Act::ForgetMe))
            }
            l.push(r);
        }
        l.extend(self.trouble("owner"));
        group("Only my voice", l, "This keeps other people out of the way, but it is no lock: a recording of you can get through. \"Stop\" works for everybody. With the keys held down he listens to whoever speaks. What he learns are numbers, not sound, and they stay on this PC.")
    }
    fn keep_voice_key(&mut self) {
        let k = self.at(Slot::VoiceKey).to_string();
        if k.is_empty() || server::base(&self.config.voice_url).is_err() {
            return;
        }
        match server::set_key(&*self.shell, &self.config.voice_url, &k) {
            Ok(()) => { self.typed.remove(&Slot::VoiceKey); }
            Err(e) => self.rest.voiced = e,
        }
    }
    /// What the voice server answered.
    pub fn voices(&mut self, r: Result<Vec<String>, String>) -> Vec<Deed> {
        let mut d = vec![];
        match r {
            Ok(l) => {
                self.rest.voiced = format!("Connected, {} voices", l.len());
                if !l.contains(&self.config.voice_name) {
                    let n = l.iter().find(|n| n.starts_with("en")).or(l.first()).cloned().unwrap_or_default();
                    self.keep(&mut d, |c| c.voice_name = n)
                }
                self.rest.named = l;
            }
            Err(e) => (self.rest.voiced, self.rest.named) = (e, vec![]),
        }
        d
    }
    fn words(&self) -> Vec<Group> {
        let mut add = Row { more: self.wrong.clone(), how: Tone::Red, ..Default::default() };
        add.right.push(when("Add", !self.at(Slot::Word).is_empty(), Act::Teach));
        let mut l: Vec<Row> = terms::all().iter().map(|w| row(&*w.write, if w.heard.is_empty() { String::new() } else { format!("Sounds like {}", w.heard.join(", ")) }).wide().level().with(Part::Icon(Sign::Bin, format!("Remove {}", w.write), Some(Act::Unteach(w.write.clone()))))).collect();
        if l.is_empty() {
            l.push(quiet("No words yet."));
        }
        vec![
            group("Teach him a word", vec![row("Word", "").with(self.field(Slot::Word, "Kubernetes")), row("Sounds like", "").with(self.field(Slot::Sounds, "cooper netties (you can leave this empty)")), add], "For names and terms he keeps mishearing. You can also just tell him: \"when I say cooper netties, write Kubernetes\"."),
            group("Your words", l, ""),
        ]
    }
    fn coding(&self) -> Vec<Group> {
        let doors = switch::doors(&self.config);
        let (ask, same) = ("Ask me once", "The same brain as everything else");
        let done = |title: &str, job: Job| {
            let now = match job.who(&self.config) {
                Strong::Ask => ask.into(),
                Strong::Never => same.into(),
                Strong::One { name, model } => doors.iter().find(|d| d.1.name == *name && d.1.model == *model).map_or(name.clone(), |d| d.0.clone()),
            };
            let mut l = vec![(ask.to_string(), Some(Act::Strong(job, Strong::Ask)))];
            l.extend(doors.iter().map(|(t, m)| (t.clone(), Some(Act::Strong(job, Strong::One { name: m.name.clone(), model: m.model.clone() })))));
            l.push((same.into(), Some(Act::Strong(job, Strong::Never))));
            row(title, "").with(Part::Pick(now, l))
        };
        let mut all = vec![group("Programming and long jobs", vec![done("Coding is done by", Job::Code), done("Long jobs are done by", Job::Long)], "Your first brain in the list does everything else. When a job is programming, is long or gets stuck, he recommends a stronger brain, asks you once and remembers it. You can always say \"switch to Claude 2\" or \"use DeepSeek for this\".")];
        if let Some(l) = &self.workers {
            all.push(group("New threads in T3 Code", self.threads(l), "Big coding jobs go to T3 Code. Everything you set up there can do them: Claude, ChatGPT, Antigravity, Grok, OpenCode and more. An existing thread keeps its own. Ronin always asks which project and thread, and with \"Ask me\" also who does it; the one here is for when he doesn't ask."));
        }
        all
    }
    fn threads(&self, l: &[Worker]) -> Vec<Row> {
        if l.is_empty() {
            return vec![quiet("Nothing is signed in in T3 Code yet.")];
        }
        let c = &self.config;
        let who = l.iter().find(|w| w.id == c.coder);
        let mut from: Vec<(String, Option<Act>)> = l.iter().map(|w| (w.name.clone(), Some(Act::Coder(w.id.clone())))).collect();
        let now = who.map_or(format!("Missing: {}", c.coder), |w| w.name.clone());
        if who.is_none() {
            from.push((now.clone(), Some(Act::Coder(c.coder.clone()))));
        }
        let mut models = who.filter(|w| !w.claude).map_or_else(switch::claudes, |w| w.models.clone());
        if !models.iter().any(|m| m.0 == c.coder_model) {
            models.push((c.coder_model.clone(), c.coder_model.clone()));
        }
        let model = models.iter().find(|m| m.0 == c.coder_model).map_or(String::new(), |m| m.1.clone());
        vec![row("Done by", "").with(Part::Pick(now, from)), row("Model", "").with(Part::Pick(model, models.into_iter().map(|(id, n)| (n, Some(Act::CoderModel(id)))).collect()))]
    }
    fn schedules(&self) -> Vec<Group> {
        let (l, trouble) = self.plans.as_ref().map_or((vec![], String::new()), |k| (k.list(), k.trouble()));
        let mut rows: Vec<Row> = l.iter().map(|p| {
            let mut r = row(&*p.title, format!("{}\n{}", p.when, p.state)).wide().level();
            (r.more, r.how) = (p.note.clone().unwrap_or_default(), Tone::Red);
            r.with(if p.running { Part::Icon(Sign::Stop, format!("Stop {}", p.title), Some(Act::Halt(p.id))) } else { Part::Icon(Sign::Play, format!("Run now: {}", p.title), (!p.state.starts_with("Starts")).then_some(Act::Run(p.id))) })
                .with(Part::Icon(if p.paused { Sign::Again } else { Sign::Pause }, format!("{} {}", if p.paused { "Resume" } else { "Pause" }, p.title), Some(Act::Pause(p.id, !p.paused))))
                .with(Part::Icon(Sign::Bin, format!("Delete {}", p.title), Some(Act::Delete(p.id))))
        }).collect();
        if rows.is_empty() {
            rows.push(quiet("Nothing yet. Say \"every weekday at 9, check the weather and tell me\" and it shows up here."));
        }
        if !trouble.is_empty() {
            rows.push(red(trouble));
        }
        vec![group("Scheduled jobs", rows, "They run while the PC is awake and Ronin is open, and wait until he is free. A missed one is done once when the PC wakes. When he would need your Yes, he leaves that part out and tells you.")]
    }
    fn memory(&self) -> Vec<Group> {
        let mut l: Vec<Row> = tools::memories().into_iter().map(|f| row(&*f, "").level().with(Part::Icon(Sign::Bin, format!("Forget: {f}"), Some(Act::Forget(f))))).collect();
        if l.is_empty() {
            l.push(quiet("Nothing yet. Say \"remember that…\" and it shows up here."));
        }
        l.extend(self.trouble("memory"));
        let mut files = vec![row("What he did", "").with(button("Open the log", Act::Log)), row("Research reports", "").with(button("Open the folder", Act::Reports))];
        if learn::folder().is_dir() {
            files.push(row("What he learned by doing", "").with(button("Open the folder", Act::Ways)));
        }
        vec![group("What he remembers about you", l, ""), group("Files", files, "The log stays on this PC. It lists what you asked and which steps he took.")]
    }

    // His phone.

    fn there(&self) -> Option<(Arc<Phone>, Option<std::net::SocketAddr>)> {
        let p = self.phones.as_ref()?.phone()?;
        let at = reach(&p).or_else(|| p.addresses().into_iter().next().filter(|_| self.demo));
        Some((p, at))
    }
    fn phone(&self) -> Vec<Group> {
        let on = self.config.phone;
        let mut first = vec![row("Give commands from my phone", "Straight from the phone to this PC over Tailscale, with no server in between.").on(on, Act::Phone)];
        let there = self.there().filter(|_| on);
        let at = there.as_ref().and_then(|t| t.1);
        if on {
            first.push(match at {
                Some(a) => row("Listening", "").with(Part::Say(Mark::Done, a.to_string(), Tone::Green)),
                None => Row { how: Tone::Orange, more: self.rest.trouble.as_ref().filter(|t| t.0 == "phone").map_or("No phone can reach this PC yet. Put Tailscale on both and sign in to the same account.".into(), |t| t.1.clone()), ..Default::default() },
            });
            first.push(row("Keep this PC awake for it", "A sleeping PC can't be reached. The screen may still go dark. Closing the lid still puts it to sleep.").on(self.config.awake, Act::Awake));
        }
        let mut l = vec![group("", first, "Phone and PC need Tailscale, signed in to the same network. If Windows asks whether Ronin may accept incoming connections, allow it.")];
        if let Some(at) = at {
            let r = match &self.code {
                Some(c) => {
                    let left = c.until.saturating_duration_since(Instant::now()).as_secs();
                    Row {
                        title: "Point the phone's camera at this and open the link.".into(),
                        note: format!("Or open {at} in the phone's browser and type:"),
                        code: Some((link(at, &c.text), spaced(&c.text))),
                        more: if left > 0 { format!("Works once, for {}:{:02} more", left / 60, left % 60) } else { "Run out. Make a new one.".into() },
                        how: Tone::Quiet,
                        right: vec![button("Cancel", Act::EndCode)],
                        ..Default::default()
                    }
                }
                None => match &self.fresh {
                    Some(f) => Row { tone: Tone::Green, ..row(format!("{f} is connected"), "").mark(Mark::Done) },
                    None => row("Any phone with a browser", ""),
                }
                .with(button("Connect a phone…", Act::NewCode)),
            };
            l.push(group("Connect a phone", vec![r], "Whoever has this code can give commands to this PC, so don't send it to anybody."));
        }
        let had = there.map_or(vec![], |t| t.0.devices());
        if !had.is_empty() {
            let rows = had.iter().map(|d| row(&*d.name, used(d.seen)).wide().with(button("Remove", Act::Part(d.id.clone())))).collect();
            l.push(group("Connected phones", rows, "They can say what you can say at the panel, and answer Yes or No. Lost a phone? Remove it here. One that isn't used for 30 days has to be connected again."));
        }
        l
    }
    /// Once in a while, as long as the page is open. True: something on it moves by itself.
    pub fn tick(&mut self) -> bool {
        if let (Some(c), Some((p, _))) = (&self.code, self.there()) {
            let l = p.devices();
            if l.len() > c.had {
                self.fresh = l.last().map(|d| d.name.clone());
                self.code = None;
            } else if !p.pairing() {
                self.code.as_mut().unwrap().until = Instant::now();
            }
        }
        match self.page {
            Page::Phone => self.code.is_some() || self.config.phone,
            Schedules => true,
            _ => false,
        }
    }

    // His brains.

    fn brains(&self) -> Vec<Group> {
        let c = &self.config;
        let mut l = vec![];
        if c.minds.is_empty() {
            l.push(row("Ronin has no brain yet.", "A brain is the AI that understands you and decides what to do. One is enough: a login you already have, a key from an AI company, or a model on your own computer.").wide());
        }
        for (i, m) in c.minds.iter().enumerate() {
            let light = self.lights.get(&m.name).filter(|_| !m.off);
            let mut r = row(format!("{}. {}", i + 1, by(m)), about(m)).wide().mark(Mark::Dot(match light.and_then(|l| l.ok) {
                Some(true) => Tone::Green,
                Some(false) => Tone::Red,
                None => Tone::Quiet,
            }));
            if let Some(x) = light {
                (r.more, r.how) = (here(&x.text), if x.ok == Some(false) { Tone::Red } else { Tone::Quiet });
            }
            let n = || m.name.clone();
            l.push(r.with(Part::Icon(Sign::Up, format!("Move {} up", m.name), (i > 0).then(|| Act::Up(n()))))
                .with(when("Check", !m.off && light.is_none_or(|l| l.text != "Checking…"), Act::Check(n())))
                .with(Part::More(format!("More for {}", m.name), vec![("Change…".into(), Some(Act::Change(n()))), ("Move down".into(), (i + 1 < c.minds.len()).then(|| Act::Down(n()))), (String::new(), None), ("Remove".into(), Some(Act::Remove(n())))]))
                .with(Part::Switch(!m.off, Act::Use(n(), m.off))));
        }
        l.push(Row { left: vec![button("Add a brain…", Act::Add)], right: vec![when(if self.looking { "Looking…" } else { "Look for models near me" }, !self.looking, Act::Look)], ..Default::default() });
        let mut all = vec![group("Who answers", l, if c.minds.is_empty() { "" } else { "He asks the first one. If it can't be reached, the next one takes over, but only when nothing was done yet, so nothing happens twice." })];
        all.push(self.logins());
        if let Some(f) = &self.found {
            let mut l = vec![];
            for (i, f) in f.iter().enumerate() {
                for n in f.models.iter().take(12) {
                    let r = row(&**n, format!("{}, {}", f.name, if f.place == crate::near::HERE { "on this PC".into() } else { format!("on {}", f.place) })).wide();
                    l.push(if c.minds.iter().any(|m| m.url == f.url && m.model == *n) { r.with(Part::Say(Mark::Sign(Sign::Tick), "Added".into(), Tone::Quiet)) } else { r.with(button("Add", Act::Take(i, n.clone()))) });
                }
            }
            if l.is_empty() {
                l.push(quiet("Nothing found. Start Ollama or LM Studio, load a model, and look again."));
            }
            all.push(group("Found near you", l, "He looked on this PC and on your own computers in Tailscale, if you use it. Nowhere else, and only when you click."));
        }
        all
    }
    fn logins(&self) -> Group {
        let mut l: Vec<Row> = vec![];
        for m in self.config.minds.iter().filter(|m| login::who(m).is_some()) {
            let light = self.lights.get(&m.name);
            let out = light.is_some_and(|l| l.ok == Some(false));
            let mut r = row(&*m.name, light.map_or(String::new(), |l| if l.ok == Some(true) && !l.text.starts_with("Signed in") { "Signed in".into() } else { l.text.clone() })).wide().mark(Mark::Dot(match light.and_then(|l| l.ok) {
                Some(true) => Tone::Green,
                Some(false) => Tone::Red,
                None => Tone::Quiet,
            }));
            if out {
                r = r.with(when("Sign in again", self.coming.is_none(), Act::Again(m.name.clone())));
            }
            l.push(r.with(button("Remove", Act::Remove(m.name.clone()))));
        }
        match &self.coming {
            Some(Coming::Login(m, _)) => {
                let mut r = row(format!("Sign in to {} in your browser", m.name), "").mark(Mark::Sign(Sign::Wait));
                if let Some(u) = self.note.split_whitespace().find(|w| w.starts_with("https://")) {
                    r = r.with(button("Copy the link", Act::Copy(u.into())));
                }
                l.push(r.with(button("Cancel", Act::LeaveOff)));
                if login::who(m) == Some(login::Who::Claude) {
                    l.push(Row { left: vec![self.field(Slot::Code, "Only if the page shows a code: paste it here")], right: vec![Part::Main("Send".into(), (!self.at(Slot::Code).trim().is_empty()).then_some(Act::Code))], ..Default::default() }.joined());
                }
                l.push(Row { more: "Your browser uses the account it is signed in to now. For another one, copy the link and open it in a private window.".into(), how: Tone::Quiet, ..Default::default() }.joined());
            }
            _ => {
                if !self.trouble.is_empty() && self.coming.is_none() {
                    l.push(Row { tone: Tone::Red, ..row(&*self.trouble, "").mark(Mark::Warn) }.with(button("OK", Act::Heard)));
                }
                let add = |w: login::Who| when(&format!("Add {}…", w.word()), self.coming.is_none(), Act::SignIn(w));
                l.push(Row { left: vec![self.field(Slot::Login, "A name, if you like: Work")], right: vec![add(login::Who::Claude), add(login::Who::ChatGpt)], ..Default::default() });
            }
        }
        group("Your accounts", l, "Add as many as you like, also several with the same company. You sign in on the company's own page; Ronin never sees the password. Each account has its own limit, and you can say \"switch to Claude 2\".")
    }
    fn pick(&self) -> Vec<Group> {
        let offer = |t: &str, about: &str, ok: bool, m: Mind| row(t, about).wide().with(when("Choose", ok, Act::Choose(Box::new(m))));
        let login = |w: login::Who, about: &str, needs: &str| {
            let m = w.mind(&self.config.minds);
            let ok = login::there(&m).is_ok();
            offer(w.word(), if ok { about } else { needs }, ok, m)
        };
        let mut own = vec![];
        if local::offer().is_ok() || local::installed() {
            let ok = local::installed();
            own.push(offer("This PC, private", if ok { "Nothing leaves this PC. A small model answers questions and does short jobs. It often fails at jobs with many steps; for those take a bigger brain." } else { "Needs a download, on the General page. Then nothing leaves this PC." }, ok, local::mind()));
        }
        own.push(offer("Ollama, LM Studio or another server", "Private when it runs on a computer of yours.", true, Mind { name: "My server".into(), url: "http://localhost:11434/v1".into(), kind: "openai".into(), ..Default::default() }));
        vec![
            group("", vec![Row { left: vec![button("Back", Act::Back)], ..Default::default() }], ""),
            group("A login you already have", vec![
                login(login::Who::Claude, "Your own Claude login, through the Claude Code program.", "Needs Anthropic's Claude Code program, signed in once."),
                login(login::Who::ChatGpt, "Your own ChatGPT login, through OpenAI's Codex program.", "Needs OpenAI's Codex program, signed in once."),
            ], "Ronin never sees your password or login. Gemini and Antigravity logins can't be his brain: Google doesn't let other apps think with them. Use a free Gemini key instead, below. For coding jobs Antigravity works, through T3 Code."),
            group("Your own model", own, ""),
            group("A key from an AI company", COMPANIES.iter().map(|c| offer(c.name, &if c.about.is_empty() { format!("You pay {} for what you use.", c.maker) } else { c.about.to_string() }, true, c.mind())).collect(), ""),
        ]
    }
    /// Only the models that fit what is typed, so a service with hundreds stays usable.
    fn fitting(&self) -> Vec<&Model> {
        let t = self.mind.model.trim().to_lowercase();
        let l: Vec<&Model> = self.models.iter().filter(|m| m.tools != Some(false)).collect();
        let f: Vec<&Model> = l.iter().copied().filter(|m| m.id.to_lowercase().contains(&t)).collect();
        let mut l = if t.is_empty() || f.is_empty() || l.iter().any(|m| m.id == self.mind.model) { l } else { f };
        l.truncate(60);
        l
    }
    fn edit(&self) -> Vec<Group> {
        let (m, own) = (&self.mind, login::who(&self.mind).is_some());
        let (ours, known) = (local::ours(m), self.was.is_some());
        let busy = self.busy.is_some();
        let bad = self.word.as_ref().is_some_and(|w| w.ok == Some(false));
        let mut top = vec![Row { left: vec![button("Back", Act::Back)], right: vec![when(if busy { "Checking…" } else { "Check" }, !busy, Act::Try), Part::Main(if bad { "Save anyway" } else { "Save" }.into(), (!busy).then_some(Act::Save))], ..Default::default() }];
        if let Some(w) = &self.word {
            let (mark, tone) = match w.ok {
                Some(true) => (Mark::Done, Tone::Green),
                Some(false) => (Mark::Warn, Tone::Red),
                None => (Mark::Sign(Sign::Info), Tone::Quiet),
            };
            top.push(Row { tone, ..row(here(&w.text), "").mark(mark) });
        }
        let mut l = vec![row("Name", "").with(self.field(Slot::Name, ""))];
        let service = Company::of(m);
        if ours {
            l.push(quiet("Runs on this PC. No address, no key."));
        } else if !own {
            if service.is_none() || known {
                l.push(row("Address", "").with(self.field(Slot::Url, "http://localhost:11434/v1")));
            }
            l.push(row(if self.locked { "New key" } else if quirks::mine(m) { "Key, if it needs one" } else { "Key" }, "").with(self.field(Slot::Key, if self.locked { "Kept in your Credential Manager" } else { "Paste it here" })));
            if let Some(s) = service.filter(|_| !self.locked) {
                l.push(row("No key yet?", "").with(Part::Link(format!("Get one from {}", s.maker), Act::Open(s.keys.into()))));
            }
            if !m.url.is_empty() && !address::may_carry_key(&m.url) && (self.locked || !self.at(Slot::Key).is_empty()) {
                l.push(red(address::REFUSED));
            }
        }
        if !ours {
            let models: Vec<_> = self.fitting().iter().map(|x| (x.id.clone(), Some(Act::Model(x.id.clone())))).collect();
            l.push(row("Model", "").with(self.field(Slot::Model, if own { "The usual one" } else { "Pick one, or type its name" })).with(Part::Menu("Pick".into(), models)).with(when("Get the list", !busy, Act::List)));
        }
        let mut privacy = goes(m);
        if let Some(s) = service.filter(|s| s.about.contains("Google may")) {
            privacy += &format!(" {}", s.about);
        }
        match login::who(m) {
            Some(login::Who::Claude) => privacy += " This is for your own use on your own PC: Anthropic doesn't allow an app to pass a Claude login on to other people. To give Ronin to others, use an Anthropic key.",
            Some(_) => privacy += " It counts towards the limits of your ChatGPT plan.",
            None if address::place(&m.url) == Some(Place::Outside) && m.url.to_lowercase().starts_with("http://") => privacy += " Careful: this address is not encrypted, so others on the way can read along.",
            None => {}
        }
        if !own && !ours {
            privacy += " Keys are kept in the Credential Manager of Windows.";
        }
        let mut last = vec![row("Ask me before he acts", "").with(asks(m.ask, Act::Ask))];
        if !ours {
            last.push(Row { fold: Some((self.more, Act::More(!self.more))), ..row("More", "") });
            if self.more {
                let sees = [("Find out", None), ("Yes", Some(true)), ("No", Some(false))];
                last.push(row("Can it see pictures?", "").joined().with(Part::Pick(sees.iter().find(|s| s.1 == m.eyes).map_or("", |s| s.0).into(), sees.iter().map(|s| (s.0.into(), Some(Act::Sees(s.1)))).collect())));
                last.push(row("Let it click by pointing at a picture", "Only for models that hit the right spot. Without it, he clicks by name and number, which always works.").joined().on(m.aims, Act::Aims));
            }
            if self.more && !own && service.is_none() {
                last.push(row("This is my own server", "Only changes how he tells you where your words go.").joined().on(quirks::yours(m), Act::Mine));
                let claude = m.kind == "anthropic";
                last.push(row("It speaks like", "").joined().with(Part::Pick(if claude { "Anthropic" } else { "OpenAI" }.into(), vec![("OpenAI".into(), Some(Act::Own2(false))), ("Anthropic".into(), Some(Act::Own2(true)))])));
            }
        }
        vec![group("", top, ""), group(if known { "Change this brain" } else { "New brain" }, l, &privacy), group("", last, "")]
    }

    // Services.

    fn connections(&self) -> Vec<Group> {
        let items = links::items();
        let free = self.tie.as_ref().is_none_or(|t| t.over.is_some());
        let mut all = vec![];
        if let Some(t) = &self.tie {
            all.push(group("", vec![match &t.over {
                Some((ok, s)) => Row { tone: if *ok { Tone::Plain } else { Tone::Red }, ..row(&**s, "") }.with(button("OK", Act::Heard)),
                None => row(format!("Connecting {}. If your browser opens, sign in there.", t.name), "").mark(Mark::Sign(Sign::Wait)).with(button("Cancel", Act::StopLink)),
            }], ""));
        }
        let mut l: Vec<Row> = items.iter().map(|i| {
            let mut r = row(&*i.name, format!("{}, {}{}", i.place, i.can(), if i.sign { ". Wants a new sign-in" } else { "" }));
            if i.sign {
                r = r.with(when("Sign in again", free, Act::LinkAgain(i.id.clone())));
            }
            if !i.refused.is_empty() {
                r = r.with(when("Allow changed tools", free, Act::Allow(i.id.clone())));
            }
            r.with(when("Disconnect", free, Act::Disconnect(i.id.clone())))
        }).collect();
        if l.is_empty() {
            l.push(quiet("Nothing yet, and nothing has to be. He can use every app by clicking."));
        }
        all.push(group("Connected", l, "With a connection he works faster and more surely than by clicking. What he sends, changes or deletes there counts as serious, see Safety."));
        // What is connected already isn't offered again.
        let offer = |click: bool| links::known::ALL.iter().filter(move |k| (k.how == How::Click) == click).filter(|k| !items.iter().any(|i| i.kind == k.id));
        all.push(group("One click", offer(true).map(|k| row(k.name, k.about).with(when("Connect", free, Act::Connect(k.id)))).collect(), "Your browser opens the service's own page. You sign in there and choose what he may do. He never sees your password."));
        let mut l = vec![];
        for k in offer(false) {
            let open = self.open == Some(k.id);
            l.push(Row { fold: Some((open, Act::Fold(k.id.into()))), ..row(k.name, k.about).wide() });
            if !open {
                continue;
            }
            let made = made(k);
            if made {
                l.push(quiet("You already made a client for Google, so you can leave the two fields empty.").joined());
            }
            l.push(row(k.steps.iter().enumerate().map(|(n, s)| format!("{}. {s}", n + 1)).collect::<Vec<_>>().join("\n"), "").joined());
            let mut r = Row { left: vec![Part::Link(k.link.0.into(), Act::Open(k.link.1.into()))], ..Default::default() }.joined();
            if !k.copy.is_empty() {
                r = r.with(button("Copy the text", Act::Copy(k.copy.into())));
            }
            l.push(r);
            let ready = if k.how == How::Key {
                l.push(row("Token", "").joined().with(self.field(Slot::Token, "")));
                !self.at(Slot::Token).is_empty()
            } else {
                l.push(row("Client ID", "").joined().with(self.field(Slot::Client, "")));
                l.push(row("Client secret", "").joined().with(self.field(Slot::Secret, "")));
                made || !self.at(Slot::Client).is_empty()
            };
            l.push(Row::default().joined().with(Part::Main("Connect".into(), (free && ready).then_some(Act::Connect(k.id)))));
        }
        all.push(group("With a little setup", l, "These only let in apps they know, or want a key. So you make a small app or a key of your own there, once. It is yours; never share it."));
        let (web, own) = ("On the web", "A program on this PC");
        let mut l = vec![row("It is", "").with(Part::Pick(if self.program { own } else { web }.into(), vec![(web.into(), Some(Act::Own2(false))), (own.into(), Some(Act::Own2(true)))])), row("Name", "").with(self.field(Slot::OwnName, "My service"))];
        l.push(row(if self.program { "Command" } else { "Address" }, "").with(self.field(Slot::OwnPlace, if self.program { "npx -y some-server" } else { "https://example.com/mcp" })));
        if !self.program {
            l.push(row("Key", "").with(self.field(Slot::OwnKey, "Only if it gave you one")));
        }
        l.push(Row::default().with(when("Connect", free && !self.at(Slot::OwnPlace).is_empty(), Act::ConnectOwn)));
        all.push(group("Add your own", l, if self.program { "Only add a program you trust: it runs on this PC and can read your files. Put a key it needs in front, like NAME=value. That is kept in the Credential Manager too." } else { "Any service that speaks MCP. Only add one you trust: it sees what he sends it." }));
        all.push(group("", vec![], "Sign-ins and keys are kept in the Credential Manager of Windows and go only to the service they belong to. What he reads through a connection goes to the brain that answers you, like everything else he reads.\n\nNot in the list: Microsoft 365, Dropbox and Canva, because they only let in apps they approved, or need a company's admin. He uses those by clicking."));
        all
    }
    /// Opens the page at this service, ready to fill in.
    pub fn show(&mut self, k: &'static Known) {
        self.turn(Connections);
        self.unfold(Some(k.id));
    }
    fn unfold(&mut self, id: Option<&'static str>) {
        self.open = id;
        for s in [Slot::Client, Slot::Secret, Slot::Token] {
            self.typed.remove(&s);
        }
    }

    // What a click does.

    fn keep(&mut self, d: &mut Vec<Deed>, f: impl FnOnce(&mut Config)) {
        f(&mut self.config);
        self.send(Order::Reload);
        d.push(Deed::Kept);
    }
    fn mind(&mut self, d: &mut Vec<Deed>, name: &str, f: impl FnOnce(&mut Mind)) {
        self.keep(d, |c| {
            if let Some(m) = c.minds.iter_mut().find(|m| m.name == name) {
                f(m)
            }
        })
    }
    fn knock(&mut self, name: &str, how: Look) {
        if let Some(m) = self.config.minds.iter().find(|m| m.name == name) {
            self.send(Order::Check { mind: Box::new(m.clone()), key: None, how });
        }
    }
    pub fn act(&mut self, a: Act) -> Vec<Deed> {
        let mut d = vec![];
        let (sure, a) = match a {
            Act::Sure(a) => (true, *a),
            a => (false, a),
        };
        let mut ask = |t: String, more: &str, yes: &str, a: Act| d.push(Deed::Sure(t, more.into(), yes.into(), Act::Sure(Box::new(a))));
        match a {
            Act::Sure(_) => {}
            Act::Remove(n) if !sure && self.config.minds.iter().any(|m| m.name == n && login::who(m).is_some()) => ask(format!("Remove {n}?"), "This PC is signed out of it. The account itself stays as it is.", "Remove", Act::Remove(n)),
            Act::Disconnect(id) if !sure => ask(format!("Disconnect {}?", links::items().iter().find(|i| i.id == id).map_or("", |i| &i.name)), "Its sign-in is deleted from this PC.", "Disconnect", Act::Disconnect(id)),
            Act::Overdrive(true) if !sure => ask("Turn on Overdrive?".into(), "Ronin will run commands, change and delete files, send, buy and read anything on this PC without asking you. A wrong answer from a brain, or a web page or mail that tricks it, can lose your work or give away your passwords.\n\nOnly shutting down, restarting, erasing disks and deleting Windows or your main folders stay blocked. Those blocks catch the known ways, not every possible one.\n\nWhat happens is at your own risk.", "Turn on", Act::Overdrive(true)),
            Act::Own(Get::Drop) if !sure => ask("Delete the brain on this PC?".into(), "It can be downloaded again at any time.", "Delete", Act::Own(Get::Drop)),
            Act::Hearing(Get::Drop) if !sure => ask("Delete his hearing?".into(), "It can be downloaded again at any time.", "Delete", Act::Hearing(Get::Drop)),
            Act::Go(p) => self.turn(p),
            Act::Done => {
                let to = if self.config.minds.is_empty() { Brain } else { General };
                self.keep(&mut d, |c| c.welcomed = true);
                self.turn(to);
            }
            Act::Steps(v) => self.keep(&mut d, |c| c.steps = v),
            Act::Pointer(v) => self.keep(&mut d, |c| c.pointer = v),
            Act::Corner => {
                self.keep(&mut d, |c| c.spot = None);
                d.push(Deed::Corner);
            }
            Act::Startup(v) => d.push(Deed::Startup(v)),
            Act::Files(v) => d.push(Deed::Files(v)),
            Act::Speak(v) => self.keep(&mut d, |c| c.speak = v),
            Act::SpeakAll(v) => self.keep(&mut d, |c| c.speak_all = v),
            Act::VoiceFrom(v) => self.keep(&mut d, |c| c.voice_from = v.into()),
            Act::VoiceIs(v) => self.keep(&mut d, |c| c.voice = v),
            Act::Metal(v) => self.keep(&mut d, |c| c.metallic = v),
            Act::WindowsVoice(v) => self.keep(&mut d, |c| c.windows_voice = v),
            Act::VoiceName(v) => self.keep(&mut d, |c| c.voice_name = v),
            Act::VoiceCheck => {
                self.keep_voice_key();
                self.rest.voiced = "Checking…".into();
                d.push(Deed::Voices)
            }
            Act::VoiceNoKey => {
                let _ = server::set_key(&*self.shell, &self.config.voice_url, "");
            }
            Act::Pack(p, g) => d.push(Deed::Pack(p, g)),
            Act::OnlyMe(v) => self.keep(&mut d, |c| c.only_me = v),
            Act::Read(v) => d.push(Deed::Read(v)),
            Act::ForgetMe => {
                owner::forget();
                self.keep(&mut d, |c| c.only_me = false)
            }
            Act::HearIt => {
                self.keep_voice_key();
                d.push(Deed::HearIt)
            }
            Act::Listen(v) => self.keep(&mut d, |c| c.listen = v),
            Act::Hearing(g) => d.push(Deed::Hearing(g)),
            Act::Newer => d.push(Deed::Look),
            Act::Update(g) => d.push(Deed::Update(g)),
            Act::Updates(v) => self.keep(&mut d, |c| c.updates = v),
            Act::News => {
                if let Some(n) = &self.rest.new {
                    let _ = self.shell.open_url(&n.page);
                }
            }
            Act::Own(Get::Leave) | Act::LeaveOff => self.send(Order::Unfetch),
            Act::Own(g) => {
                self.trouble.clear();
                if g == Get::Get {
                    (self.coming, self.note) = (Some(Coming::Own), "Starting the download…".into());
                    self.send(Order::Fetch)
                } else {
                    self.send(Order::Drop)
                }
            }
            Act::Careful(n, v) => self.mind(&mut d, &n, |m| m.ask = v),
            Act::Strong(j, s) => self.keep(&mut d, |c| j.set(c, s)),
            Act::Coder(id) => {
                let fits = |l: &[(String, String)], now: &str| l.iter().find(|m| m.0 == now).or(l.first()).map(|m| m.0.clone());
                let w = self.workers.iter().flatten().find(|w| w.id == id);
                let model = match w {
                    Some(w) if !w.claude => fits(&w.models, &self.config.coder_model),
                    Some(_) if !switch::claudes().iter().any(|m| m.0 == self.config.coder_model) => Some(Config::default().coder_model),
                    _ => None,
                };
                self.keep(&mut d, |c| {
                    c.coder = id;
                    c.coder_model = model.unwrap_or(std::mem::take(&mut c.coder_model));
                });
            }
            Act::CoderModel(m) => self.keep(&mut d, |c| c.coder_model = m),
            Act::Overdrive(v) => self.keep(&mut d, |c| c.overdrive = v),
            Act::Lend(v) => self.keep(&mut d, |c| c.lend = v),
            Act::Teach => {
                let heard: Vec<String> = self.at(Slot::Sounds).split(',').map(String::from).collect();
                self.wrong = terms::add(self.at(Slot::Word), &heard).err().unwrap_or_default();
                if self.wrong.is_empty() {
                    self.typed.remove(&Slot::Word);
                    self.typed.remove(&Slot::Sounds);
                }
            }
            Act::Unteach(w) => self.wrong = terms::remove(&w).err().unwrap_or_default(),
            Act::Forget(f) => self.rest.trouble = tools::unlearn(&f).err().map(|e| ("memory", e)),
            Act::Log => d.push(Deed::Log),
            Act::Ways => self.folder(learn::folder()),
            Act::Reports => self.folder(crate::paths::known("Documents").join("Ronin Research")),
            Act::Run(i) | Act::Halt(i) | Act::Pause(i, _) | Act::Delete(i) => {
                if let Some(k) = &self.plans {
                    match a {
                        Act::Run(_) => k.run_now(i),
                        Act::Halt(_) => k.halt(),
                        Act::Pause(_, v) => k.pause(i, v),
                        _ => k.delete(i),
                    }
                }
            }
            Act::Phone(v) => {
                (self.code, self.fresh) = (None, None);
                self.keep(&mut d, |c| c.phone = v);
                d.push(Deed::Phone);
            }
            Act::Awake(v) => {
                self.keep(&mut d, |c| c.awake = v);
                d.push(Deed::Phone);
            }
            Act::NewCode => {
                self.fresh = None;
                if let Some((p, _)) = self.there() {
                    match p.new_code() {
                        Ok(text) => self.code = Some(Code { text, until: Instant::now() + Duration::from_secs(300), had: p.devices().len() }),
                        Err(e) => self.rest.trouble = Some(("phone", e)),
                    }
                }
            }
            Act::EndCode => {
                self.code = None;
                if let Some((p, _)) = self.there() {
                    p.cancel_code()
                }
            }
            Act::Part(id) => {
                if let Some((p, _)) = self.there() {
                    self.rest.trouble = p.forget(&id).err().map(|e| ("phone", e));
                }
            }
            Act::Add => (self.step, self.word) = (Step::Pick, None),
            Act::Look => {
                self.looking = true;
                self.send(Order::Near)
            }
            Act::Take(i, model) => {
                if let Some(m) = self.found.as_ref().and_then(|f| f.get(i)).map(|f| f.mind(&model, &self.config.minds)) {
                    let n = m.name.clone();
                    self.keep(&mut d, |c| c.minds.push(m));
                    self.test(&n);
                }
            }
            Act::Use(n, v) => {
                self.mind(&mut d, &n, |m| m.off = !v);
                self.lights.remove(&n);
                if v {
                    self.knock(&n, Look::Knock)
                }
            }
            Act::Check(n) => self.test(&n),
            Act::Change(n) => {
                if let Some(m) = self.config.minds.iter().find(|m| m.name == n).cloned() {
                    self.begin_edit(m, true)
                }
            }
            Act::Choose(m) => self.begin_edit(*m, false),
            Act::Up(n) => self.shift(&mut d, &n, true),
            Act::Down(n) => self.shift(&mut d, &n, false),
            Act::Remove(n) => {
                if self.config.minds.iter().any(|m| m.name == n && login::who(m).is_none()) {
                    let _ = self.shell.set_key(&n, None);
                }
                self.lights.remove(&n);
                self.keep(&mut d, |c| c.minds.retain(|m| m.name != n));
                self.send(Order::Tidy);
            }
            Act::Back => {
                self.step = if self.step == Step::Edit && self.was.is_none() { Step::Pick } else { Step::List };
                self.typed.remove(&Slot::Key);
                self.busy = None;
            }
            Act::Try => {
                if self.tidied(false) {
                    self.word = Some(Light { ok: None, text: if login::who(&self.mind).is_some() { "Checking…" } else { "Trying it out. A model that was not in use yet can take a minute." }.into() });
                    self.check(Look::Try)
                }
            }
            Act::List => {
                if self.tidied(false) {
                    self.word = None;
                    self.check(Look::List)
                }
            }
            Act::Model(m) => {
                self.write(Slot::Model, &m);
            }
            Act::Ask(v) => self.mind.ask = v,
            Act::More(v) => self.more = v,
            Act::Own2(v) if self.page == Brain => self.mind.kind = if v { "anthropic" } else { "openai" }.into(),
            Act::Own2(v) => self.program = v,
            Act::Save => self.save(&mut d),
            Act::SignIn(w) => {
                let mut m = w.mind(&self.config.minds);
                let n = self.at(Slot::Login).to_string();
                if !n.is_empty() && !self.config.minds.iter().any(|m| m.name.eq_ignore_ascii_case(&n)) {
                    m.name = n;
                }
                self.typed.remove(&Slot::Login);
                self.sign(m, true);
            }
            Act::Code => {
                if let Some(c) = self.typed.remove(&Slot::Code) {
                    self.send(Order::Code(c.trim().into()))
                }
            }
            Act::Again(n) => {
                if let Some(m) = self.config.minds.iter().find(|m| m.name == n).cloned() {
                    self.sign(m, false)
                }
            }
            Act::Copy(t) => {
                let _ = self.shell.set_clipboard(&t);
            }
            Act::Open(u) => {
                let s = self.shell.clone();
                std::thread::spawn(move || s.open_url(&u));
            }
            Act::Fold(id) => {
                let k = links::known::ALL.iter().find(|k| k.id == id).map(|k| k.id).filter(|k| self.open != Some(k));
                self.unfold(k)
            }
            Act::Connect(id) => {
                if let Some(k) = links::known::ALL.iter().find(|k| k.id == id) {
                    let l = if k.how == How::Key { vec![self.at(Slot::Token)] } else { vec![self.at(Slot::Client), self.at(Slot::Secret)] };
                    let l: Vec<String> = l.into_iter().map(String::from).collect();
                    match if k.how == How::Click { Ok(Wish::of(k)) } else { wish(Some(k), &l) } {
                        Ok(w) => self.tie(Linking::Add(Box::new(w)), k.name),
                        Err(e) => self.tie = Some(Tie { id: 0, name: String::new(), over: Some((false, e)) }),
                    }
                }
            }
            Act::ConnectOwn => {
                let key = if self.program { "" } else { self.at(Slot::OwnKey) };
                let l = [self.at(Slot::OwnName), self.at(Slot::OwnPlace), key].map(String::from);
                let name = if l[0].is_empty() { "it".to_string() } else { l[0].clone() };
                if let Ok(mut w) = wish(None, &l) {
                    if self.program {
                        (w.command, w.url) = (l[1].clone(), String::new());
                    }
                    self.tie(Linking::Add(Box::new(w)), &name)
                }
            }
            Act::LinkAgain(id) => {
                let n = links::items().into_iter().find(|i| i.id == id).map_or(String::new(), |i| i.name);
                self.tie(Linking::Again(id, n.clone()), &n)
            }
            Act::Disconnect(id) => {
                let n = links::items().into_iter().find(|i| i.id == id).map_or(String::new(), |i| i.name);
                self.tie(Linking::Remove(id, n.clone()), &n)
            }
            Act::Allow(id) => {
                let n = links::items().into_iter().find(|i| i.id == id).map_or(String::new(), |i| i.name);
                links::allow(&id);
                self.tie = Some(Tie { id: 0, name: String::new(), over: Some((true, format!("{n}: he will ask you about them once more when he needs one."))) });
            }
            Act::StopLink => {
                if let Some(t) = &self.tie {
                    self.send(Order::Halt(t.id))
                }
            }
            Act::Quick(from) => {
                let s = Small { from: from.into(), ..self.config.small.clone() };
                self.quick(&mut d, s)
            }
            Act::QuickGet(Get::Get) => {
                (self.quick.part, self.quick.trouble) = (Some(0.0), String::new());
                self.send(Order::Small(sense::Do::Get))
            }
            Act::Eyes(Get::Get) => {
                self.eyes = (Some(0.0), String::new());
                self.send(Order::Eyes(true))
            }
            Act::Eyes(Get::Leave) => self.send(Order::Eyes(false)),
            Act::Eyes(Get::Drop) => eyes::remove(),
            Act::Sees(v) => self.mind.eyes = v,
            Act::Aims(v) => self.mind.aims = v,
            Act::Mine(v) => self.mind.own = Some(v),
            Act::QuickGet(Get::Leave) => self.send(Order::Small(sense::Do::Leave)),
            Act::QuickGet(Get::Drop) => {
                sense::remove();
                self.quick(&mut d, Small { from: "off".into(), ..Default::default() })
            }
            Act::QuickFile => d.push(Deed::Pick),
            Act::QuickTake(f) => {
                self.quick(&mut d, Small { from: "file".into(), file: f, ..Default::default() });
                self.try_quick()
            }
            Act::QuickLike(n) => {
                if let Some(m) = self.config.minds.iter().find(|m| m.name == n).cloned() {
                    if let Some(k) = self.shell.key(&m.name).filter(|k| !k.is_empty()) {
                        let _ = sense::set_key(&*self.shell, &m.url, &k);
                    }
                    self.quick(&mut d, Small { from: "server".into(), url: m.url, model: m.model, ..Default::default() });
                    self.try_quick()
                }
            }
            Act::QuickModel(m) => {
                let s = Small { model: m, ..self.config.small.clone() };
                self.quick(&mut d, s)
            }
            Act::QuickTry => self.try_quick(),
            Act::QuickStop => self.send(Order::Small(sense::Do::Stop)),
            Act::QuickNoKey => {
                let _ = sense::set_key(&*self.shell, &self.config.small.url, "");
                self.keep(&mut d, |c| c.small.sure = 0.0)
            }
            Act::Heard => {
                self.tie = None;
                self.trouble.clear();
            }
        }
        d
    }
    fn shift(&mut self, d: &mut Vec<Deed>, n: &str, up: bool) {
        let Some(i) = self.config.minds.iter().position(|m| m.name == n) else { return };
        let j = if up { i.saturating_sub(1) } else { (i + 1).min(self.config.minds.len() - 1) };
        self.keep(d, |c| c.minds.swap(i, j));
    }
    fn folder(&self, p: PathBuf) {
        let _ = std::fs::create_dir_all(&p);
        let _ = self.shell.open_file(&p);
    }
    fn test(&mut self, n: &str) {
        self.lights.insert(n.into(), Light { ok: None, text: "Checking…".into() });
        self.knock(n, Look::Try);
    }
    fn sign(&mut self, m: Mind, new: bool) {
        self.trouble.clear();
        self.note.clear();
        self.typed.remove(&Slot::Code);
        self.send(Order::SignIn(Box::new(m.clone())));
        self.coming = Some(Coming::Login(m, new));
    }
    fn tie(&mut self, what: Linking, name: &str) {
        self.tie = Some(Tie { id: 0, name: name.into(), over: None });
        self.send(Order::Link(what));
    }
    fn begin_edit(&mut self, m: Mind, known: bool) {
        self.locked = known && login::who(&m).is_none() && self.shell.key(&m.name).is_some_and(|k| !k.is_empty());
        self.was = known.then(|| m.name.clone());
        for (s, t) in [(Slot::Name, &m.name), (Slot::Url, &m.url), (Slot::Model, &m.model), (Slot::Key, &String::new())] {
            self.typed.insert(s, t.clone());
        }
        (self.models, self.word, self.busy, self.saving, self.more, self.step, self.mind) = (vec![], None, None, false, false, Step::Edit, m);
        // The list comes by itself where nothing has to be typed for it.
        if !local::ours(&self.mind) && login::who(&self.mind).is_none() && (self.locked || quirks::mine(&self.mind)) {
            self.check(Look::Knock);
            self.busy = None;
        }
    }
    fn check(&mut self, how: Look) {
        self.busy = Some(how);
        let old = self.was.as_ref().and_then(|w| self.config.minds.iter().find(|m| m.name == *w));
        // The old key belongs to the old address, so it is not sent to a new one.
        let same = old.is_some_and(|o| address::host(&o.url) == address::host(&self.mind.url));
        let key = Some(self.at(Slot::Key).to_string()).filter(|k| !k.is_empty()).or_else(|| if same { old.and_then(|o| self.shell.key(&o.name)) } else { None }).unwrap_or_default();
        self.send(Order::Check { mind: Box::new(self.mind.clone()), key: Some(key), how });
    }
    fn tidied(&mut self, quiet: bool) -> bool {
        if login::who(&self.mind).is_some() || local::ours(&self.mind) {
            return true;
        }
        let Some(u) = address::tidy(&self.mind.url) else {
            if !quiet {
                self.word = Some(Light { ok: Some(false), text: "That address is not valid. It looks like this: http://localhost:11434/v1".into() });
            }
            return false;
        };
        if u != self.mind.url {
            self.write(Slot::Url, &u);
        }
        let old = self.was.as_ref().and_then(|w| self.config.minds.iter().find(|m| m.name == *w));
        if old.is_some_and(|o| address::host(&o.url) != address::host(&self.mind.url)) {
            self.locked = false;
        }
        true
    }
    fn save(&mut self, d: &mut Vec<Deed>) {
        let bad = |s: &mut Self, t: &str| s.word = Some(Light { ok: Some(false), text: t.into() });
        if !self.tidied(false) {
            return;
        }
        let own = login::who(&self.mind).is_some();
        let name = Some(self.mind.name.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or(Company::of(&self.mind).map_or("My brain", |c| c.name).into());
        self.write(Slot::Name, &name);
        if self.config.minds.iter().any(|m| m.name.eq_ignore_ascii_case(&name) && self.was.as_deref() != Some(&*m.name)) {
            self.word = Some(Light { ok: None, text: "Another brain has this name already. Give it one of its own.".into() });
            return;
        }
        let model = self.mind.model.trim().to_string();
        self.write(Slot::Model, &model);
        if model.is_empty() && !own {
            self.word = Some(Light { ok: None, text: "Pick a model first.".into() });
            return;
        }
        // Tried out once before it is saved, unless you already saw what is wrong and want it anyway.
        if self.word.as_ref().is_none_or(|w| w.ok.is_none()) {
            self.saving = true;
            self.word = Some(Light { ok: None, text: "Trying it out. A model that was not in use yet can take a minute.".into() });
            return self.check(Look::Try);
        }
        if !own && !local::ours(&self.mind) {
            let key = self.at(Slot::Key).to_string();
            if !key.is_empty() && !address::may_carry_key(&self.mind.url) {
                return bad(self, address::REFUSED);
            }
            let old = self.was.clone().and_then(|w| self.shell.key(&w)).filter(|k| !k.is_empty() && self.locked);
            let key = Some(key).filter(|k| !k.is_empty()).or(old);
            if let Err(e) = self.shell.set_key(&name, key.as_deref()) {
                return bad(self, &e);
            }
            if let Some(w) = self.was.clone().filter(|w| *w != name) {
                let _ = self.shell.set_key(&w, None);
            }
        }
        self.typed.remove(&Slot::Key);
        let (m, was) = (self.mind.clone(), self.was.take());
        if let Some(w) = &was {
            self.lights.remove(w);
        }
        if let Some(w) = self.word.take() {
            self.lights.insert(name, w);
        }
        self.keep(d, |c| match c.minds.iter_mut().find(|x| Some(&x.name) == was.as_ref()) {
            Some(x) => *x = m,
            None => c.minds.push(m),
        });
        self.step = Step::List;
    }
    /// The settings hear this too. True: something on the page may look different now.
    pub fn hear(&mut self, e: &Event) -> (bool, Vec<Deed>) {
        let mut d = vec![];
        match e {
            Event::Checked { brain, how, ok, text, models } => {
                if self.step == Step::Edit && self.mind.name == *brain {
                    if !models.is_empty() {
                        self.models = models.clone();
                        if let ([one], true) = (&models[..], self.mind.model.is_empty()) {
                            let id = one.id.clone();
                            self.write(Slot::Model, &id);
                        }
                    }
                    if *how != Look::Knock && self.busy.take().is_some() {
                        self.word = Some(Light { ok: *ok, text: text.clone() });
                        if std::mem::take(&mut self.saving) && *ok == Some(true) {
                            self.save(&mut d);
                        }
                    }
                } else {
                    self.lights.insert(brain.clone(), Light { ok: *ok, text: text.clone() });
                }
            }
            Event::Near(l) => (self.found, self.looking) = (Some(l.clone()), false),
            Event::Fetched { text, done, ok } => {
                if !done {
                    if self.coming.is_some() {
                        self.note = text.clone();
                    }
                    return (true, d);
                }
                self.note.clear();
                self.trouble.clear();
                match self.coming.take() {
                    Some(Coming::Own) if *ok => {
                        // Who has no other brain got this one to think with it.
                        if self.config.minds.is_empty() {
                            self.keep(&mut d, |c| c.minds.push(local::mind()));
                        }
                    }
                    Some(Coming::Login(m, new)) if *ok => {
                        self.lights.remove(&m.name);
                        let n = m.name.clone();
                        if new {
                            self.keep(&mut d, |c| c.minds.push(m));
                        }
                        self.knock(&n, Look::Knock);
                    }
                    Some(c) => {
                        // What you left off yourself is no news.
                        if !text.is_empty() && !text.starts_with("Left off") {
                            self.trouble = text.split_once(": ").filter(|_| matches!(c, Coming::Login(..))).map_or(text.as_str(), |t| t.1).to_string();
                        }
                        self.send(Order::Tidy);
                    }
                    None => {}
                }
            }
            Event::Side { id, title, state, text } if self.tie.as_ref().is_some_and(|t| t.over.is_none() && (t.id == *id || t.id == 0 && *id >= 1 << 40)) => {
                let t = self.tie.as_mut().unwrap();
                t.id = *id;
                match state {
                    State::Done => {
                        t.over = Some((true, text.replace(": ask for something in it.", ".")));
                        self.unfold(None);
                        for s in [Slot::OwnName, Slot::OwnPlace, Slot::OwnKey] {
                            self.typed.remove(&s);
                        }
                    }
                    State::Failed => t.over = Some((false, format!("{title}: {text}"))),
                    State::Stopped => t.over = Some((true, "Stopped. Nothing was changed.".into())),
                    _ => {}
                }
            }
            Event::Small(n) => match n {
                News::Getting(x) => self.quick.part = Some(*x),
                News::Got(r) => (self.quick.part, self.quick.trouble) = (None, r.clone().err().unwrap_or_default()),
                News::Trying(x) => self.quick.trying = self.quick.trying.map(|_| *x),
                News::Tried(s, how, l) => {
                    let same = |c: &Small| (c.from.as_str(), c.file.as_str()) == (s.from.as_str(), s.file.as_str()) && address::tidy(&c.url) == address::tidy(&s.url) && (c.model.is_empty() || c.model == s.model);
                    // You picked another one meanwhile.
                    if !same(&self.config.small) {
                        return (true, d);
                    }
                    self.quick.trying = None;
                    self.quick.models = l.clone();
                    if let Some(how) = how {
                        self.quick.verdict = Some(how.clone());
                        self.typed.insert(Slot::QuickUrl, s.url.clone());
                        self.typed.insert(Slot::QuickModel, s.model.clone());
                        self.keep(&mut d, |c| c.small = (**s).clone());
                    }
                }
            },
            Event::Eyes(eyes::News::Getting(x)) => self.eyes.0 = Some(*x),
            Event::Eyes(eyes::News::Got(r)) => self.eyes = (None, r.clone().err().unwrap_or_default()),
            Event::Changed => self.config = Config::load(),
            _ => return (false, d),
        }
        (true, d)
    }
}
fn made(k: &Known) -> bool {
    !k.like.is_empty() && links::items().iter().any(|i| i.kind.starts_with(k.like))
}
fn asks(now: Asks, a: impl Fn(Asks) -> Act) -> Part {
    Part::Pick(now.name().into(), Asks::ALL.map(|x| (x.name().to_string(), Some(a(x)))).into())
}
/// "Used yesterday"
fn used(seen: u64) -> String {
    let days = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs().saturating_sub(seen) / 86_400);
    match days {
        0 => "Used today".into(),
        1 => "Used yesterday".into(),
        n => format!("Used {n} days ago"),
    }
}
/// What the fields say. `Err` names what is missing.
fn wish(k: Option<&Known>, l: &[String]) -> Result<Wish, String> {
    let mut w = k.map_or(Wish::default(), Wish::of);
    match k.map(|k| k.how) {
        None => {
            if l[1].is_empty() {
                return Err("Fill in the address or the command.".into());
            }
            // An address has no spaces, and a program on this PC no https:// in front.
            let net = l[1].contains("://") || !l[1].contains([' ', '\\', '=']) && l[1].contains('.') && !l[1].to_lowercase().ends_with(".exe");
            (w.name, w.key) = (l[0].clone(), l[2].clone());
            *if net { &mut w.url } else { &mut w.command } = l[1].clone();
        }
        Some(How::Key) if l[0].is_empty() => return Err("Paste the token first.".into()),
        Some(How::Key) => w.key = l[0].clone(),
        Some(_) => {
            if l[0].is_empty() && !k.is_some_and(made) {
                return Err("Paste the client ID first.".into());
            }
            (w.client, w.pass) = (l[0].clone(), l[1].clone());
        }
    }
    Ok(w)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::TestShell;
    use std::sync::mpsc::{channel, Receiver};

    fn made(c: Config) -> (Pages, Receiver<Order>, Arc<TestShell>) {
        let ((tx, rx), sh) = (channel(), Arc::new(TestShell::default()));
        (Pages::new(c, tx, sh.clone()), rx, sh)
    }
    fn mind(name: &str, url: &str, model: &str) -> Mind {
        Mind { name: name.into(), url: url.into(), kind: "openai".into(), model: model.into(), ..Default::default() }
    }
    fn two() -> Config {
        Config { minds: vec![mind("One", "http://localhost:11434/v1", "a"), mind("DeepSeek", "https://api.deepseek.com/v1", "b")], welcomed: true, ..Default::default() }
    }
    /// Every part on the page, with the title of its row.
    fn parts(p: &Pages) -> Vec<(String, Part)> {
        p.view().into_iter().flat_map(|g| g.rows).flat_map(|r| r.left.into_iter().chain(r.right).map(move |p| (r.title.clone(), p))).collect()
    }
    fn press(p: &mut Pages, name: &str) -> Vec<Deed> {
        let a = parts(p).into_iter().find_map(|(_, x)| match x {
            Part::Button(n, a) | Part::Main(n, a) | Part::Icon(_, n, a) if n == name => Some(a),
            _ => None,
        });
        let a = a.unwrap_or_else(|| panic!("no {name}")).unwrap_or_else(|| panic!("{name} is grey"));
        p.act(a)
    }
    fn words(p: &Pages) -> String {
        p.view().iter().flat_map(|g| g.rows.iter()).map(|r| format!("{} {} {}\n", r.title, r.note, r.more)).collect()
    }
    fn checked(brain: &str, how: Look, ok: bool, text: &str) -> Event {
        Event::Checked { brain: brain.into(), how, ok: Some(ok), text: text.into(), models: vec![] }
    }

    #[test]
    fn a_new_user_is_led_to_a_brain() {
        let (mut p, _rx, _) = made(Config::default());
        assert_eq!(p.page, Start);
        assert!(p.list().contains(&Start));
        press(&mut p, "Choose…");
        assert_eq!(p.page, Brain);
        assert!(words(&p).contains("Ronin has no brain yet."));
        press(&mut p, "Add a brain…");
        let groq = p.view().into_iter().flat_map(|g| g.rows).find(|r| r.title == "Groq").unwrap();
        let Part::Button(_, Some(a)) = &groq.right[0] else { panic!() };
        p.act(a.clone());
        assert!(words(&p).contains("goes to Groq under your account there") || p.view()[1].foot.contains("goes to Groq under your account there"));
        assert!(parts(&p).iter().any(|x| matches!(&x.1, Part::Link(t, _) if t == "Get one from Groq")));
        p.act(Act::Back);
        p.act(Act::Go(Start));
        p.act(Act::Done);
        assert!(p.config.welcomed && !p.list().contains(&Start));
    }
    #[test]
    fn a_brain_is_tried_before_it_is_kept() {
        let (mut p, rx, sh) = made(two());
        p.turn(Brain);
        assert_eq!(rx.try_iter().count(), 2, "both are looked at");
        p.act(Act::Choose(Box::new(mind("DeepSeek", "https://api.mistral.ai/v1", ""))));
        press(&mut p, "Save");
        assert!(words(&p).contains("already"));
        p.write(Slot::Name, "Mistral");
        press(&mut p, "Save");
        assert!(words(&p).contains("Pick a model first."));
        p.write(Slot::Key, " k1 ");
        p.write(Slot::Model, "m");
        press(&mut p, "Save");
        let Some(Order::Check { key, how: Look::Try, .. }) = rx.try_iter().last() else { panic!() };
        assert_eq!(key.as_deref(), Some("k1"));
        assert_eq!(p.config.minds.len(), 2, "not kept yet");
        p.hear(&checked("Mistral", Look::Try, false, "It refuses the key."));
        assert!(words(&p).contains("It refuses the key.") && p.config.minds.len() == 2);
        assert_eq!(press(&mut p, "Save anyway"), [Deed::Kept]);
        assert_eq!(p.config.minds[2].model, "m");
        assert_eq!(sh.key("Mistral").as_deref(), Some("k1"));
        assert!(matches!(rx.try_iter().last(), Some(Order::Reload)));
        assert!(!format!("{:?}", p.view()).contains("k1"));
    }
    #[test]
    fn a_key_never_goes_to_another_address() {
        let (mut p, rx, sh) = made(two());
        sh.set_key("DeepSeek", Some("old")).unwrap();
        p.turn(Brain);
        p.act(Act::Change("DeepSeek".into()));
        press(&mut p, "Check");
        let Some(Order::Check { key, .. }) = rx.try_iter().last() else { panic!() };
        assert_eq!(key.as_deref(), Some("old"));
        p.hear(&checked("DeepSeek", Look::Try, true, "Works."));
        p.write(Slot::Url, "https://api.other.example/v1");
        press(&mut p, "Check");
        let Some(Order::Check { key, .. }) = rx.try_iter().last() else { panic!() };
        assert_eq!(key.as_deref(), Some(""));
        p.hear(&checked("DeepSeek", Look::Try, true, "Works."));
        press(&mut p, "Save");
        assert_eq!(sh.key("DeepSeek"), None, "the old key belongs to the old address");
    }
    #[test]
    fn a_new_name_takes_the_key_along() {
        let (mut p, _rx, sh) = made(two());
        sh.set_key("DeepSeek", Some("old")).unwrap();
        p.turn(Brain);
        p.act(Act::Change("DeepSeek".into()));
        p.write(Slot::Name, "Work");
        press(&mut p, "Save");
        p.hear(&checked("Work", Look::Try, true, "Works."));
        assert_eq!(p.config.minds.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["One", "Work"]);
        assert_eq!((sh.key("DeepSeek"), sh.key("Work").as_deref()), (None, Some("old")));
    }
    #[test]
    fn order_and_switches() {
        let (mut p, rx, _) = made(two());
        p.turn(Brain);
        press(&mut p, "Move DeepSeek up");
        assert_eq!(p.config.minds[0].name, "DeepSeek");
        p.act(Act::Down("DeepSeek".into()));
        assert_eq!(p.config.minds[1].name, "DeepSeek");
        p.act(Act::Down("DeepSeek".into()));
        assert_eq!(p.config.minds[1].name, "DeepSeek");
        p.act(Act::Use("One".into(), false));
        assert!(p.config.minds[0].off);
        p.act(Act::Careful("One".into(), Asks::Never));
        assert!(p.config.minds[0].ask == Asks::Never && p.config.minds[1].ask == Asks::Serious);
        // Overdrive goes on only after a clear Yes, and off at once.
        assert!(matches!(&p.act(Act::Overdrive(true))[..], [Deed::Sure(..)]) && !p.config.overdrive);
        p.act(Act::Sure(Box::new(Act::Overdrive(true))));
        assert!(p.config.overdrive);
        p.act(Act::Overdrive(false));
        assert!(!p.config.overdrive);
        p.act(Act::Remove("One".into()));
        assert_eq!(p.config.minds.len(), 1);
        rx.try_iter().for_each(drop);
        p.act(Act::Look);
        p.hear(&Event::Near(vec![Found { name: "Ollama".into(), url: "http://localhost:11434/v1".into(), place: "This PC".into(), models: vec!["q".into()] }]));
        press(&mut p, "Add");
        assert_eq!(p.config.minds[1].model, "q");
        assert!(words(&p).contains("Ollama, on this PC"));
    }
    #[test]
    fn a_login_comes_only_when_it_worked() {
        let (mut p, rx, _) = made(two());
        p.turn(Brain);
        p.write(Slot::Login, "Work");
        press(&mut p, "Add Claude…");
        assert!(words(&p).contains("Sign in to Work in your browser"));
        p.hear(&Event::Fetched { text: "Open https://claude.ai/x to sign in".into(), done: false, ok: false });
        assert!(parts(&p).iter().any(|x| x.1 == button("Copy the link", Act::Copy("https://claude.ai/x".into()))));
        assert!(parts(&p).iter().any(|x| matches!(&x.1, Part::Main(n, None) if n == "Send")));
        p.write(Slot::Code, " ab#cd ");
        press(&mut p, "Send");
        assert!(p.at(Slot::Code).is_empty() && rx.try_iter().any(|o| matches!(o, Order::Code(c) if c == "ab#cd")));
        p.hear(&Event::Fetched { text: "Left off.".into(), done: true, ok: false });
        assert_eq!(p.config.minds.len(), 2);
        assert!(rx.try_iter().any(|o| matches!(o, Order::Tidy)));
        p.write(Slot::Login, "Work");
        press(&mut p, "Add Claude…");
        p.hear(&Event::Fetched { text: "Signed in.".into(), done: true, ok: true });
        assert_eq!(p.config.minds[2].name, "Work");
        // Removing it asks first.
        let Some(Deed::Sure(.., a)) = p.act(Act::Remove("Work".into())).pop() else { panic!() };
        assert_eq!(p.config.minds.len(), 3);
        p.act(a);
        assert_eq!(p.config.minds.len(), 2);
    }
    #[test]
    fn a_service_with_its_own_client() {
        let (mut p, rx, _) = made(two());
        p.turn(Connections);
        p.act(Act::Fold("slack".into()));
        p.write(Slot::Client, "id");
        p.write(Slot::Secret, "pass");
        p.act(Act::Connect("slack"));
        let l: Vec<Order> = rx.try_iter().collect();
        let Some(Order::Link(Linking::Add(w))) = l.last() else { panic!("nothing was asked") };
        assert_eq!((&*w.client, &*w.pass), ("id", "pass"));
        assert!(words(&p).contains("Connecting Slack."));
        let e = |state, text: &str| Event::Side { id: (1 << 40) + 1, title: "Connect Slack".into(), state, text: text.into() };
        p.hear(&e(State::Working, "Waiting"));
        p.hear(&e(State::Done, "Slack is connected: ask for something in it."));
        assert!(words(&p).contains("Slack is connected."));
        assert_eq!(p.open, None);
    }
    #[test]
    fn what_the_fields_mean() {
        let l = |a: &str, b: &str, c: &str| [a, b, c].map(String::from);
        let w = wish(None, &l("X", "https://example.com/mcp", "k")).unwrap();
        assert_eq!((&*w.url, &*w.command, &*w.key), ("https://example.com/mcp", "", "k"));
        let w = wish(None, &l("X", "npx -y server", "")).unwrap();
        assert_eq!((&*w.url, &*w.command), ("", "npx -y server"));
        assert!(wish(None, &l("X", "", "")).is_err());
    }
    #[test]
    fn how_he_sounds() {
        let (mut p, _rx, _) = made(two());
        p.turn(Voice);
        let picked = |p: &Pages, t: &str| parts(p).into_iter().find_map(|(n, x)| if let Part::Pick(now, l) = x { (n == t).then_some((now, l.len())) } else { None });
        // Nothing to choose while he only writes.
        assert_eq!(picked(&p, "What he says").unwrap(), ("Only the short result".into(), 0));
        p.act(Act::Speak(true));
        p.act(Act::SpeakAll(true));
        assert_eq!(picked(&p, "What he says").unwrap(), ("Everything he writes".into(), 2));
        assert_eq!(picked(&p, "Voice").unwrap(), ("A: deepest".into(), 3));
        assert!(words(&p).contains("Until it is on this PC, he speaks with the voice of Windows."));
        p.rest.voices = vec![("d".into(), "David (English)".into())];
        p.act(Act::VoiceFrom("windows"));
        assert_eq!(picked(&p, "Voice").unwrap(), ("The usual one".into(), 2));
        p.act(Act::WindowsVoice("d".into()));
        assert_eq!(picked(&p, "Voice").unwrap().0, "David (English)");
        // A server of your own, with a key that goes into the safe.
        p.act(Act::VoiceFrom("server"));
        assert!(p.write(Slot::VoiceUrl, "localhost:8080"));
        p.write(Slot::VoiceKey, "secret");
        assert_eq!(press(&mut p, "Check"), [Deed::Voices]);
        assert!(words(&p).contains("Checking…") && p.typed(Slot::VoiceKey).is_empty());
        p.voices(Ok(vec!["de_1".into(), "en_female".into()]));
        assert_eq!((p.config.voice_name.as_str(), picked(&p, "Voice").unwrap()), ("en_female", ("en_female".into(), 2)));
        assert!(words(&p).contains("Connected, 2 voices"));
        press(&mut p, "Remove key");
        assert!(!parts(&p).iter().any(|x| matches!(&x.1, Part::Button(t, _) if t == "Remove key")));
        p.voices(Err("The voice server is busy.".into()));
        assert!(words(&p).contains("Voice name") && words(&p).contains("is busy"));
        // While he learns your voice, the text to read stands there.
        p.rest.read = Some(0.5);
        assert!(words(&p).contains("remind me at half past six"));
        assert_eq!(press(&mut p, "Cancel"), [Deed::Read(false)]);
    }
    #[test]
    fn who_codes_and_who_may_use_his_hands() {
        let (mut p, _rx, _) = made(two());
        let picked = |p: &Pages, t: &str| parts(p).into_iter().find_map(|(n, x)| if let Part::Pick(now, l) = x { (n == t).then_some((now, l)) } else { None });
        p.turn(Coding);
        p.act(Act::Strong(Job::Code, Strong::Never));
        assert_eq!(picked(&p, "Coding is done by").unwrap().0, "The same brain as everything else");
        assert_eq!(picked(&p, "Long jobs are done by").unwrap().0, "Ask me once");
        // Without T3 Code there is nothing about it.
        assert!(picked(&p, "Done by").is_none());
        p.workers = Some(vec![]);
        assert!(words(&p).contains("Nothing is signed in in T3 Code yet."));
        let w = |id: &str, name: &str, claude, models: &[&str]| Worker { id: id.into(), name: name.into(), claude, models: models.iter().map(|m| (m.to_string(), m.to_uppercase())).collect() };
        p.workers = Some(vec![w("claude2", "Claude 2", true, &[]), w("codex", "ChatGPT", false, &["big", "small"])]);
        assert_eq!(picked(&p, "Done by").unwrap().0, "Missing: claudeAgent");
        assert_eq!(picked(&p, "Model").unwrap().0, "Opus 5.6");
        assert_eq!(picked(&p, "Model").unwrap().1[0].0, "Haiku 5.5, fastest");
        p.act(Act::Coder("codex".into()));
        assert_eq!((picked(&p, "Done by").unwrap().0, picked(&p, "Model").unwrap().0), ("ChatGPT".into(), "BIG".into()));
        p.act(Act::CoderModel("small".into()));
        p.act(Act::Coder("codex".into()));
        assert_eq!(p.config.coder_model, "small");
        p.act(Act::Coder("claude2".into()));
        assert_eq!(p.config.coder_model, "claude-opus-5-6");
        p.turn(General);
        let copies = |p: &Pages| parts(p).into_iter().filter(|x| matches!(&x.1, Part::Button(t, _) if t == "Copy")).count();
        assert_eq!(copies(&p), 0);
        p.act(Act::Lend(true));
        assert!(p.config.lend && copies(&p) == 3);
    }
    #[test]
    fn every_page_has_something() {
        let (mut p, _rx, _) = made(two());
        for x in Page::ALL {
            p.turn(x);
            assert!(!p.view().is_empty(), "{}", x.name());
        }
        assert_eq!(keys("ctrl+alt+space"), "Ctrl+Alt+Space");
    }
}
