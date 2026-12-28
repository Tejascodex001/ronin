//! Talking to him: hold the shortcut and speak, or have him keep listening. What was heard goes the same way as what is typed.
use super::*;
use crate::desk::Desk;
use crate::ear::{self, Heard};
use crate::said::{self, Do, Scene};
use crate::win::{mic::Mic, voice, Key};
use crate::{everyday, sound, terms};
use std::sync::{Arc, Mutex};

pub(super) const KEY: u32 = WM_APP + 9;
pub(super) const HEARD: u32 = WM_APP + 10;
/// Your words, the window in front and the programs on this PC.
#[derive(Default)]
struct Names {
    terms: Vec<terms::Term>,
    there: Vec<String>,
    browser: bool,
    apps: Vec<String>,
    looked: Option<Instant>,
    counted: Option<Instant>,
    busy: bool,
}
impl Names {
    fn list(&self) -> Vec<String> {
        self.terms.iter().take(25).map(|t| &t.write).chain(self.there.iter().take(25)).chain(&self.apps).cloned().collect()
    }
}
/// Looks at the window in front while you talk. A slow window never holds up the hearing.
fn look(n: &Arc<Mutex<Names>>) {
    {
        let mut g = n.lock().unwrap();
        if g.busy || g.looked.is_some_and(|t| t.elapsed().as_secs() < 3) {
            return;
        }
        g.busy = true;
    }
    let n = n.clone();
    let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || {
        let mut d = win::WinDesk::new(Default::default());
        let l = terms::all();
        let new = n.lock().unwrap().counted.is_none_or(|t| t.elapsed().as_secs() > 600);
        let apps = if new { d.apps().ok().map(|a| sound::names(a.iter().map(|s| &s[..]), 200)) } else { None };
        let front = d.windows().ok().and_then(|l| l.into_iter().find(|w| !w.minimised));
        let seen = front.as_ref().and_then(|w| d.look(w.id).ok());
        let mut g = n.lock().unwrap();
        g.terms = l;
        g.browser = front.is_some_and(|w| everyday::browser(&w.exe));
        g.there = seen.map_or(vec![], |s| sound::names(s.items.iter().filter(|i| i.works && !i.password).map(|i| &i.name[..]), 60));
        if let Some(a) = apps {
            (g.apps, g.counted) = (a, Some(Instant::now()))
        }
        (g.looked, g.busy) = (Some(Instant::now()), false);
    });
}
enum What {
    Heard(Heard),
    /// The microphone is closed, or nobody spoke for a while.
    Over,
    /// How far the download is.
    Getting(String),
    Got(Res<()>),
}
pub(super) struct Hearing {
    h: HWND,
    mic: Option<Mic>,
    /// He keeps listening, without a key.
    pub live: bool,
    /// The number of this listening, and those of which nothing more is wanted.
    run: u64,
    gone: Vec<u64>,
    tx: Sender<(u64, What)>,
    rx: mpsc::Receiver<(u64, What)>,
    names: Arc<Mutex<Names>>,
    getting: Option<crate::wire::Stop>,
    /// You hold the key and talk.
    pub held: bool,
}
impl Hearing {
    pub fn new(h: HWND) -> Hearing {
        let (tx, rx) = mpsc::channel();
        Hearing { h, mic: None, live: false, run: 0, gone: vec![], tx, rx, names: Default::default(), getting: None, held: false }
    }
    pub fn on(&self) -> bool {
        self.mic.is_some()
    }
    fn teller(&self) -> impl Fn(What) + Clone + Send + 'static {
        let (tx, run, id) = (self.tx.clone(), self.run, self.h.0 as usize);
        move |w| {
            let _ = tx.send((run, w));
            post(HWND(id as _), HEARD, 0)
        }
    }
    fn start(&mut self, live: bool) -> Res<()> {
        self.stop();
        self.run += 1;
        let (tx, rx) = mpsc::channel();
        let tell = self.teller();
        let out = tell.clone();
        self.mic = Some(Mic::open(tx, move |e| out(What::Heard(Heard::Trouble(e))))?);
        self.live = live;
        ear::warm();
        look(&self.names);
        let names = self.names.clone();
        thread::Builder::new().stack_size(1 << 20).spawn(move || {
            let mut hear = |s: &[i16]| {
                look(&names);
                let l = names.lock().unwrap().list();
                ear::hear(s, &l, &Default::default())
            };
            let out = |h| tell(What::Heard(h));
            if live { ear::listen(&rx, &mut hear, &out) } else { ear::held(&rx, &mut hear, &out) }
            tell(What::Over);
        }).map(|_| ()).map_err(|_| "Cannot start listening.".into())
    }
    /// Closes the microphone. What was said while a key was held is still told.
    fn stop(&mut self) {
        self.mic = None;
        (self.live, self.held) = (false, false);
        crate::win::mic::LOUD.store(0, Ordering::Relaxed);
    }
    /// As if nothing had been said.
    pub fn drop(&mut self) {
        self.gone.push(self.run);
        if self.gone.len() > 20 {
            self.gone.remove(0);
        }
        self.stop();
    }
}
impl Panel {
    pub(super) fn key(&mut self, k: Key) {
        match k {
            // The first word often comes together with the key. A short press only opens the panel, and then this sound is thrown away.
            Key::Down if ear::here() && !self.ears.live => {
                let _ = self.ears.start(false);
            }
            Key::Down => {}
            Key::Tap => {
                if !self.ears.live && self.ears.on() {
                    self.ears.drop()
                }
            }
            Key::Held if self.ears.live => {}
            // It is a download, and that is for you to say.
            Key::Held if !ear::here() => self.settings(Some(Page::Voice)),
            Key::Held => {
                voice::hush();
                if !self.ears.on() {
                    if let Err(e) = self.ears.start(false) {
                        self.peek();
                        return self.say(e);
                    }
                }
                self.ears.held = true;
                self.heard.clear();
                self.hint.0.clear();
                if !self.busy() {
                    self.you.clear();
                    self.answer.clear();
                    self.by.clear();
                    self.steps.clear();
                }
                self.peek();
                self.feel();
            }
            Key::Up => {
                if !self.ears.live && self.ears.on() {
                    self.ears.stop()
                }
                self.feel()
            }
        }
    }
    pub(super) fn get_hearing(&mut self) {
        if self.ears.getting.is_some() {
            return;
        }
        self.pages.rest.trouble = None;
        self.pages.rest.hearing = Some("Starting the download…".into());
        let stop = crate::wire::Stop::default();
        self.ears.getting = Some(stop.clone());
        let tell = self.ears.teller();
        let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || {
            let r = ear::get(&stop, &mut |t| tell(What::Getting(t)));
            tell(What::Got(r))
        });
    }
    pub(super) fn leave_hearing(&mut self) {
        if let Some(s) = &self.ears.getting {
            s.store(true, Ordering::SeqCst)
        }
    }
    pub(super) fn lose_hearing(&mut self) {
        self.ears.drop();
        self.pages.rest.trouble = ear::remove().err().map(|e| ("hearing", e));
    }
    /// Keeps listening, or no longer.
    pub(super) fn live(&mut self, on: bool) {
        if !on {
            self.ears.drop();
            self.heard.clear();
            self.quiet = Instant::now();
        } else if !ear::here() {
            return self.settings(Some(Page::Voice));
        } else {
            voice::hush();
            self.heard.clear();
            let r = self.ears.start(true);
            self.peek();
            if let Err(e) = r {
                self.say(e)
            }
        }
        self.feel();
        self.draw()
    }
    pub(super) fn scene(&self) -> Scene {
        let n = self.ears.names.lock().unwrap();
        let (his, ended) = voice::now();
        Scene {
            his: if ended < 12.0 { his } else { String::new() },
            ended,
            working: self.working || self.sides.iter().any(Beside::on),
            question: self.question.as_ref().map(|q| q.serious),
            options: self.question.as_ref().map_or(vec![], |q| q.options.iter().map(|o| o.0.clone()).collect()),
            open: self.ears.live,
            browser: n.browser,
            there: n.there.clone(),
            apps: n.apps.clone(),
            terms: n.terms.clone(),
        }
    }
    pub(super) fn heard(&mut self) {
        while let Ok((run, what)) = self.ears.rx.try_recv() {
            match what {
                What::Getting(t) => {
                    self.pages.rest.hearing = Some(t);
                    self.leaf(false)
                }
                What::Got(r) => {
                    let left = self.ears.getting.take().is_some_and(|s| s.load(Ordering::SeqCst));
                    self.pages.rest.hearing = None;
                    self.pages.rest.trouble = r.err().filter(|_| !left).map(|e| ("hearing", e));
                    self.leaf(false)
                }
                _ if self.ears.gone.contains(&run) => {}
                What::Over if run != self.ears.run => {}
                What::Over => {
                    self.ears.stop();
                    self.heard.clear();
                    self.quiet = Instant::now();
                    self.feel();
                    self.draw()
                }
                What::Heard(Heard::Trouble(e)) => {
                    self.ears.drop();
                    self.peek();
                    self.say(e)
                }
                What::Heard(Heard::Part(t)) => {
                    let s = self.scene();
                    if self.ears.live {
                        if said::cuts_in(&t, &s) {
                            voice::hush()
                        }
                        // "Stop" works at once, without waiting for the silence after it.
                        match said::meant(&t, &s) {
                            Do::Stop if s.working => self.send(Order::Stop),
                            Do::Nothing => continue,
                            _ => {}
                        }
                    }
                    self.heard = t;
                    self.draw()
                }
                What::Heard(Heard::Said(t)) => self.sentence(&t),
            }
        }
    }
    fn sentence(&mut self, t: &str) {
        // Behind a locked screen nobody gives orders by calling them out.
        if self.ears.live && win::shut() {
            return;
        }
        self.heard.clear();
        if t.is_empty() {
            return self.say("I didn't catch that.");
        }
        if let Some(on) = said::live(t) {
            return self.live(on);
        }
        match said::meant(t, &self.scene()) {
            Do::Nothing => self.draw(),
            Do::Stop => {
                self.stop(true);
                self.say("Stopped.")
            }
            Do::Reply(yes) => self.pick(yes as usize),
            Do::Pick(n) => self.pick(n),
            Do::Tell(s) => {
                self.peek();
                self.say(s)
            }
            Do::Ask(t) => {
                if self.question.is_some() {
                    self.pick(0)
                }
                self.peek();
                self.request(t)
            }
        }
    }
}
