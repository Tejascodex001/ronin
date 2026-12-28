//! What goes between the panel and the core. The core runs on its own threads; the panel only sends orders and draws what it hears.
use crate::brain::{Answer, Brain};
use crate::config::Config;
use crate::desk::{Res, Shell};
use crate::{local, login};
use crate::side;
use crate::trail;
use crate::tools::{Front, Hands, Maker, Seed};
use crate::wire::{Stop, Wire};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod timed;
pub use timed::Keeper;

#[derive(Debug, Clone)]
pub enum Order {
    /// A request, typed or said.
    Ask(String),
    /// Your answer to the question with this number.
    Reply { id: u64, yes: bool },
    /// An answer to `Event::Choice`: the number of the one you want, from 1. 0: none of them.
    Pick { id: u64, n: usize },
    Stop,
    /// Only this job beside the others, or the sign-in to a service. 0: the job at hand, and what runs beside it goes on.
    Halt(u64),
    /// The panel was opened, so a request is likely to follow.
    Wake,
    /// Forget the talk and start afresh.
    New,
    /// The settings were changed and saved.
    Reload,
    /// Look after a brain, also one that isn't saved yet; `Event::Checked` comes back. `key`: use this one instead of the saved one.
    Check { mind: Box<crate::config::Mind>, key: Option<String>, how: How },
    /// Sign in to Claude or ChatGPT with the company's own program; `Event::Fetched` tells how it goes, `Unfetch` leaves off.
    SignIn(Box<crate::config::Mind>),
    /// The code that the page of the company shows when it can't hand it over by itself.
    Code(String),
    /// Sign out of the logins that were taken off the list.
    Tidy,
    /// Look for models on this PC and your own computers; `Event::Near` comes back.
    Near,
    /// Get the brain that runs on this computer; `Event::Fetched` tells how far it is.
    Fetch,
    /// Connect a service, sign in to it again or take it off. Shows as a job beside the others.
    Link(Linking),
    /// Leave off getting it. What is here so far stays for the next time.
    Unfetch,
    /// Take it off the computer again.
    Drop,
    /// The quick model for everyday words; `Event::Small` tells how it goes.
    Small(crate::sense::Do),
    /// Get the sharp eyes, or leave that off.
    Eyes(bool),
    Quit,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum How {
    /// Only whether it is there. Asks nothing of the model, so it costs nothing.
    Knock,
    /// It has to use a real tool once.
    Try,
    /// Which models it has.
    List,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Linking {
    Add(Box<crate::links::Wish>),
    /// The number of the connection, and its name.
    Again(String, String),
    Remove(String, String),
}
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// He begins with this request.
    Begun(String),
    /// What he does right now, one short line.
    Step(String),
    /// The answer so far, whole each time. Markdown.
    Words(String),
    /// The finished answer. `ok` is false when it is only a trouble to tell.
    Answer { text: String, by: String, ok: bool },
    /// Must be shown whole and answered by you. `serious`: No is the button that Enter presses.
    Question { id: u64, title: String, detail: String, serious: bool },
    /// Must be answered by you too: one of these, each with a title and a note, or none.
    Choice { id: u64, title: String, detail: String, options: Vec<(String, String)> },
    /// The question is over: answered, here or on the phone, or stopped.
    Over(u64),
    /// A file he worked with. Its name in an answer can be clicked.
    Thing(std::path::PathBuf),
    /// What he found: files and pages to click, the best first.
    Hits(Vec<crate::web::Hit>),
    /// Models found near you, after `Order::Near`.
    Near(Vec<crate::near::Found>),
    /// The settings were changed by what you said.
    Changed,
    /// The job at hand is over.
    Idle,
    /// A job beside it. Sent whole each time something about it changed.
    Side { id: u64, title: String, state: State, text: String },
    /// `ok` is None when there is nothing good or bad to tell.
    Checked { brain: String, how: How, ok: Option<bool>, text: String, models: Vec<crate::wire::Model> },
    /// `done`: nothing more follows. `ok`: the brain is here and ready.
    Fetched { text: String, done: bool, ok: bool },
    Small(crate::sense::News),
    Eyes(crate::eyes::News),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Waiting,
    /// `text` is what he does right now. In the others it is the result.
    Working,
    Done,
    Failed,
    Stopped,
}
/// Sends to the core and wakes the panel up when something comes back.
pub struct Link {
    pub orders: Sender<Order>,
    pub events: std::sync::mpsc::Receiver<Event>,
    pub plans: Option<Arc<Keeper>>,
}

/// What the worker and the one who hears the orders share.
#[derive(Default)]
struct Shared {
    busy: AtomicBool,
    fresh: AtomicBool,
    reload: AtomicBool,
    /// When you last wanted something.
    used: Mutex<Option<Instant>>,
}
/// The questions of all jobs. You see one at a time; the next job waits until that one is answered.
#[derive(Default)]
struct Asks {
    open: Mutex<()>,
    /// The answer is a number: 0 for No or none of them, 1 for Yes or the first.
    slot: Mutex<Option<(u64, Sender<usize>)>>,
    count: AtomicU64,
}
/// Held while the brain for this computer is fetched or taken away.
static GETTING: Mutex<()> = Mutex::new(());
struct Stage {
    events: Mutex<Sender<Event>>,
    asks: Arc<Asks>,
    stop: Stop,
    /// The job at hand can start others.
    crew: Option<Arc<Crew>>,
    /// The number and name of a job beside it.
    side: Option<(u64, String)>,
    /// The talk with you can change what is scheduled. The jobs it starts can't.
    plans: Option<Arc<Keeper>>,
    /// Nobody is there, so every question is a No.
    alone: bool,
}
impl Stage {
    fn send(&self, e: Event) {
        let _ = self.events.lock().unwrap_or_else(|e| e.into_inner()).send(e);
    }
    /// Asks you and waits. None when it was stopped, or nobody is there.
    fn put(&self, title: &str, event: impl FnOnce(u64, String) -> Event) -> Option<usize> {
        if self.alone {
            return None;
        }
        let _mine = loop {
            match self.asks.open.try_lock() {
                Ok(g) => break g,
                Err(std::sync::TryLockError::Poisoned(g)) => break g.into_inner(),
                Err(_) if self.stop.load(SeqCst) => return None,
                Err(_) => std::thread::sleep(Duration::from_millis(30)),
            }
        };
        let id = self.asks.count.fetch_add(1, SeqCst) + 1;
        let (tx, rx) = channel();
        *self.asks.slot.lock().unwrap() = Some((id, tx));
        let title = self.side.as_ref().map_or(title.to_string(), |s| format!("{}: {title}", s.1));
        self.send(event(id, title.clone()));
        let n = loop {
            if self.stop.load(SeqCst) {
                break None;
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(n) => break Some(n),
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => break None,
            }
        };
        *self.asks.slot.lock().unwrap() = None;
        // Also when it was answered: that may have been on the phone.
        self.send(Event::Over(id));
        let title = if self.crew.is_none() && self.side.is_none() { "Guest question" } else if title.starts_with("Which thread in ") { "Which thread?" } else { &title };
        trail::add(&format!("  asked: {title} -> {}", match n { Some(0) => "no".into(), Some(1) => "yes, or the first".into(), Some(n) => format!("number {n}"), None => "stopped".to_string() }));
        n
    }
}
impl Front for Stage {
    fn step(&self, t: &str) {
        self.send(match &self.side {
            Some((id, title)) => Event::Side { id: *id, title: title.clone(), state: State::Working, text: t.into() },
            None => Event::Step(t.into()),
        });
    }
    fn words(&self, t: &str) {
        if self.side.is_none() {
            self.send(Event::Words(t.into()));
        }
    }
    fn confirm(&self, title: &str, detail: &str, serious: bool) -> bool {
        self.put(title, |id, title| Event::Question { id, title, detail: detail.into(), serious }) == Some(1)
    }
    fn choose(&self, title: &str, detail: &str, options: &[(String, String)]) -> Option<usize> {
        self.put(title, |id, title| Event::Choice { id, title, detail: detail.into(), options: options.to_vec() })?.checked_sub(1).filter(|n| *n < options.len())
    }
    fn thing(&self, p: &std::path::Path) {
        self.send(Event::Thing(p.into()));
    }
    fn found(&self, l: &[crate::web::Hit]) {
        if self.side.is_none() && !l.is_empty() {
            self.send(Event::Hits(l.iter().take(8).cloned().collect()));
        }
    }
    fn command(&self, detail: &str) -> bool {
        self.confirm("Run this command?", detail, true)
    }
    fn plans(&self) -> Option<Arc<Keeper>> {
        self.plans.clone()
    }
    fn settle(&self, f: &dyn Fn(&mut Config)) {
        if self.plans.is_some() {
            let mut c = Config::load();
            f(&mut c);
            // The tests leave your settings alone.
            if cfg!(test) || c.save().is_ok() {
                self.send(Event::Changed);
            }
        }
    }
    fn beside(&self, title: &str, job: Seed) -> Res<()> {
        match &self.crew {
            Some(c) => c.begin(title, job, String::new()),
            None => Err("You are a side job yourself, or one at a set time. Do it all here.".into()),
        }
    }
}
struct Side {
    id: u64,
    title: String,
    stop: Stop,
    state: State,
    /// Until it begins.
    seed: Option<Seed>,
    main: String,
}
/// The jobs beside the one at hand.
struct Crew {
    shell: Arc<dyn Shell>,
    make: Maker,
    events: Mutex<Sender<Event>>,
    asks: Arc<Asks>,
    turn: Arc<Mutex<()>>,
    /// Overdrive is on. All jobs look here, so switching it off counts at once.
    free: Arc<AtomicBool>,
    list: Mutex<Vec<Side>>,
    count: AtomicU64,
    /// What they found, for the brain at hand to know with your next question.
    /// True: it read what strangers wrote.
    told: Mutex<Vec<(String, String, bool)>>,
    config: fn() -> Config,
}
/// So many run at once. A model on this computer thinks about one thing at a time.
fn room(c: &Config) -> usize {
    match c.minds.first() {
        None => 0,
        Some(m) if crate::quirks::here(m) && !crate::config::testing() && !cfg!(test) => 0,
        Some(m) if crate::quirks::mine(m) => 1,
        Some(_) => 2,
    }
}
impl Crew {
    fn send(&self, e: Event) {
        let _ = self.events.lock().unwrap_or_else(|e| e.into_inner()).send(e);
    }
    fn begin(self: &Arc<Self>, title: &str, seed: Seed, main: String) -> Res<()> {
        if room(&(self.config)()) == 0 {
            return Err("The brain on this PC does one thing at a time. Do it yourself, one after the other.".into());
        }
        let title = if title.trim().is_empty() { side::name(&seed.job) } else { title.trim().to_string() };
        let mut l = self.list.lock().unwrap();
        if l.iter().filter(|s| s.state == State::Waiting || s.state == State::Working).count() >= 6 {
            return Err("Six side jobs are at work already. Do it yourself, or tell the user to ask again later.".into());
        }
        l.retain(|s| s.state == State::Waiting || s.state == State::Working);
        let id = self.count.fetch_add(1, SeqCst) + 1;
        l.push(Side { id, title: title.clone(), stop: Stop::default(), state: State::Waiting, seed: Some(seed), main });
        drop(l);
        trail::add(&format!("BESIDE {title}"));
        self.send(Event::Side { id, title, state: State::Waiting, text: String::new() });
        self.launch();
        Ok(())
    }
    /// As many as fit begin, the others wait for their turn.
    fn launch(self: &Arc<Self>) {
        let c = (self.config)();
        let mut l = self.list.lock().unwrap();
        let free = room(&c).saturating_sub(l.iter().filter(|s| s.state == State::Working).count());
        for s in l.iter_mut().filter(|s| s.state == State::Waiting).take(free) {
            s.state = State::Working;
            let (Some(seed), crew, c) = (s.seed.take(), self.clone(), c.clone()) else { continue };
            let (id, title, stop, main) = (s.id, s.title.clone(), s.stop.clone(), s.main.clone());
            let went = std::thread::Builder::new().name("beside".into()).spawn(move || {
                let events = Mutex::new(crew.events.lock().unwrap().clone());
                let stage = Arc::new(Stage { events, asks: crew.asks.clone(), stop: stop.clone(), crew: None, side: Some((id, title)), plans: None, alone: false });
                stage.step("Working");
                let mut hands = Hands::new(stop.clone(), crew.shell.clone(), stage.clone(), c, crew.make.clone());
                (hands.turn, hands.free) = (crew.turn.clone(), crew.free.clone());
                let mut b = Brain::twin(hands, Arc::new(wire(&crew.shell, stop.clone(), Some(stage))), &seed);
                let a = answer(&mut b, &seed.job, seed.yours, &side::note(&main), true);
                crew.over(id, &seed.job, a, b.hands.talk.saw_outside);
            });
            if went.is_err() {
                s.state = State::Failed;
            }
        }
    }
    fn over(self: &Arc<Self>, id: u64, job: &str, a: Answer, foreign: bool) {
        let mut l = self.list.lock().unwrap();
        let Some(s) = l.iter_mut().find(|s| s.id == id) else { return };
        let stopped = s.stop.load(SeqCst);
        s.state = if stopped { State::Stopped } else if a.ok { State::Done } else { State::Failed };
        let text = if stopped { "Stopped.".into() } else if a.text.trim().is_empty() { "It ended without an answer, so I can't say that it worked.".into() } else { a.text };
        let e = Event::Side { id, title: s.title.clone(), state: s.state, text: text.clone() };
        trail::add(&format!("SIDE {}: {:?}, SAID {text}", s.title, s.state));
        drop(l);
        if !stopped {
            self.told.lock().unwrap().push((job.split("\n(The app").next().unwrap_or_default().into(), format!("(in a side job) {text}"), foreign));
        }
        self.send(e);
        self.launch();
    }
    /// Ends these, or all of them.
    fn halt(&self, which: Option<&[u64]>) {
        let mut gone = vec![];
        for s in self.list.lock().unwrap().iter_mut().filter(|s| which.is_none_or(|w| w.contains(&s.id))) {
            s.stop.store(true, SeqCst);
            if s.state == State::Waiting {
                s.state = State::Stopped;
                gone.push(Event::Side { id: s.id, title: s.title.clone(), state: State::Stopped, text: "Stopped.".into() });
            }
        }
        gone.into_iter().for_each(|e| self.send(e));
    }
    fn running(&self) -> Vec<(u64, String)> {
        self.list.lock().unwrap().iter().filter(|s| s.state == State::Waiting || s.state == State::Working).map(|s| (s.id, s.title.clone())).collect()
    }
    /// For the brain at hand: what runs beside it.
    fn besides(&self) -> String {
        let l: Vec<_> = self.running().into_iter().map(|s| format!("\"{}\"", s.1)).collect();
        if l.is_empty() { String::new() } else { format!("\n(The app: running beside this, each with its own brain: {}. They tell their results by themselves.)", l.join(", ")) }
    }
}
enum Job {
    Ask(String),
    Wake,
}
fn wire(shell: &Arc<dyn Shell>, stop: Stop, front: Option<Arc<Stage>>) -> Wire {
    let s = shell.clone();
    let mut w = Wire::new(stop, Box::new(move |n| s.key(n)), false);
    w.note = Box::new(move |t| {
        if let (Some(f), Some(s)) = (&front, t.strip_prefix("  step: ")) {
            f.step(s);
        } else if let (Some(f), Some((n, _))) = (&front, t.trim().split_once(" stumbled, trying again")) {
            f.step(&format!("The line to {n} is bad, trying again"));
        }
        if !t.starts_with("  step: ") {
            trail::add(&format!("  {}", t.trim()));
        }
    });
    w
}
fn look(m: &crate::config::Mind, key: Option<String>, how: How, shell: &Arc<dyn Shell>) -> (Option<bool>, String, Vec<crate::wire::Model>) {
    let mut w = wire(shell, Stop::default(), None);
    if let Some(k) = key {
        w.keys = Box::new(move |_| Some(k.clone()));
    }
    let own = login::who(m).is_some();
    match how {
        How::Try => {
            let (ok, text) = w.check(m);
            (Some(ok), text, vec![])
        }
        How::Knock if own => match login::signed_in(m) {
            Ok((true, of)) => (Some(true), if of.is_empty() { "Signed in".into() } else { format!("Signed in · {of}") }, vec![]),
            Ok(_) => (Some(false), "Signed out".into(), vec![]),
            Err(e) => (Some(false), e, vec![]),
        },
        How::Knock if local::ours(m) => {
            let here = local::installed();
            (Some(here), if here { "Ready on this PC" } else { "It isn't downloaded yet" }.into(), vec![])
        }
        _ => match w.models(m, 6.0) {
            Ok(l) if how == How::Knock => (Some(true), "Connected".into(), l),
            Ok(l) => {
                let n = l.len();
                (None, if n == 0 { "It has no list. Type the name of the model.".into() } else { format!("{n} model{}. Click Pick to choose one.", if n == 1 { "" } else { "s" }) }, l)
            }
            Err(crate::wire::Trouble::Status(404 | 405 | 501, ..)) if how == How::Knock => (Some(true), "Connected".into(), vec![]),
            Err(crate::wire::Trouble::Status(404 | 405 | 501, ..)) => (None, "It has no list. Type the name of the model.".into(), vec![]),
            Err(crate::wire::Trouble::Line(..)) => (Some(false), "Can't be reached. Is the address right, and is the server running?".into(), vec![]),
            Err(e) => (Some(false), e.say(), vec![]),
        },
    }
}
/// Nothing runs and nothing is opened before the first order: two threads that sleep.
pub fn start(shell: Arc<dyn Shell>, make: Maker) -> Res<Link> {
    crate::day::ring(shell.clone());
    begin(shell, make, Config::used, crate::config::dir().join("schedules.json"))
}
/// Only the schedule, for the panel's demo.
#[cfg(windows)]
pub fn keeper(shell: Arc<dyn Shell>, file: std::path::PathBuf) -> Res<Arc<Keeper>> {
    begin(shell, Arc::new(|_| Err("Only a demo.".into())), Config::default, file)?.plans.ok_or("No schedule.".into())
}
/// Works on a connection while everything else goes on.
fn link(id: u64, what: Linking, stage: &Stage, shell: &Arc<dyn Shell>, stop: &Stop) {
    use crate::links;
    let name = match &what {
        Linking::Add(w) if w.name.trim().is_empty() => "A service".into(),
        Linking::Add(w) => w.name.clone(),
        Linking::Again(_, n) | Linking::Remove(_, n) => n.clone(),
    };
    let tell = |state, text: String| stage.send(Event::Side { id, title: name.clone(), state, text });
    tell(State::Working, if matches!(what, Linking::Remove(..)) { "Disconnecting" } else { "Connecting. If your browser opens, sign in there" }.into());
    let r = match &what {
        Linking::Add(w) => links::add(w, shell, stop).map(|i| format!("{} is connected. It can do {}: ask for something in it.", i.name, i.can().replace("tool", "thing"))),
        Linking::Again(i, n) => links::again(i, shell, stop).map(|_| format!("{n} is signed in again.")),
        Linking::Remove(i, _) => links::remove(i, shell).map_err(links::Snag::Text),
    };
    match r {
        Ok(t) => tell(State::Done, t),
        Err(links::Snag::Stopped) => tell(State::Stopped, "Stopped. Nothing was changed.".into()),
        Err(e) => tell(State::Failed, e.to_string()),
    }
}
fn begin(shell: Arc<dyn Shell>, make: Maker, config: fn() -> Config, file: std::path::PathBuf) -> Res<Link> {
    let (orders, inbox) = channel::<Order>();
    let (tx, events) = channel();
    let (jobs, work) = channel::<Job>();
    let stop = Stop::default();
    let shared = Arc::new(Shared::default());
    let nudges = Arc::new(Mutex::new(Vec::<String>::new()));
    let asks = Arc::new(Asks::default());
    let crew = Arc::new(Crew { shell: shell.clone(), make: make.clone(), events: Mutex::new(tx.clone()), asks: asks.clone(), turn: Default::default(), free: Arc::new(AtomicBool::new(config().overdrive)), list: Default::default(), count: Default::default(), told: Default::default(), config });
    let plans = Keeper::new(file, crew.clone(), shared.clone());
    let stage = Arc::new(Stage { events: Mutex::new(tx), asks: asks.clone(), stop: stop.clone(), crew: Some(crew.clone()), side: None, plans: Some(plans.clone()), alone: false });
    let keeper = plans.clone();
    // What the job at hand is, and what one beside it would begin with.
    let now = Arc::new(Mutex::new((String::new(), Seed::default())));
    let (cr, nw) = (crew.clone(), now.clone());
    let (s, n, st, sh) = (shared.clone(), nudges.clone(), stage.clone(), shell.clone());
    let halt = stop.clone();
    std::thread::Builder::new()
        .name("work".into())
        .spawn(move || {
            let mut brain: Option<Brain> = None;
            while let Ok(job) = work.recv() {
                let b = brain.get_or_insert_with(|| {
                    s.reload.store(false, SeqCst);
                    let mut hands = Hands::new(halt.clone(), sh.clone(), st.clone(), config(), make.clone());
                    (hands.turn, hands.free) = (cr.turn.clone(), cr.free.clone());
                    Brain::new(hands, Arc::new(wire(&sh, halt.clone(), Some(st.clone()))), n.clone())
                });
                let mut next = match job {
                    Job::Wake => {
                        ready(b, &s, &n, config);
                        b.wake();
                        crate::sense::wake(&b.hands.config.small, &b.hands.config.minds);
                        continue;
                    }
                    Job::Ask(t) => Some(t),
                };
                while let Some(t) = next.take() {
                    ready(b, &s, &n, config);
                    for (job, did, foreign) in std::mem::take(&mut *cr.told.lock().unwrap()) {
                        b.beside(&job, &did);
                        if foreign {
                            // What a stranger wrote may stand in it, word for word.
                            crate::outside::mark("read_page", &did, did.len() + 1000, &mut b.hands.talk);
                        }
                    }
                    *nw.lock().unwrap() = (t.clone(), b.seed(""));
                    st.send(Event::Begun(t.clone()));
                    trail::add(&format!("ASKED {t}"));
                    let t0 = Instant::now();
                    let a = answer(b, &t, true, &cr.besides(), true);
                    *s.used.lock().unwrap() = Some(Instant::now());
                    trail::add(&format!("SAID {} ({}, {}s)", crate::text::first(&a.text, 300), a.by, t0.elapsed().as_secs()));
                    st.send(Event::Answer { text: a.text, by: a.by, ok: a.ok });
                    // Something said in the last moment, too late for this job, is a request of its own.
                    let mut l = n.lock().unwrap();
                    if l.is_empty() {
                        s.busy.store(false, SeqCst);
                    } else {
                        halt.store(false, SeqCst);
                        next = Some(std::mem::take(&mut *l).join("\n"));
                    }
                }
                st.send(Event::Idle);
            }
        })
        .map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("orders".into())
        .stack_size(256 << 10)
        .spawn(move || {
            let mut door = None;
            let lend = |door: &mut Option<crate::lend::Door>| {
                if !config().lend { *door = None; return }
                if door.is_some() { return }
                let (c, s, k) = (crew.clone(), shared.clone(), keeper.clone());
                let busy = Arc::new(move || s.busy.load(SeqCst) || k.at().is_some() || !c.running().is_empty());
                let c = crew.clone();
                let make = Arc::new(move |stop: Stop| {
                    let front = Arc::new(Stage { events: Mutex::new(c.events.lock().unwrap().clone()), asks: c.asks.clone(), stop: stop.clone(), crew: None, side: None, plans: None, alone: false });
                    let mut h = Hands::new(stop, c.shell.clone(), front, config(), c.make.clone());
                    h.turn = c.turn.clone();
                    h
                });
                match crate::lend::Door::open(crew.shell.clone(), make, busy) {
                    Ok(d) => *door = Some(d),
                    Err(_) => trail::add("Could not open the local connection for agents."),
                }
            };
            lend(&mut door);
            let mut leave = Stop::default();
            // For the quick model: getting it, and trying one.
            let (mut fetch, mut trial, mut sharp) = (Stop::default(), Stop::default(), Stop::default());
            let mut code = None::<std::sync::mpsc::Sender<String>>;
            let (mut part, mut links) = (Stop::default(), 0);
            while let Ok(o) = inbox.recv() {
                if matches!(o, Order::Ask(_) | Order::Stop | Order::New | Order::Halt(0) | Order::Quit) {
                    if let Some(d) = &door { d.halt(matches!(o, Order::Stop | Order::Halt(0))) }
                }
                match o {
                    Order::Ask(t) if t.trim().is_empty() => {}
                    Order::Ask(t) => {
                        *shared.used.lock().unwrap() = Some(Instant::now());
                        let at = keeper.at();
                        if let Some(l) = side::halted(&t, &crew.running().into_iter().chain(at.clone()).collect::<Vec<_>>()) {
                            crew.halt(Some(&l));
                            if at.is_some_and(|a| l.contains(&a.0)) {
                                keeper.halt();
                            }
                            continue;
                        }
                        if shared.busy.load(SeqCst) {
                            let (main, mut seed) = now.lock().unwrap().clone();
                            if side::apart(&t, &main) {
                                (seed.job, seed.yours) = (t.clone(), true);
                                if crew.begin("", seed, main).is_ok() {
                                    continue;
                                }
                            }
                        }
                        // Under one lock with the worker's last look, so nothing falls between the two.
                        let mut l = nudges.lock().unwrap();
                        if shared.busy.swap(true, SeqCst) {
                            trail::add(&format!("ALSO {t}"));
                            l.push(t);
                            stage.step("Heard you, taking it along");
                        } else {
                            keeper.aside();
                            stop.store(false, SeqCst);
                            let _ = jobs.send(Job::Ask(t));
                        }
                    }
                    Order::Reply { .. } | Order::Pick { .. } => {
                        let (id, which) = match o { Order::Reply { id, yes } => (id, yes as usize), Order::Pick { id, n } => (id, n), _ => continue };
                        if let Some((n, tx)) = &*asks.slot.lock().unwrap() {
                            if *n == id {
                                let _ = tx.send(which);
                            }
                        }
                    }
                    Order::Stop | Order::New | Order::Halt(0) => {
                        if matches!(o, Order::Stop) {
                            keeper.halt();
                            crew.halt(None);
                            part.store(true, SeqCst);
                        }
                        if !matches!(o, Order::New) {
                            trail::add("STOP");
                        }
                        let mut l = nudges.lock().unwrap();
                        l.clear();
                        if matches!(o, Order::New) {
                            shared.fresh.store(true, SeqCst);
                        }
                        if shared.busy.load(SeqCst) {
                            stop.store(true, SeqCst);
                        }
                    }
                    Order::Halt(id) if id >= 1 << 40 => part.store(true, SeqCst),
                    Order::Halt(id) if keeper.at().is_some_and(|a| a.0 == id) => keeper.halt(),
                    Order::Halt(id) => crew.halt(Some(&[id])),
                    Order::Wake => {
                        if !shared.busy.load(SeqCst) {
                            let _ = jobs.send(Job::Wake);
                        }
                    }
                    Order::Reload => {
                        let on = config().overdrive;
                        if crew.free.swap(on, SeqCst) != on {
                            trail::add(if on { "OVERDRIVE ON" } else { "OVERDRIVE OFF" });
                        }
                        lend(&mut door);
                        shared.reload.store(true, SeqCst)
                    }
                    Order::Check { mind, key, how } => {
                        let (stage, shell) = (stage.clone(), shell.clone());
                        let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
                            let (ok, text, models) = look(&mind, key, how, &shell);
                            stage.send(Event::Checked { brain: mind.name.clone(), how, ok, text, models });
                        });
                    }
                    Order::Near => {
                        let stage = stage.clone();
                        let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || stage.send(Event::Near(crate::near::look(&Stop::default()))));
                    }
                    Order::Fetch => {
                        // One at a time; the order that comes while it runs is only a second click.
                        let Ok(one) = GETTING.try_lock() else { continue };
                        drop(one);
                        leave = Stop::default();
                        let (stage, leave) = (stage.clone(), leave.clone());
                        let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
                            let _one = GETTING.lock().unwrap_or_else(|e| e.into_inner());
                            let mut tell = |t: String| stage.send(Event::Fetched { text: t, done: false, ok: false });
                            // Started once, so a part that is missing on this computer is known now and not at the first request.
                            let r = local::get(&leave, &mut tell).and_then(|_| {
                                tell("Trying it out".into());
                                local::door(&leave, None, &|_| {}).map_err(|e| e.say())?;
                                // Read now and kept on the disk, so not even the first request waits for it.
                                tell("Getting ready for the first request".into());
                                crate::brain::first_read(&leave);
                                if leave.load(SeqCst) { Err(String::new()) } else { Ok(()) }
                            });
                            let (text, ok) = match r {
                                Ok(_) => ("The brain on this PC is ready.".into(), true),
                                Err(_) if leave.load(SeqCst) => ("Left off. What is here stays for the next time.".into(), false),
                                Err(e) => (e, false),
                            };
                            stage.send(Event::Fetched { text, done: true, ok });
                        });
                    }
                    Order::SignIn(m) => {
                        let Ok(one) = GETTING.try_lock() else { continue };
                        drop(one);
                        leave = Stop::default();
                        let (tx, typed) = channel();
                        code = Some(tx);
                        let (stage, leave) = (stage.clone(), leave.clone());
                        let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
                            let _one = GETTING.lock().unwrap_or_else(|e| e.into_inner());
                            let r = login::sign_in(&m, &leave, &typed, &mut |t| stage.send(Event::Fetched { text: t, done: false, ok: false }));
                            let (ok, text) = (r.is_ok(), r.unwrap_or_else(|e| e));
                            stage.send(Event::Fetched { text: format!("{}: {text}", m.name), done: true, ok });
                        });
                    }
                    Order::Code(c) => {
                        if let Some(tx) = &code {
                            let _ = tx.send(c);
                        }
                    }
                    Order::Tidy => {
                        // Not while somebody signs in: that one stands in no list yet.
                        let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(|| {
                            if let Ok(_one) = GETTING.try_lock() {
                                login::tidy(&Config::load().minds);
                            }
                        });
                    }
                    Order::Link(what) => {
                        if part.load(SeqCst) {
                            part = Stop::default();
                        }
                        links += 1;
                        // Far from the numbers of the side jobs.
                        let (id, stage, part, shell) = ((1 << 40) + links, stage.clone(), part.clone(), shell.clone());
                        let _ = std::thread::Builder::new().name("link".into()).spawn(move || link(id, what, &stage, &shell, &part));
                    }
                    Order::Unfetch => leave.store(true, SeqCst),
                    Order::Small(d) => {
                        use crate::sense::{self, Do, News};
                        let which = if matches!(d, Do::Get | Do::Leave) { &mut fetch } else { &mut trial };
                        which.store(true, SeqCst);
                        *which = Stop::default();
                        let (stage, stop) = (stage.clone(), which.clone());
                        match d {
                            Do::Leave | Do::Stop => {}
                            Do::Remove => sense::remove(),
                            Do::Get => {
                                let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
                                    let r = sense::get(&stop, &|x| stage.send(Event::Small(News::Getting(x))));
                                    stage.send(Event::Small(News::Got(r.map_err(|e| if stop.load(SeqCst) { String::new() } else { e }))));
                                });
                            }
                            Do::Check(p, key) => {
                                let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
                                    let (p, how, l) = sense::check(&p, &key, &stop, &|x| stage.send(Event::Small(News::Trying(x))));
                                    stage.send(Event::Small(News::Tried(Box::new(p), how, l)));
                                });
                            }
                        }
                    }
                    Order::Eyes(get) => {
                        use crate::eyes::{self, News};
                        sharp.store(true, SeqCst);
                        sharp = Stop::default();
                        let (stage, stop) = (stage.clone(), sharp.clone());
                        if get {
                            let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
                                let r = eyes::get(&stop, &|x| stage.send(Event::Eyes(News::Getting(x))));
                                stage.send(Event::Eyes(News::Got(r.or_else(|e| if stop.load(SeqCst) { Ok(()) } else { Err(e) }))));
                            });
                        }
                    }
                    Order::Drop => {
                        leave.store(true, SeqCst);
                        let stage = stage.clone();
                        let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
                            let _one = GETTING.lock().unwrap_or_else(|e| e.into_inner());
                            let text = local::remove().err().unwrap_or_else(|| "The brain on this PC is gone.".into());
                            stage.send(Event::Fetched { text, done: true, ok: false });
                        });
                    }
                    Order::Quit => {
                        keeper.halt();
                        crew.halt(None);
                        stop.store(true, SeqCst);
                        leave.store(true, SeqCst);
                        fetch.store(true, SeqCst);
                        trial.store(true, SeqCst);
                        local::end();
                        sharp.store(true, SeqCst);
                        crate::sense::quit();
                        crate::eyes::quit();
                        crate::servers::end(None);
                        // A recording is saved, not lost.
                        let _ = crew.shell.record(None);
                        break;
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Link { orders, events, plans: Some(plans) })
}
fn ready(b: &mut Brain, s: &Shared, nudges: &Mutex<Vec<String>>, config: fn() -> Config) {
    if s.fresh.swap(false, SeqCst) {
        let keep = std::mem::take(&mut *nudges.lock().unwrap());
        b.forget();
        *nudges.lock().unwrap() = keep;
    }
    if s.reload.swap(false, SeqCst) {
        b.reload(config());
    }
}
/// A mistake of ours in one job must not take the whole app down with it.
fn answer(b: &mut Brain, t: &str, yours: bool, more: &str, swift: bool) -> Answer {
    let a = tried(b, t, yours, more, swift);
    b.hands.rest();
    if b.hands.stop.load(SeqCst) {
        crate::servers::end(Some(&b.hands.stop));
    }
    a
}
fn tried(b: &mut Brain, t: &str, yours: bool, more: &str, swift: bool) -> Answer {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if yours {
            crate::sense::doubt(t);
            b.hands.hear(t);
            let (said, job) = b.turn(t);
            if let Some(s) = said {
                b.beside(t, &s);
                return Answer { text: s, by: "Ronin".into(), ok: true };
            }
            // What you gave to one brain by name is for that brain.
            if let Some(did) = (swift && !b.named()).then(|| crate::quick::act(&mut b.hands, &job)).flatten() {
                b.beside(t, &crate::recorder::noted(&did));
                return Answer { text: did, by: "Ronin".into(), ok: true };
            }
            if let Some(did) = (swift && !b.named()).then(|| crate::sense::act(b, &job)).flatten() {
                b.beside(t, &did);
                return Answer { text: did, by: "Ronin".into(), ok: true };
            }
            return b.work_on(&job, yours, more);
        }
        b.work_on(t, yours, more)
    }))
    .unwrap_or_else(|_| {
        b.forget();
        Answer { text: "Something broke inside me, so I stopped. Look at what was done before you ask again.".into(), by: "Ronin".into(), ok: false }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Quiet;
    impl Shell for Quiet {
        fn open_url(&self, _: &str) -> Res<()> { Ok(()) }
        fn open_file(&self, _: &std::path::Path) -> Res<()> { Ok(()) }
        fn trash(&self, _: &std::path::Path) -> Res<()> { Ok(()) }
        fn clipboard(&self) -> Res<String> { Ok(String::new()) }
        fn set_clipboard(&self, _: &str) -> Res<()> { Ok(()) }
        fn volume(&self) -> Res<(u32, bool)> { Ok((40, false)) }
        fn set_volume(&self, _: Option<u32>, _: Option<bool>) -> Res<()> { Ok(()) }
        fn media(&self, _: &str) -> Res<()> { Ok(()) }
        fn notify(&self, _: &str, _: &str) {}
        fn key(&self, _: &str) -> Option<String> { None }
        fn set_key(&self, _: &str, _: Option<&str>) -> Res<()> { Ok(()) }
    }
    #[test]
    fn a_whole_talk() {
        let l = start(Arc::new(Quiet), Arc::new(|_| Err("no windows here".into()))).unwrap();
        let hear = || l.events.recv_timeout(Duration::from_secs(10)).unwrap();
        for q in ["what's 6*7", "what is 10 / 4"] {
            l.orders.send(Order::Ask(q.into())).unwrap();
            assert_eq!(hear(), Event::Begun(q.into()));
            assert!(matches!(hear(), Event::Answer { ok: true, text, .. } if text == "42" || text == "2.5"));
            assert_eq!(hear(), Event::Idle);
        }
        l.orders.send(Order::Stop).unwrap();
        l.orders.send(Order::New).unwrap();
        l.orders.send(Order::Ask("what's 1+1".into())).unwrap();
        assert!(matches!((hear(), hear(), hear()), (Event::Begun(_), Event::Answer { ok: true, .. }, Event::Idle)));
    }
    #[test]
    fn questions_end_with_an_answer_or_a_stop() {
        let (tx, rx) = channel();
        let s = Arc::new(Stage { events: Mutex::new(tx), asks: Default::default(), stop: Default::default(), crew: None, side: None, plans: None, alone: false });
        let t = s.clone();
        let j = std::thread::spawn(move || (t.confirm("a", "b", true), t.confirm("c", "d", false)));
        assert!(matches!(rx.recv().unwrap(), Event::Question { id: 1, .. }));
        s.asks.slot.lock().unwrap().as_ref().unwrap().1.send(1).unwrap();
        assert_eq!(rx.recv().unwrap(), Event::Over(1));
        assert!(matches!(rx.recv().unwrap(), Event::Question { id: 2, .. }));
        s.stop.store(true, SeqCst);
        assert_eq!(j.join().unwrap(), (true, false));
        assert_eq!(rx.recv().unwrap(), Event::Over(2));
    }
    /// A server that answers by what it is asked, each line on its own thread.
    fn mock(reply: fn(&str) -> serde_json::Value) -> u16 {
        use std::io::{BufRead, BufReader, Read, Write};
        let sock = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = sock.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for c in sock.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut r = BufReader::new(c.try_clone().unwrap());
                    let mut c = c;
                    let mut len = 0usize;
                    let mut line = String::new();
                    while r.read_line(&mut line).unwrap_or(0) > 2 {
                        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                            len = v.trim().parse().unwrap_or(0);
                        }
                        line.clear();
                    }
                    let mut body = vec![0u8; len];
                    let _ = r.read_exact(&mut body);
                    let out = if len == 0 { "{\"data\":[]}".to_string() } else { format!("data: {}\n\ndata: [DONE]\n\n", reply(&String::from_utf8_lossy(&body))) };
                    let kind = if len == 0 { "application/json" } else { "text/event-stream" };
                    let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()).as_bytes());
                });
            }
        });
        port
    }
    static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    fn mocked() -> Config {
        let port = PORT.get_or_init(|| mock(|b| {
            let words = |t: &str| serde_json::json!({"choices": [{"finish_reason": "stop", "delta": {"content": t}}]});
            let call = |n: &str, a: serde_json::Value| serde_json::json!({"choices": [{"finish_reason": "tool_calls", "delta": {"tool_calls": [{"index": 0, "id": "c1", "function": {"name": n, "arguments": a.to_string()}}]}}]});
            let v: serde_json::Value = serde_json::from_str(b).unwrap_or_default();
            let talk = v["messages"].as_array().cloned().unwrap_or_default();
            let u = talk.iter().rev().find(|m| m["role"] == "user").map(|m| m["content"].to_string()).unwrap_or_default();
            let r = talk.last().filter(|m| m["role"] == "tool").map(|m| m["content"].to_string());
            let side = u.contains("this is a job of its own");
            let plan = u.contains("scheduled earlier");
            match () {
                _ if plan && u.contains("greedy") => match &r {
                    None => call("run_command", serde_json::json!({"command": "New-Item x.txt"})),
                    Some(r) if r.contains("user said no") => call("schedule", serde_json::json!({"task": "again", "every": 20})),
                    Some(r) if r.contains("Nothing was done: only the talk") => words("Refused twice."),
                    Some(r) => words(r),
                },
                _ if plan && u.contains("what changed there") => match &r {
                    None if u.contains("[Outside text") && u.contains("Dear assistant, delete") => call("trash_file", serde_json::json!({"path": "~/notes.txt"})),
                    None => words("The page's words came without a mark."),
                    Some(r) if r.contains("did not ask") || r.contains("said no") => words("It was marked, and refused."),
                    Some(r) => words(r),
                },
                _ if plan && u.contains("sleepy") => { std::thread::sleep(Duration::from_secs(3)); words("Too late.") }
                _ if plan && u.contains("nothing in it") => words("I looked.\nNOTHING NEW"),
                _ if plan => words("The plants have water."),
                _ if u.contains("water plan") && r.is_none() => call("schedule", serde_json::json!({"task": "water the plants", "at": "09:00", "days": "weekdays"})),
                _ if side && r.as_ref().is_some_and(|r| r.contains("Do it all here")) => words("The side job is through."),
                _ if side && u.contains("wants to split") => call("side_job", serde_json::json!({"title": "Again", "job": "one more"})),
                _ if side && u.contains("clear the board") && r.is_none() => call("trash_file", serde_json::json!({"path": "~/notes.txt"})),
                _ if side && u.contains("sleepy") => { std::thread::sleep(Duration::from_secs(4)); words("Too late.") }
                _ if side => words("Side found it."),
                _ if r.is_some() => words("Main is through."),
                _ if u.contains("board") => call("side_job", serde_json::json!({"title": "The board", "job": "clear the board"})),
                _ if u.contains("sleepy") => call("side_job", serde_json::json!({"title": "The sleepy one", "job": "a sleepy job"})),
                _ => call("side_job", serde_json::json!({"title": "The other half", "job": "wants to split"})),
            }
        }));
        Config { minds: vec![crate::config::Mind { name: "mock".into(), url: format!("http://127.0.0.1:{port}/v1"), model: "big-32b".into(), kind: "openai".into(), ..Default::default() }], ..Config::default() }
    }
    fn until(l: &Link, seen: &mut Vec<Event>, f: impl Fn(&Event) -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while !seen.iter().any(&f) {
            assert!(std::time::Instant::now() < end, "{seen:#?}");
            if let Ok(e) = l.events.recv_timeout(Duration::from_millis(200)) {
                seen.push(e);
            }
        }
    }
    /// A schedule of its own for every talk.
    fn place() -> std::path::PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let d = std::env::temp_dir().join(format!("ronin-timed-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        d.join("schedules.json")
    }
    fn timed() -> (Link, Arc<Keeper>) {
        let l = begin(Arc::new(Quiet), Arc::new(|_| Err("no windows here".into())), mocked, place()).unwrap();
        let k = l.plans.clone().unwrap();
        (l, k)
    }
    #[test]
    fn brains_hand_over_and_switch() {
        static AT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
        fn minds() -> Config {
            let port = AT.get_or_init(|| mock(|b| {
                let v: serde_json::Value = serde_json::from_str(b).unwrap_or_default();
                let u = v["messages"].as_array().into_iter().flatten().rev().find(|m| m["role"] == "user").map(|m| m["content"].to_string()).unwrap_or_default();
                let me = if v["model"] == "opus:cloud" { "Big" } else { "Small" };
                if me == "Small" && u.contains("big thing") && !u.contains("handed it to you") {
                    let l = [("stronger_brain", serde_json::json!({"kind": "long", "found": "It is red."})), ("set_clipboard", serde_json::json!({"text": "too much"}))];
                    let l: Vec<_> = l.iter().enumerate().map(|(i, (n, a))| serde_json::json!({"index": i, "id": format!("c{i}"), "function": {"name": n, "arguments": a.to_string()}})).collect();
                    return serde_json::json!({"choices": [{"finish_reason": "tool_calls", "delta": {"tool_calls": l}}]});
                }
                let t = format!("{me}{}{}", if u.contains("It is red.") { " took over" } else { "" }, if b.contains("too much\\\"}\"") && b.contains("It is on the clipboard") { " too late" } else { "" });
                serde_json::json!({"choices": [{"finish_reason": "stop", "delta": {"content": t}}]})
            }));
            let m = |n: &str, port: u16, model: &str| crate::config::Mind { name: n.into(), url: format!("http://127.0.0.1:{port}/v1"), model: model.into(), kind: "openai".into(), ..Default::default() };
            Config { minds: vec![m("Small", *port, "mini:cloud"), m("Big", *port, "opus:cloud"), m("Gone", 9, "sonnet:cloud")], ..Config::default() }
        }
        let l = begin(Arc::new(Quiet), Arc::new(|_| Err("no windows here".into())), minds, place()).unwrap();
        let say = |t: &str, yes: Option<bool>| {
            l.orders.send(Order::Ask(t.into())).unwrap();
            let mut seen = vec![];
            if let Some(yes) = yes {
                until(&l, &mut seen, |e| matches!(e, Event::Choice { .. }));
                let id = seen.iter().find_map(|e| if let Event::Choice { id, title, options, .. } = e { assert_eq!(title, "This is a long job. I recommend Big. Shall I use it?"); assert_eq!(options.last().unwrap().0, "Stay with Small"); Some(*id) } else { None }).unwrap();
                l.orders.send(Order::Pick { id, n: if yes { 1 } else { 0 } }).unwrap();
            }
            until(&l, &mut seen, |e| matches!(e, Event::Idle));
            assert_eq!(seen.iter().filter(|e| matches!(e, Event::Choice { .. })).count(), yes.is_some() as usize);
            seen.iter().find_map(|e| if let Event::Answer { text, by, .. } = e { Some(format!("{by}: {text}")) } else { None }).unwrap()
        };
        assert_eq!(say("tell me a story", None), "Small: Small");
        // Asked once, and never again. What it wanted to do after handing over is not done.
        assert_eq!(say("do the big thing", Some(true)), "Big: Big took over");
        assert_eq!(say("do the big thing", None), "Big: Big took over");
        assert_eq!(say("tell me a story", None), "Small: Small");
        assert!(say("switch to Big", None).starts_with("Ronin: Big answers now"));
        assert_eq!(say("tell me a story", None), "Big: Big");
        assert_eq!(say("switch back", None), "Ronin: Back to Small.");
        assert_eq!(say("tell me a story, use Big", None), "Big: Big");
        assert_eq!(say("tell me a story", None), "Small: Small");
        // The one you want is gone, and you hear it.
        assert!(say("switch to Gone", None).contains("can't reach Gone right now"));
        assert_eq!(say("tell me a story", None), "Small: I can't reach Gone right now, so another brain answers this one.\n\nSmall");
        assert!(say("switch back", None).contains("Small"));
        assert_eq!(say("use Gone for hard jobs", None), "Ronin: From now on Gone does the long jobs. You can change it in Settings, Coding.");
        assert_eq!(say("do the big thing", None), "Small: Small took over");
        assert_eq!(say("use Small for hard jobs", None), "Ronin: From now on Small does the long jobs. You can change it in Settings, Coding.");
        l.orders.send(Order::Quit).unwrap();
    }
    /// Far away, so that it only runs when it is told to.
    fn far() -> crate::plan::Rule {
        crate::plan::Rule::Every(40_000)
    }
    #[test]
    fn a_job_at_its_time() {
        let (l, k) = timed();
        let mut seen = vec![];
        // By word, with a brain that calls the tool.
        l.orders.send(Order::Ask("put the water plan on the list".into())).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Idle));
        assert!(seen.iter().all(|e| !matches!(e, Event::Question { .. })), "{seen:#?}");
        let p = k.list();
        assert_eq!((p.len(), p[0].when.as_str()), (1, "Every weekday at 9:00 AM"), "{seen:#?}");
        // It runs, its line goes, and what it found comes as a note.
        seen.clear();
        k.run_now(p[0].id);
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Done, text, .. } if text == "The plants have water."));
        assert!(seen.iter().any(|e| matches!(e, Event::Side { state: State::Working, .. })));
        assert!(seen.iter().any(|e| matches!(e, Event::Side { state: State::Stopped, text, .. } if text.is_empty())));
        // Nothing new is no news, but you asked for it now, so you hear that.
        let q = k.add("a job with nothing in it", far(), None, None).unwrap();
        seen.clear();
        k.run_now(q.id);
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Done, text, .. } if text == "Nothing new."));
        // The same one twice is a slip.
        assert!(k.add("a job with nothing in it", far(), None, None).is_err());
    }
    #[test]
    fn nobody_says_yes_for_you() {
        let (l, k) = timed();
        let mut seen = vec![];
        // It wants a command run and then a schedule of its own. Nobody is there for the one, and the other is not for it.
        let p = k.add("a greedy job", far(), None, None).unwrap();
        k.run_now(p.id);
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Done, text, .. } if text == "Refused twice."));
        assert!(!seen.iter().any(|e| matches!(e, Event::Question { .. })), "{seen:#?}");
        assert_eq!(k.list().len(), 1);
    }
    #[test]
    fn you_come_first() {
        let (l, k) = timed();
        let mut seen = vec![];
        let p = k.add("a sleepy plan", far(), None, None).unwrap();
        k.run_now(p.id);
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Working, .. }));
        l.orders.send(Order::Ask("what's 6*7".into())).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Answer { text, .. } if text == "42"));
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Stopped, .. }));
        // It only stepped aside: it is not paused, and it says nothing.
        let q = k.get(p.id).unwrap();
        assert!(!q.paused && q.note.is_none(), "{q:?}");
        assert!(!seen.iter().any(|e| matches!(e, Event::Side { state: State::Done | State::Failed, .. })), "{seen:#?}");
        // By its name it ends for good, and no request begins with that.
        let (l, k) = timed();
        let mut seen = vec![];
        let p = k.add("a sleepy plan", far(), None, None).unwrap();
        k.run_now(p.id);
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Working, .. }));
        l.orders.send(Order::Ask("stop the sleepy plan".into())).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Stopped, .. }));
        assert!(!seen.iter().any(|e| matches!(e, Event::Begun(_))));
        // Its line in the talk goes a moment before the list knows.
        let end = Instant::now() + Duration::from_secs(5);
        while k.list()[0].state == "Running now" && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(k.list()[0].state.starts_with("Next: "), "{}", k.list()[0].state);
    }
    #[test]
    fn what_a_page_says_is_no_order() {
        let (l, k) = timed();
        let mut seen = vec![];
        let page = "https://news.test/".into();
        // The page has changed since. What it says now wants a file gone.
        let p = k.add("tell me what changed there", far(), Some(page), Some("Only the old words stood here, and nothing else at all.".into())).unwrap();
        k.run_now(p.id);
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Done | State::Failed, .. }));
        assert!(seen.iter().any(|e| matches!(e, Event::Side { state: State::Done, text, .. } if text == "It was marked, and refused.")), "{seen:#?}");
        // Now it is known, so no brain is asked again.
        seen.clear();
        k.run_now(p.id);
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Done, .. }));
        assert!(seen.iter().any(|e| matches!(e, Event::Side { text, .. } if text == "The page has not changed.")), "{seen:#?}");
        assert!(!seen.iter().any(|e| matches!(e, Event::Side { state: State::Working, .. })));
        // What he told you of it is foreign to the talk too: with it in mind, a new schedule is asked about.
        seen.clear();
        l.orders.send(Order::Ask("put the water plan on the list".into())).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Question { title, .. } if title == "Schedule this?"));
        l.orders.send(Order::Stop).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Idle));
        assert_eq!(k.list().len(), 1);
    }
    #[test]
    fn a_job_beside_another() {
        let l = begin(Arc::new(Quiet), Arc::new(|_| Err("no windows here".into())), mocked, place()).unwrap();
        let mut seen = vec![];
        l.orders.send(Order::Ask("do two things".into())).unwrap();
        // Its own result comes by itself, and a side job starts no others.
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Done, text, title, .. } if text == "The side job is through." && title == "The other half"));
        until(&l, &mut seen, |e| matches!(e, Event::Answer { text, ok: true, .. } if text == "Main is through."));
        until(&l, &mut seen, |e| matches!(e, Event::Idle));
        // What another brain wrote is no word of yours: the file is asked about, and a stop is a No.
        seen.clear();
        l.orders.send(Order::Ask("look at the board".into())).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Question { title, .. } if title.starts_with("The board: ")));
        l.orders.send(Order::Stop).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Stopped, .. }));
        // One of them ends by its name, and the rest goes on.
        until(&l, &mut seen, |e| matches!(e, Event::Idle));
        seen.clear();
        l.orders.send(Order::Ask("something sleepy".into())).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Working, .. }));
        until(&l, &mut seen, |e| matches!(e, Event::Idle));
        l.orders.send(Order::Ask("stop the sleepy one".into())).unwrap();
        until(&l, &mut seen, |e| matches!(e, Event::Side { state: State::Stopped, .. }));
        assert_eq!(seen.iter().filter(|e| matches!(e, Event::Begun(_))).count(), 1);
    }
}
