//! The menus: what is scheduled, what he remembers, and the quick switches at his icon. They cost nothing until they are opened, and a screen reader knows menus.
use super::*;
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
use crate::engine::Linking;
use crate::links::{self, known::{How, Known}};
use crate::plan::Line;
use crate::{near::Found, tools, trail};
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Run,
    Stop,
    Pause,
    Resume,
    Delete,
}
/// What can be done with a job.
fn acts(l: &Line) -> [(Act, &'static str); 3] {
    [
        if l.running { (Act::Stop, "Stop") } else { (Act::Run, "Run now") },
        if l.paused { (Act::Resume, "Resume") } else { (Act::Pause, "Pause") },
        (Act::Delete, "Delete…"),
    ]
}
/// Text as a menu shows it: there an & underlines the next letter, and a tab begins the column of shortcuts.
fn shown(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = if s.chars().count() > 90 { s.chars().take(89).chain(['…']).collect() } else { s };
    short.replace('&', "&&")
}
#[derive(Clone, Debug)]
pub(super) enum Do {
    Panel(i32),
    Careful,
    /// Only while this brain answers.
    CarefulWith(String),
    Speak,
    Steps,
    Pointer,
    Log,
    /// "Ask Ronin" in the right-click menu of files.
    Files,
    Phone,
    Awake,
    Connect,
    /// This phone may give commands no longer.
    Part(String, String),
    /// Fetches his hearing, or leaves off.
    Hear,
    Live,
    /// The text file with your own words.
    Terms,
    Deaf,
    Forget(String),
    /// The text file with all he remembers.
    Known,
    /// The folder with the ways that worked, one text file for each place.
    Ways,
    Plan(Act, Line),
    Take(Found, String),
    /// Connect this service, or with None one that is not in the list.
    Service(Option<&'static Known>),
    Again(String, String),
    Off(String, String),
    /// The tools of it that you said no to may ask again.
    Allow(String),
}
/// A menu on the way to be shown. Each line that does something keeps what that is.
struct Menu<'a>(HMENU, &'a RefCell<Vec<Do>>);
impl Menu<'_> {
    fn new(l: &RefCell<Vec<Do>>) -> Option<Menu<'_>> {
        unsafe { CreatePopupMenu() }.ok().map(|m| Menu(m, l))
    }
    fn put(&self, flags: MENU_ITEM_FLAGS, id: usize, s: &str) {
        unsafe {
            let _ = AppendMenuW(self.0, flags, id, &HSTRING::from(s));
        }
    }
    fn say(&self, s: &str) {
        self.put(MF_STRING | MF_GRAYED, 0, &shown(s))
    }
    fn line(&self) {
        self.put(MF_SEPARATOR, 0, "")
    }
    fn add(&self, s: &str, what: Do) {
        self.1.borrow_mut().push(what);
        self.put(MF_STRING, self.1.borrow().len(), s)
    }
    fn tick(&self, s: &str, on: bool, what: Do) {
        self.1.borrow_mut().push(what);
        self.put(MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED }, self.1.borrow().len(), s)
    }
    fn under(&self, s: &str, fill: impl FnOnce(&Menu)) {
        if let Some(m) = Menu::new(self.1) {
            fill(&m);
            // It goes together with the one it hangs from.
            self.put(MF_STRING | MF_POPUP, m.0 .0 as _, &shown(s));
        }
    }
}
fn plans(m: &Menu, k: Option<&std::sync::Arc<Keeper>>) {
    let Some(k) = k else { return m.say("There is no schedule.") };
    let list = k.list();
    if list.is_empty() {
        m.say("Nothing yet. Say \"every weekday at 9, check the weather and tell me\" and it shows up here.");
    }
    for l in &list {
        m.under(&l.title, |sub| {
            for s in [Some(&l.when), Some(&l.state), l.note.as_ref()].into_iter().flatten() {
                sub.say(s);
            }
            sub.line();
            for (act, name) in acts(l) {
                sub.add(name, Do::Plan(act, l.clone()));
            }
        });
    }
    let trouble = k.trouble();
    if !trouble.is_empty() {
        m.line();
        m.say(&trouble);
    }
}
fn memories(m: &Menu) {
    let all = tools::memories();
    let ways = crate::learn::folder();
    if ways.is_dir() {
        m.add("What he learned by doing…", Do::Ways);
        m.line();
    }
    if all.is_empty() {
        return m.say("Nothing yet. Say \"remember that I like short answers\" and it shows up here.");
    }
    m.say("Click one to forget it");
    m.line();
    for f in all.iter().rev().take(40) {
        m.add(&shown(f), Do::Forget(f.clone()));
    }
    m.line();
    m.add("Open the whole list", Do::Known);
}
fn phone(m: &Menu, p: &Panel) {
    m.tick("Commands from my phone", p.config.phone, Do::Phone);
    let Some(on) = p.phones.phone() else { return };
    match connect::seen(&on) {
        Some(at) => {
            m.say(&format!("Straight over Tailscale, at {at}"));
            m.tick("Keep this PC awake for it", p.config.awake, Do::Awake);
            m.add("Connect a phone…", Do::Connect);
        }
        None => m.say("No phone can reach this PC yet. It needs Tailscale, here and on the phone."),
    }
    let l = on.devices();
    if !l.is_empty() {
        m.line();
    }
    for d in l {
        let days = std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_secs().saturating_sub(d.seen) / 86_400);
        m.under(&d.name, |s| {
            s.say(&match days {
                0 => "Used today".to_string(),
                1 => "Used yesterday".into(),
                n => format!("Used {n} days ago"),
            });
            s.add("Remove…", Do::Part(d.id.clone(), d.name.clone()));
        });
    }
}
fn talk(m: &Menu, p: &Panel) {
    let key = super::hearing::keys(&p.config.hotkey);
    if crate::ear::here() {
        m.say(&format!("Hold {key} and talk"));
        m.tick("Keep listening", p.ears.live, Do::Live);
        m.line();
        m.add("Words he should know…", Do::Terms);
        m.add("Remove his hearing…", Do::Deaf);
    } else if p.getting() {
        m.say("His hearing is on its way");
        m.add("Leave off", Do::Hear);
    } else {
        m.say("He can't hear yet. It takes a small model on this PC; your voice never leaves it.");
        m.add(&format!("Get his hearing ({})", crate::ear::size()), Do::Hear);
    }
}
fn services(m: &Menu) {
    let l = links::items();
    if l.is_empty() {
        m.say("With a connection he works faster in that app than by clicking. None is needed.");
    }
    for i in &l {
        m.under(&if i.sign { format!("{} (sign in again)", i.name) } else { i.name.clone() }, |s| {
            s.say(&format!("{}, {}", i.place, i.can()));
            if i.sign {
                s.add("Sign in again", Do::Again(i.id.clone(), i.name.clone()));
            }
            if !i.refused.is_empty() {
                s.add("Ask me again about tools I refused", Do::Allow(i.id.clone()));
            }
            s.add("Disconnect…", Do::Off(i.id.clone(), i.name.clone()));
        });
    }
    m.line();
    // What is connected already isn't offered again.
    let offer = |m: &Menu, click: bool| links::known::ALL.iter().filter(|k| (k.how == How::Click) == click && !l.iter().any(|i| i.kind == k.id)).for_each(|k| m.add(&format!("{}{}\t{}", shown(k.name), if click { "" } else { "…" }, shown(k.about)), Do::Service(Some(k))));
    m.under("Connect with one click", |s| offer(s, true));
    m.under("Connect with a little setup", |s| offer(s, false));
    m.add("Connect another service…", Do::Service(None));
}
impl Panel {
    /// Connects a service: at once when signing in is all there is to it, or by way of a window that tells what to do.
    pub(super) fn service(&mut self, k: Option<&'static Known>) {
        if let Some(k) = k.filter(|k| k.how == How::Click) {
            self.send(Order::Link(Linking::Add(Box::new(links::Wish::of(k)))));
            return self.open();
        }
        if let Err(e) = super::service::show(k, self.orders.clone()) {
            self.tell(&e)
        }
    }
    /// The phone's line, as the settings say. While it is on and you want so, the PC doesn't go to sleep by itself.
    pub(super) fn phone(&mut self) {
        if let Err(e) = self.phones.turn(self.config.phone, &if DEMO.load(Ordering::Relaxed) { std::env::temp_dir().join(format!("ronin-demo-{}", std::process::id())) } else { crate::config::dir() }) {
            self.step = format!("I can't listen for your phone: {e}");
        }
        unsafe {
            SetThreadExecutionState(if self.config.phone && self.config.awake { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
        }
    }
    fn tell(&self, s: &str) {
        let _ = unsafe { MessageBoxW(Some(self.h), &HSTRING::from(s), w!("Ronin"), MB_OK | MB_ICONINFORMATION) };
    }
    fn pop(&mut self, at: Option<HWND>, fill: impl FnOnce(&Panel, &Menu)) {
        let l = RefCell::new(vec![]);
        let Some(menu) = Menu::new(&l) else { return };
        fill(self, &menu);
        let n = unsafe {
            let (mut p, mut how) = (POINT::default(), TPM_RETURNCMD | TPM_RIGHTBUTTON);
            match at {
                Some(c) => {
                    let mut r = RECT::default();
                    let _ = GetWindowRect(c, &mut r);
                    p = POINT { x: r.left, y: r.top };
                    how |= TPM_BOTTOMALIGN;
                }
                None => {
                    let _ = GetCursorPos(&mut p);
                    // Without this a menu at the icon stays when you click somewhere else.
                    let _ = SetForegroundWindow(self.h);
                }
            }
            let n = TrackPopupMenu(menu.0, how, p.x, p.y, None, self.h, None).0;
            let _ = DestroyMenu(menu.0);
            n as usize
        };
        let what = n.checked_sub(1).and_then(|n| l.borrow().get(n).cloned());
        if let Some(w) = what {
            self.carry(w)
        }
    }
    pub(super) fn planned(&mut self, from: HWND) {
        self.pop(Some(from), |p, m| plans(m, p.plans.as_ref()))
    }
    pub(super) fn known(&mut self, from: HWND) {
        self.pop(Some(from), |_, m| memories(m))
    }
    pub(super) fn icon_menu(&mut self) {
        self.pop(None, |p, m| {
            m.add("Open", Do::Panel(SHOW));
            m.add("Settings", Do::Panel(SETTINGS));
            m.line();
            // While the settings are open the same switches stand there, and only one of both can be right.
            if p.settings.is_none() {
                if p.config.minds.len() < 2 {
                    m.tick("Ask each time", p.config.careful, Do::Careful);
                } else {
                    m.under("Ask each time", |s| {
                        s.tick("With every brain", p.config.careful, Do::Careful);
                        s.line();
                        for b in &p.config.minds {
                            s.tick(&shown(&format!("With {}", b.name)), p.config.careful || b.careful, Do::CarefulWith(b.name.clone()));
                        }
                    });
                }
                m.tick("Read aloud", p.config.speak, Do::Speak);
                m.tick("Show small steps", p.config.steps, Do::Steps);
                m.tick("Show his pointer", p.config.pointer, Do::Pointer);
                m.tick("\"Ask Ronin\" in the menu of files", win::menu::on(), Do::Files);
                m.line();
            }
            m.under("Talk to him", |s| talk(s, p));
            m.under("Schedule", |s| plans(s, p.plans.as_ref()));
            m.under("What he remembers", memories);
            m.under("Connections", services);
            m.under("Phone", |s| phone(s, p));
            m.add("What he did", Do::Log);
            m.line();
            m.add("Quit", Do::Panel(QUIT));
        })
    }
    /// The models found near you, to pick one from.
    pub(super) fn offered(&mut self, l: Vec<Found>) {
        if self.settings.is_none() {
            return;
        }
        let n: usize = l.iter().map(|f| f.models.len()).sum();
        set(ctrl(self.h, settings::NOTE), &if n == 0 { "No model answered on this PC or on your own computers in Tailscale. Start Ollama or LM Studio there first.".to_string() } else { format!("{n} {} found. Pick one, then save.", if n == 1 { "model" } else { "models" }) });
        if n == 0 {
            return;
        }
        self.pop(Some(ctrl(self.h, settings::ADD)), |_, m| {
            for f in &l {
                m.say(&format!("{}, {}", f.name, f.place));
                for x in f.models.iter().take(25) {
                    m.add(&shown(x), Do::Take(f.clone(), x.clone()));
                }
            }
        })
    }
    pub(super) fn ask(&self, s: &str) -> bool {
        unsafe { MessageBoxW(Some(self.h), &HSTRING::from(s), w!("Ronin"), MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) == IDYES }
    }
    /// The change is kept at once, so it is still so tomorrow.
    fn switch(&mut self, f: impl FnOnce(&mut Config)) {
        f(&mut self.config);
        if self.config.save().is_err() {
            self.step = "Cannot save settings.".into();
        }
        self.send(Order::Reload);
        self.draw();
    }
    fn carry(&mut self, what: Do) {
        match what {
            Do::Panel(id) => post(self.h, ACTION, id as _),
            Do::Careful => self.switch(|c| c.careful ^= true),
            Do::CarefulWith(n) => self.switch(|c| {
                // With "every brain" on, one click means: this one not, the others still.
                let all = std::mem::take(&mut c.careful);
                for m in &mut c.minds {
                    m.careful = (all || m.careful) != (m.name == n);
                }
            }),
            Do::Speak => {
                if self.config.speak {
                    win::voice::hush()
                }
                self.switch(|c| c.speak ^= true)
            }
            Do::Steps => self.switch(|c| c.steps ^= true),
            Do::Pointer => self.switch(|c| c.pointer ^= true),
            Do::Phone => {
                self.switch(|c| c.phone ^= true);
                self.phone();
                self.draw();
            }
            Do::Awake => {
                self.switch(|c| c.awake ^= true);
                self.phone();
            }
            Do::Connect => {
                if let Some(Err(e)) = self.phones.phone().map(connect::show) {
                    self.tell(&e)
                }
            }
            Do::Part(id, name) => {
                if self.ask(&format!("Remove {name}? It can give no more commands until you connect it again.")) {
                    if let Some(Err(e)) = self.phones.phone().map(|p| p.forget(&id)) {
                        self.tell(&e)
                    }
                }
            }
            Do::Hear if self.getting() => self.leave_hearing(),
            Do::Hear => self.get_hearing(),
            Do::Live => self.live(!self.ears.live),
            Do::Deaf => {
                if self.ask("Remove his hearing from this PC? You can get it again at any time.") {
                    self.lose_hearing()
                }
            }
            Do::Terms => {
                let f = crate::terms::file();
                if !f.exists() {
                    let _ = std::fs::create_dir_all(crate::config::dir());
                    let _ = std::fs::write(&f, "# One word or name per line, as it is written. Behind a colon, how it is misheard:\r\n# Kubernetes: cooper netties, cuber needs\r\n");
                }
                self.look_into(f)
            }
            Do::Files => {
                let on = !win::menu::on();
                match win::menu::set(on) {
                    Err(e) => self.tell(&e),
                    Ok(()) if on => self.tell("Right-click a file or folder and choose \"Ask Ronin\". On Windows 11 it stands under \"Show more options\". You can also drag files onto his window."),
                    Ok(()) => {}
                }
            }
            Do::Log => {
                if !trail::file().exists() {
                    trail::add("The log begins here.");
                }
                self.look_into(trail::file())
            }
            Do::Known => self.look_into(crate::config::dir().join("memory.md")),
            Do::Ways => {
                let _ = crate::desk::Shell::open_file(&win::WinShell::new(), &crate::learn::folder());
            }
            Do::Forget(f) => {
                if self.ask(&format!("Forget this?\n\n{f}")) {
                    if let Err(e) = tools::unlearn(&f) {
                        let _ = unsafe { MessageBoxW(Some(self.h), &HSTRING::from(e), w!("Ronin"), MB_OK | MB_ICONWARNING) };
                    }
                }
            }
            Do::Take(f, model) => self.take(f, &model),
            Do::Service(k) => self.service(k),
            Do::Again(id, name) => {
                self.send(Order::Link(Linking::Again(id, name)));
                self.open()
            }
            Do::Off(id, name) => {
                if self.ask(&format!("Disconnect {name}? Its sign-in is deleted from this PC.")) {
                    self.send(Order::Link(Linking::Remove(id, name)));
                    self.open()
                }
            }
            Do::Allow(id) => links::allow(&id),
            Do::Plan(act, l) => {
                let Some(k) = self.plans.clone() else { return };
                match act {
                    Act::Run => k.run_now(l.id),
                    Act::Stop => k.halt(),
                    Act::Pause => k.pause(l.id, true),
                    Act::Resume => k.pause(l.id, false),
                    Act::Delete if self.ask(&format!("Delete this job?\n\n{}", l.title)) => k.delete(l.id),
                    Act::Delete => {}
                }
            }
        }
    }
    /// A text file of his own, in the editor every Windows has.
    fn look_into(&self, p: std::path::PathBuf) {
        thread::spawn(move || {
            let _ = win::run("notepad.exe", &format!("\"{}\"", p.display()));
        });
    }
}
#[test]
fn a_menu_shows_a_job_as_it_is() {
    let l = |running, paused| Line { id: 1, title: String::new(), when: String::new(), state: String::new(), note: None, paused, running };
    assert_eq!(acts(&l(true, false)).map(|a| a.0), [Act::Stop, Act::Pause, Act::Delete]);
    assert_eq!(acts(&l(false, true)).map(|a| a.0), [Act::Run, Act::Resume, Act::Delete]);
    assert_eq!(shown("salt & pepper\tnow"), "salt && pepper now");
    assert_eq!(shown(&"é".repeat(200)).chars().count(), 90);
}
