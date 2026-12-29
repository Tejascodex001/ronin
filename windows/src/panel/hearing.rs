//! Talking to him: hold the shortcut and speak, or have him keep listening. What was heard goes the same way as what is typed.
use super::*;
use crate::desk::Desk;
use crate::ear::{self, Heard};
use crate::said::{self, Do, Scene};
use crate::win::{mic::Mic, voice, Key};
use crate::voice::Pack;
use crate::{everyday, owner, sound, terms};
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
    /// The same for a voice model.
    Packing(f64),
    Packed(Res<()>),
    /// How far you are with reading out loud, and whether he knows your voice now.
    Read(f64),
    Learned(Res<()>),
    Voices(Res<Vec<String>>),
    /// What GitHub has, and whether you asked.
    New(Res<Option<crate::update::New>>, bool),
    Coming(f64),
    Came(Res<()>),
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
    packing: Option<crate::wire::Stop>,
    reading: Option<crate::wire::Stop>,
    updating: Option<crate::wire::Stop>,
    /// The version you were told about.
    told: String,
    /// The voice was tried at this time.
    pub tried: Option<Instant>,
    /// You hold the key and talk.
    pub held: bool,
}
impl Hearing {
    pub fn new(h: HWND) -> Hearing {
        let (tx, rx) = mpsc::channel();
        Hearing { h, mic: None, live: false, run: 0, gone: vec![], tx, rx, names: Default::default(), getting: None, packing: None, reading: None, updating: None, told: String::new(), tried: None, held: false }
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
    /// `mine`: a sentence in somebody else's voice is not for him.
    fn start(&mut self, live: bool, mine: bool) -> Res<()> {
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
            if live { ear::listen_for(&rx, &mut hear, &|s| if mine { voice::yours(s) } else { None }, &out) } else { ear::held(&rx, &mut hear, &out) }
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
                let _ = self.ears.start(false, false);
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
                    if let Err(e) = self.ears.start(false, false) {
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
    /// A minute after the start, and then once a day.
    pub(super) fn daily(&self) {
        let tell = self.ears.teller();
        let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || {
            thread::sleep(Duration::from_secs(60));
            loop {
                if crate::config::Config::load().updates {
                    tell(What::New(crate::update::look(&Default::default()), false))
                }
                thread::sleep(Duration::from_secs(86_400));
            }
        });
    }
    pub(super) fn look_for_new(&mut self) {
        if self.pages.rest.looking || self.ears.updating.is_some() {
            return;
        }
        (self.pages.rest.looking, self.pages.rest.newest, self.pages.rest.trouble) = (true, false, None);
        let tell = self.ears.teller();
        let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || tell(What::New(crate::update::look(&Default::default()), true)));
        self.leaf(false)
    }
    pub(super) fn get_new(&mut self) {
        let Some(new) = self.pages.rest.new.clone().filter(|_| self.ears.updating.is_none()) else { return };
        if self.busy() {
            return;
        }
        (self.pages.rest.trouble, self.pages.rest.coming) = (None, Some(0.0));
        let stop = crate::wire::Stop::default();
        self.ears.updating = Some(stop.clone());
        let tell = self.ears.teller();
        let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || {
            let mut last = 0.0;
            let r = crate::update::get(&new, &stop, &mut |x| if x > last + 0.01 {
                last = x;
                tell(What::Coming(x))
            });
            tell(What::Came(r))
        });
        self.leaf(false)
    }
    pub(super) fn leave_new(&mut self) {
        if let Some(s) = &self.ears.updating {
            s.store(true, Ordering::SeqCst)
        }
    }
    /// Said once for each version, when you open him.
    pub(super) fn word(&mut self) {
        if self.open || !self.hint.0.is_empty() {
            return;
        }
        if let Some(v) = self.pages.rest.new.as_ref().map(|n| n.version.clone()).filter(|v| *v != self.ears.told && self.ears.updating.is_none()) {
            self.hint = (format!("Ronin {v} is here. Get it in Settings, General."), std::time::Instant::now());
            self.ears.told = v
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
    pub(super) fn pack(&mut self, p: Pack, g: Get) {
        if g != Get::Get {
            if let Some(s) = &self.ears.packing {
                s.store(true, Ordering::SeqCst)
            }
        } else if self.ears.packing.is_none() {
            (self.pages.rest.trouble, self.pages.rest.pack) = (None, Some((p, 0.0)));
            let stop = crate::wire::Stop::default();
            self.ears.packing = Some(stop.clone());
            let tell = self.ears.teller();
            let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || {
                let r = p.get(&stop, &mut |x| tell(What::Packing(x)));
                tell(What::Packed(r))
            });
        }
    }
    /// Listens to you reading until there are twelve seconds of voice, and learns it.
    pub(super) fn read(&mut self, on: bool) {
        if !on {
            if let Some(s) = &self.ears.reading {
                s.store(true, Ordering::SeqCst)
            }
        } else if self.ears.reading.is_none() {
            if self.ears.live {
                self.live(false)
            }
            (self.pages.rest.trouble, self.pages.rest.read) = (None, Some(0.0));
            let stop = crate::wire::Stop::default();
            self.ears.reading = Some(stop.clone());
            let tell = self.ears.teller();
            let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || {
                let (tx, rx) = mpsc::channel();
                let wrong = Arc::new(Mutex::new(None));
                let w = wrong.clone();
                let learn = || {
                    let sound = {
                        let _mic = Mic::open(tx, move |e| *w.lock().unwrap() = Some(e))?;
                        owner::listen(&rx, &stop, &mut |x| tell(What::Read(x as f64)))?
                    };
                    if let Some(e) = wrong.lock().unwrap().take() {
                        return Err(e);
                    }
                    owner::keep(&owner::learn(&sound, |x| win::sherpa::of(x, &stop))?)
                };
                let r = learn();
                tell(What::Learned(r))
            });
        }
    }
    pub(super) fn voices(&mut self) {
        voice::retry();
        let (tell, url) = (self.ears.teller(), self.pages.config.voice_url.clone());
        let _ = thread::Builder::new().stack_size(1 << 20).spawn(move || tell(What::Voices(crate::voice::server::voices(&WinShell::new(), &url, &Default::default()))));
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
            let r = self.ears.start(true, self.pages.config.only_me);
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
                What::New(r, asked) => {
                    self.pages.rest.looking = false;
                    if asked {
                        self.pages.rest.newest = matches!(r, Ok(None));
                        self.pages.rest.trouble = r.as_ref().err().map(|e| ("update", e.clone()));
                    }
                    if let (Ok(n), None) = (r, &self.ears.updating) {
                        self.pages.rest.new = n
                    }
                    self.leaf(false)
                }
                What::Coming(x) => {
                    self.pages.rest.coming = self.ears.updating.is_some().then_some(x);
                    self.leaf(false)
                }
                What::Came(r) => {
                    let left = self.ears.updating.take().is_some_and(|s| s.load(Ordering::SeqCst));
                    self.pages.rest.coming = None;
                    let r = r.and_then(|_| {
                        crate::trail::add("  updated himself, and starts again");
                        crate::update::again(&std::env::current_exe().map_err(|e| e.to_string())?)
                    });
                    match r {
                        Ok(()) => unsafe { PostQuitMessage(0) },
                        Err(e) => {
                            self.pages.rest.trouble = (!left).then_some(("update", e));
                            self.leaf(false)
                        }
                    }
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
                What::Packing(x) => {
                    if let Some(p) = &mut self.pages.rest.pack {
                        p.1 = x
                    }
                    self.leaf(false)
                }
                What::Packed(r) => {
                    let left = self.ears.packing.take().is_some_and(|s| s.load(Ordering::SeqCst));
                    let of = if self.pages.rest.pack.take().is_some_and(|p| p.0 == Pack::Owner) { "owner" } else { "voice" };
                    self.pages.rest.trouble = r.err().filter(|_| !left).map(|e| (of, e));
                    self.leaf(false)
                }
                What::Read(x) => {
                    self.pages.rest.read = self.ears.reading.is_some().then_some(x);
                    self.leaf(false)
                }
                What::Learned(r) => {
                    let left = self.ears.reading.take().is_some_and(|s| s.load(Ordering::SeqCst));
                    self.pages.rest.read = None;
                    self.pages.rest.trouble = r.err().filter(|_| !left).map(|e| ("owner", e));
                    self.leaf(false)
                }
                What::Voices(r) => {
                    let d = self.pages.voices(r);
                    self.deeds(d);
                    self.leaf(false)
                }
                What::Heard(Heard::Other(how)) => {
                    self.heard.clear();
                    crate::trail::add(&format!("  a voice that isn't yours ({how:.2}), so nothing was done"));
                    if self.question.is_some() || !self.working { self.say(owner::hint(self.question.is_some())) }
                    self.draw()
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
