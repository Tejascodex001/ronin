//! What goes between the panel and the core. The core runs on its own threads; the panel only sends orders and draws what it hears.
use crate::brain::{Answer, Brain};
use crate::config::Config;
use crate::desk::{Res, Shell};
use crate::local;
use crate::side;
use crate::tools::{Front, Hands, Maker, Seed};
use crate::wire::{Stop, Wire};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum Order {
    /// A request, typed or said.
    Ask(String),
    /// Your answer to the question with this number.
    Reply { id: u64, yes: bool },
    Stop,
    /// The panel was opened, so a request is likely to follow.
    Wake,
    /// Forget the talk and start afresh.
    New,
    /// The settings were changed and saved.
    Reload,
    /// Try out the brain with this name; `Event::Tried` comes back.
    Try(String),
    /// Get the brain that runs on this computer; `Event::Fetched` tells how far it is.
    Fetch,
    /// Leave off getting it. What is here so far stays for the next time.
    Unfetch,
    /// Take it off the computer again.
    Drop,
    Quit,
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
    /// The question is over without an answer (stopped).
    Over(u64),
    /// The job at hand is over.
    Idle,
    /// A job beside it. Sent whole each time something about it changed.
    Side { id: u64, title: String, state: State, text: String },
    Tried { brain: String, ok: bool, text: String },
    /// `done`: nothing more follows. `ok`: the brain is here and ready.
    Fetched { text: String, done: bool, ok: bool },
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
}

/// What the worker and the one who hears the orders share.
#[derive(Default)]
struct Shared {
    busy: AtomicBool,
    fresh: AtomicBool,
    reload: AtomicBool,
}
/// The questions of all jobs. You see one at a time; the next job waits until that one is answered.
#[derive(Default)]
struct Asks {
    open: Mutex<()>,
    slot: Mutex<Option<(u64, Sender<bool>)>>,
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
}
impl Stage {
    fn send(&self, e: Event) {
        let _ = self.events.lock().unwrap_or_else(|e| e.into_inner()).send(e);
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
        let _mine = loop {
            match self.asks.open.try_lock() {
                Ok(g) => break g,
                Err(std::sync::TryLockError::Poisoned(g)) => break g.into_inner(),
                Err(_) if self.stop.load(SeqCst) => return false,
                Err(_) => std::thread::sleep(Duration::from_millis(30)),
            }
        };
        let id = self.asks.count.fetch_add(1, SeqCst) + 1;
        let (tx, rx) = channel();
        *self.asks.slot.lock().unwrap() = Some((id, tx));
        let title = self.side.as_ref().map_or(title.to_string(), |s| format!("{}: {title}", s.1));
        self.send(Event::Question { id, title, detail: detail.into(), serious });
        let yes = loop {
            if self.stop.load(SeqCst) {
                break None;
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(y) => break Some(y),
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => break None,
            }
        };
        *self.asks.slot.lock().unwrap() = None;
        if yes.is_none() {
            self.send(Event::Over(id));
        }
        yes.unwrap_or(false)
    }
    fn command(&self, detail: &str) -> bool {
        self.confirm("Run this command?", detail, true)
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
    list: Mutex<Vec<Side>>,
    count: AtomicU64,
    /// What they found, for the brain at hand to know with your next question.
    told: Mutex<Vec<(String, String)>>,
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
                let stage = Arc::new(Stage { events, asks: crew.asks.clone(), stop: stop.clone(), crew: None, side: Some((id, title)) });
                stage.step("Working");
                let mut hands = Hands::new(stop.clone(), crew.shell.clone(), stage.clone(), c, crew.make.clone());
                hands.turn = crew.turn.clone();
                let mut b = Brain::twin(hands, Arc::new(wire(&crew.shell, stop.clone(), Some(stage))), &seed);
                let a = answer(&mut b, &seed.job, seed.yours, &side::note(&main));
                crew.over(id, &seed.job, a);
            });
            if went.is_err() {
                s.state = State::Failed;
            }
        }
    }
    fn over(self: &Arc<Self>, id: u64, job: &str, a: Answer) {
        let mut l = self.list.lock().unwrap();
        let Some(s) = l.iter_mut().find(|s| s.id == id) else { return };
        let stopped = s.stop.load(SeqCst);
        s.state = if stopped { State::Stopped } else if a.ok { State::Done } else { State::Failed };
        let text = if stopped { "Stopped.".into() } else if a.text.trim().is_empty() { "It ended without an answer, so I can't say that it worked.".into() } else { a.text };
        let e = Event::Side { id, title: s.title.clone(), state: s.state, text: text.clone() };
        drop(l);
        if !stopped {
            self.told.lock().unwrap().push((job.split("\n(The app").next().unwrap_or_default().into(), format!("(in a side job) {text}")));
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
    });
    w
}
/// Nothing runs and nothing is opened before the first order: two threads that sleep.
pub fn start(shell: Arc<dyn Shell>, make: Maker) -> Res<Link> {
    begin(shell, make, Config::load)
}
fn begin(shell: Arc<dyn Shell>, make: Maker, config: fn() -> Config) -> Res<Link> {
    let (orders, inbox) = channel::<Order>();
    let (tx, events) = channel();
    let (jobs, work) = channel::<Job>();
    let stop = Stop::default();
    let shared = Arc::new(Shared::default());
    let nudges = Arc::new(Mutex::new(Vec::<String>::new()));
    let asks = Arc::new(Asks::default());
    let crew = Arc::new(Crew { shell: shell.clone(), make: make.clone(), events: Mutex::new(tx.clone()), asks: asks.clone(), turn: Default::default(), list: Default::default(), count: Default::default(), told: Default::default(), config });
    let stage = Arc::new(Stage { events: Mutex::new(tx), asks: asks.clone(), stop: stop.clone(), crew: Some(crew.clone()), side: None });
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
                    hands.turn = cr.turn.clone();
                    Brain::new(hands, Arc::new(wire(&sh, halt.clone(), Some(st.clone()))), n.clone())
                });
                let mut next = match job {
                    Job::Wake => {
                        ready(b, &s, &n, config);
                        b.wake();
                        continue;
                    }
                    Job::Ask(t) => Some(t),
                };
                while let Some(t) = next.take() {
                    ready(b, &s, &n, config);
                    for (job, did) in std::mem::take(&mut *cr.told.lock().unwrap()) {
                        b.beside(&job, &did);
                    }
                    *nw.lock().unwrap() = (t.clone(), b.seed(""));
                    st.send(Event::Begun(t.clone()));
                    let a = answer(b, &t, true, &cr.besides());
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
            let mut leave = Stop::default();
            while let Ok(o) = inbox.recv() {
                match o {
                    Order::Ask(t) if t.trim().is_empty() => {}
                    Order::Ask(t) => {
                        if let Some(l) = side::halted(&t, &crew.running()) {
                            crew.halt(Some(&l));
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
                            l.push(t);
                            stage.step("Heard you, taking it along");
                        } else {
                            stop.store(false, SeqCst);
                            let _ = jobs.send(Job::Ask(t));
                        }
                    }
                    Order::Reply { id, yes } => {
                        if let Some((n, tx)) = &*asks.slot.lock().unwrap() {
                            if *n == id {
                                let _ = tx.send(yes);
                            }
                        }
                    }
                    Order::Stop | Order::New => {
                        if matches!(o, Order::Stop) {
                            crew.halt(None);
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
                    Order::Wake => {
                        if !shared.busy.load(SeqCst) {
                            let _ = jobs.send(Job::Wake);
                        }
                    }
                    Order::Reload => shared.reload.store(true, SeqCst),
                    Order::Try(name) => {
                        let (stage, shell) = (stage.clone(), shell.clone());
                        let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
                            let (ok, text) = match Config::load().minds.iter().find(|m| m.name == name) {
                                Some(m) => wire(&shell, Stop::default(), None).check(m),
                                None => (false, "Save it first.".into()),
                            };
                            stage.send(Event::Tried { brain: name, ok, text });
                        });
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
                    Order::Unfetch => leave.store(true, SeqCst),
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
                        crew.halt(None);
                        stop.store(true, SeqCst);
                        leave.store(true, SeqCst);
                        local::end();
                        break;
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Link { orders, events })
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
fn answer(b: &mut Brain, t: &str, yours: bool, more: &str) -> Answer {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if yours {
            b.hands.hear(t);
            if let Some(did) = crate::quick::act(&mut b.hands, t) {
                b.beside(t, &did);
                return Answer { text: did, by: "Ronin".into(), ok: true };
            }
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
        let s = Arc::new(Stage { events: Mutex::new(tx), asks: Default::default(), stop: Default::default(), crew: None, side: None });
        let t = s.clone();
        let j = std::thread::spawn(move || (t.confirm("a", "b", true), t.confirm("c", "d", false)));
        assert!(matches!(rx.recv().unwrap(), Event::Question { id: 1, .. }));
        s.asks.slot.lock().unwrap().as_ref().unwrap().1.send(true).unwrap();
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
            match () {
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
        Config { minds: vec![crate::config::Mind { name: "mock".into(), url: format!("http://127.0.0.1:{port}/v1"), model: "big-32b".into(), kind: "openai".into() }], ..Config::default() }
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
    #[test]
    fn a_job_beside_another() {
        let l = begin(Arc::new(Quiet), Arc::new(|_| Err("no windows here".into())), mocked).unwrap();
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
