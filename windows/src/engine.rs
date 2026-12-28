//! What goes between the panel and the core. The core runs on its own threads; the panel only sends orders and draws what it hears.
use crate::brain::{Answer, Brain};
use crate::config::Config;
use crate::desk::{Res, Shell};
use crate::local;
use crate::tools::{Front, Hands, Maker};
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
    /// He is done with everything.
    Idle,
    Tried { brain: String, ok: bool, text: String },
    /// `done`: nothing more follows. `ok`: the brain is here and ready.
    Fetched { text: String, done: bool, ok: bool },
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
    question: Mutex<Option<(u64, Sender<bool>)>>,
    count: AtomicU64,
}
/// Held while the brain for this computer is fetched or taken away.
static GETTING: Mutex<()> = Mutex::new(());
struct Stage {
    events: Mutex<Sender<Event>>,
    shared: Arc<Shared>,
    stop: Stop,
}
impl Stage {
    fn send(&self, e: Event) {
        let _ = self.events.lock().unwrap_or_else(|e| e.into_inner()).send(e);
    }
}
impl Front for Stage {
    fn step(&self, t: &str) {
        self.send(Event::Step(t.into()));
    }
    fn words(&self, t: &str) {
        self.send(Event::Words(t.into()));
    }
    fn confirm(&self, title: &str, detail: &str, serious: bool) -> bool {
        let id = self.shared.count.fetch_add(1, SeqCst) + 1;
        let (tx, rx) = channel();
        *self.shared.question.lock().unwrap() = Some((id, tx));
        self.send(Event::Question { id, title: title.into(), detail: detail.into(), serious });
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
        *self.shared.question.lock().unwrap() = None;
        if yes.is_none() {
            self.send(Event::Over(id));
        }
        yes.unwrap_or(false)
    }
    fn command(&self, detail: &str) -> bool {
        self.confirm("Run this command?", detail, true)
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
    let (orders, inbox) = channel::<Order>();
    let (tx, events) = channel();
    let (jobs, work) = channel::<Job>();
    let stop = Stop::default();
    let shared = Arc::new(Shared::default());
    let nudges = Arc::new(Mutex::new(Vec::<String>::new()));
    let stage = Arc::new(Stage { events: Mutex::new(tx), shared: shared.clone(), stop: stop.clone() });
    let (s, n, st, sh) = (shared.clone(), nudges.clone(), stage.clone(), shell.clone());
    let halt = stop.clone();
    std::thread::Builder::new()
        .name("work".into())
        .spawn(move || {
            let mut brain: Option<Brain> = None;
            let mut make = Some(make);
            while let Ok(job) = work.recv() {
                let b = brain.get_or_insert_with(|| {
                    s.reload.store(false, SeqCst);
                    let hands = Hands::new(halt.clone(), sh.clone(), st.clone(), Config::load(), make.take().expect("made once"));
                    Brain::new(hands, Arc::new(wire(&sh, halt.clone(), Some(st.clone()))), n.clone())
                });
                let mut next = match job {
                    Job::Wake => {
                        ready(b, &s, &n);
                        b.wake();
                        continue;
                    }
                    Job::Ask(t) => Some(t),
                };
                while let Some(t) = next.take() {
                    ready(b, &s, &n);
                    st.send(Event::Begun(t.clone()));
                    let a = answer(b, &t);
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
                        if let Some((n, tx)) = &*shared.question.lock().unwrap() {
                            if *n == id {
                                let _ = tx.send(yes);
                            }
                        }
                    }
                    Order::Stop | Order::New => {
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
fn ready(b: &mut Brain, s: &Shared, nudges: &Mutex<Vec<String>>) {
    if s.fresh.swap(false, SeqCst) {
        let keep = std::mem::take(&mut *nudges.lock().unwrap());
        b.forget();
        *nudges.lock().unwrap() = keep;
    }
    if s.reload.swap(false, SeqCst) {
        b.reload(Config::load());
    }
}
/// A mistake of ours in one job must not take the whole app down with it.
fn answer(b: &mut Brain, t: &str) -> Answer {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        b.hands.hear(t);
        if let Some(did) = crate::quick::act(&mut b.hands, t) {
            b.beside(t, &did);
            return Answer { text: did, by: "Ronin".into(), ok: true };
        }
        b.answer(t)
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
        let l = start(Arc::new(Quiet), Box::new(|_| Err("no windows here".into()))).unwrap();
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
        let s = Arc::new(Stage { events: Mutex::new(tx), shared: Default::default(), stop: Default::default() });
        let t = s.clone();
        let j = std::thread::spawn(move || (t.confirm("a", "b", true), t.confirm("c", "d", false)));
        assert!(matches!(rx.recv().unwrap(), Event::Question { id: 1, .. }));
        s.shared.question.lock().unwrap().as_ref().unwrap().1.send(true).unwrap();
        assert!(matches!(rx.recv().unwrap(), Event::Question { id: 2, .. }));
        s.stop.store(true, SeqCst);
        assert_eq!(j.join().unwrap(), (true, false));
        assert_eq!(rx.recv().unwrap(), Event::Over(2));
    }
}
