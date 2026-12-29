//! The window owns all controls. Other threads only leave messages in its queue.
use crate::{
    art::{Look, Mood},
    config::Config,
    desk::{Res, Shell},
    engine::{Event, Link, Order, State},
    pages::{Deed, Get, Page, Pages, Slot},
    phone::Mirror,
    said,
    win::{self, WinShell},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::{
        atomic::Ordering,
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, DataExchange::COPYDATASTRUCT, LibraryLoader::*, Registry::*, Threading::*},
        UI::{
            Accessibility::{
                CAccPropServices, IAccPropServices, NotifyWinEvent, HCF_HIGHCONTRASTON,
                HIGHCONTRASTW, PROPID_ACC_NAME,
            },
            Controls::{RichEdit::*, EM_CHARFROMPOS, EM_SETLIMITTEXT},
            HiDpi::*,
            Input::KeyboardAndMouse::{EnableWindow, GetCapture, GetFocus, IsWindowEnabled, ReleaseCapture, SetCapture, SetFocus},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
mod card;
mod form;
mod hearing;
mod icon;
mod kit;
mod menus;
mod words;
const CLASS: PCWSTR = w!("RoninPanel");
const WAKE: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const ACTION: u32 = WM_APP + 3;
const TOGGLE: u32 = WM_APP + 4;
const OPEN: u32 = WM_APP + 5;
const LAYOUT: u32 = WM_APP + 6;
const THEME: u32 = WM_APP + 7;
const MENU: u32 = WM_APP + 8;
/// Something was typed into the field with this number.
const EDITED: u32 = WM_APP + 17;
/// Esc was pressed, wherever the keyboard is. 1: the second time in a row.
const FAR: u32 = WM_APP + 18;
/// Only shown to the tests.
static DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// The clocks: messages that came at a bad time, the icon beside the clock, twice a second, and what moves.
const AGAIN: usize = 1;
const ICON: usize = 2;
const TICK: usize = 3;
const BEAT: usize = 4;
// The parts of the card. The tests know some of them by their number.
const ASK: i32 = 10;
const STOP: i32 = 12;
const YES: i32 = 13;
const NO: i32 = 14;
const MIC: i32 = 15;
const CLOSE: i32 = 16;
const HEAD: i32 = 17;
/// "Overdrive", while it is on.
const FREE: i32 = 34;
const ANSWER: i32 = 18;
const HINT: i32 = 19;
const HEARD: i32 = 20;
const PICKS: i32 = 21;
const YOU: i32 = 22;
const TITLE: i32 = 23;
const DETAIL: i32 = 24;
const MORE: i32 = 25;
const FILTER: i32 = 26;
const TIP: i32 = 27;
/// The last four steps.
const STEP: i32 = 50;
/// The jobs beside his own: the title, the step, the result and what stops it.
const SIDE: i32 = 60;
const SIDES: usize = 8;
/// The first five of what he found.
const HIT: i32 = 100;
const HITS: usize = 5;
/// The mark on a message that carries a file's path from "Ask Ronin".
const ABOUT: usize = 0x726f_6e69;
thread_local! {
    /// Files that were handed to him, until the panel takes them.
    static GIVEN: RefCell<Vec<std::path::PathBuf>> = const { RefCell::new(vec![]) };
    /// What came while a menu, a box or a moving window had the queue.
    static LATE: RefCell<Vec<(u32, usize, isize)>> = const { RefCell::new(vec![]) };
}
fn post(h: HWND, m: u32, w: usize) {
    unsafe {
        let _ = PostMessageW(Some(h), m, WPARAM(w), LPARAM(0));
    }
}
fn send(h: HWND, m: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(h, m, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}
fn text(h: HWND) -> String {
    unsafe {
        let mut b = vec![0; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, &mut b);
        String::from_utf16_lossy(&b[..n as usize])
    }
}
fn set(h: HWND, s: &str) {
    unsafe {
        let _ = SetWindowTextW(h, &HSTRING::from(s));
    }
}
fn focus(h: HWND) {
    unsafe {
        let _ = SetFocus(Some(h));
    }
}
fn show(h: HWND, on: bool) {
    unsafe {
        let _ = ShowWindow(h, if on { SW_SHOW } else { SW_HIDE });
    }
}
fn child(h: HWND, id: i32, class: PCWSTR, name: &str, style: u32) -> Res<HWND> {
    unsafe {
        CreateWindowExW(
            Default::default(),
            class,
            &HSTRING::from(name),
            WS_CHILD | WINDOW_STYLE(style),
            0,
            0,
            1,
            1,
            Some(h),
            Some(HMENU(id as _)),
            None,
            None,
        )
        .map_err(|_| "Cannot make a control.".into())
    }
}
fn label(c: HWND, name: &str) {
    accessible(c, PROPID_ACC_NAME, name);
}
fn accessible(c: HWND, property: windows::core::GUID, name: &str) {
    unsafe {
        if let Ok(props) =
            CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER)
        {
            let _ = props.SetHwndPropStr(
                c,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                property,
                &HSTRING::from(name),
            );
        }
    }
}
unsafe fn work_area(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(monitor, &mut info)
        .as_bool()
        .then_some(info.rcWork)
}
/// Puts a window here, or as near to here as the screen has room for all of it.
unsafe fn fit(h: HWND, r: RECT) {
    let (mut x, mut y, mut w, mut t) = (r.left, r.top, r.right - r.left, r.bottom - r.top);
    if let Some(a) = work_area(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST)) {
        (w, t) = (w.min(a.right - a.left), t.min(a.bottom - a.top));
        (x, y) = (x.clamp(a.left, a.right - w), y.clamp(a.top, a.bottom - t));
    }
    let _ = SetWindowPos(h, None, x, y, w, t, SWP_NOZORDER | SWP_NOACTIVATE);
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CLOSE => post(h, ACTION, CLOSE as _),
        WM_DESTROY => PostQuitMessage(0),
        // Windows shuts down: a recording is saved, not lost.
        WM_ENDSESSION if w.0 != 0 => {
            let _ = win::record::act(None);
        }
        WM_COMMAND => match (w.0 as u16 as i32, (w.0 >> 16) as u32) {
            (id @ (ASK | FILTER), EN_CHANGE) => post(h, EDITED, id as _),
            // Going through the list with the arrows picks nothing yet.
            (id, 0) => post(h, ACTION, id as _),
            _ => {}
        },
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_DPICHANGED => post(h, THEME, 0),
        WM_DISPLAYCHANGE => post(h, icon::MOVED, 1),
        // A click on the card, not on a part of it, goes to the field.
        WM_LBUTTONDOWN => post(h, ACTION, ASK as _),
        // Windows gives it to the card as a whole when it comes back to the front.
        WM_SETFOCUS => post(h, ACTION, ASK as _),
        WM_COPYDATA => {
            let c = &*(l.0 as *const COPYDATASTRUCT);
            if c.dwData == ABOUT && c.cbData > 0 && c.cbData < 65_536 && !c.lpData.is_null() {
                let b = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                let t: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                GIVEN.with_borrow_mut(|l| l.push(String::from_utf16_lossy(&t).into()));
                post(h, OPEN, 0);
                return LRESULT(1);
            }
        }
        WM_DROPFILES => {
            let d = HDROP(w.0 as _);
            for i in 0..DragQueryFileW(d, u32::MAX, None).min(20) {
                let mut b = vec![0; DragQueryFileW(d, i, None) as usize + 1];
                let n = DragQueryFileW(d, i, Some(&mut b)) as usize;
                GIVEN.with_borrow_mut(|l| l.push(String::from_utf16_lossy(&b[..n]).into()));
            }
            DragFinish(d);
            post(h, OPEN, 0)
        }
        TRAY => match l.0 as u32 {
            WM_LBUTTONUP => post(h, OPEN, 0),
            WM_RBUTTONUP | WM_CONTEXTMENU => post(h, MENU, 0),
            _ => {}
        },
        // Only the loop in `run` can do these. One that has the queue for a while, such as a menu's, hands them here.
        WAKE..=icon::MOVED | EDITED => {
            LATE.with_borrow_mut(|k| {
                if !k.contains(&(m, w.0, l.0)) {
                    k.push((m, w.0, l.0))
                }
            });
            SetTimer(Some(h), AGAIN, 30, None);
        }
        _ => return kit::drawn(h, m, w, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
    }
    LRESULT(0)
}
#[test]
fn enter_only_accepts_a_focused_nonserious_yes() {
    assert_eq!(enter_reply(YES, false), Some(true));
    assert_eq!(enter_reply(NO, true), Some(false));
    for id in [YES, STOP, ANSWER, MIC] {
        assert_eq!(enter_reply(id, true), None);
    }
    for id in [STOP, ANSWER, MIC] {
        assert_eq!(enter_reply(id, false), None);
    }
}
fn enter_reply(id: i32, serious: bool) -> Option<bool> {
    match id {
        NO => Some(false),
        YES if !serious => Some(true),
        _ => None,
    }
}
/// The window of Windows to pick a model file with.
fn pick_file(over: HWND) -> Option<String> {
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("GGUF"), pszSpec: w!("*.gguf") }, COMDLG_FILTERSPEC { pszName: w!("*.*"), pszSpec: w!("*.*") }]);
        d.Show(Some(over)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
fn shortcut(h: HWND, s: &str) -> Res<win::Hotkey> {
    let id = h.0 as usize;
    win::hotkey(s, move |k| {
        let h = HWND(id as _);
        post(h, hearing::KEY, k as usize);
        if k == win::Key::Tap {
            post(h, TOGGLE, 0)
        }
    })
}
struct Question {
    id: u64,
    title: String,
    detail: String,
    serious: bool,
    /// A list to pick from. Empty: it is about Yes or No.
    options: Vec<(String, String)>,
    since: Instant,
}
struct Beside {
    id: u64,
    title: String,
    state: State,
    text: String,
    /// You clicked its result to read all of it.
    whole: bool,
}
impl Beside {
    fn on(&self) -> bool {
        matches!(self.state, State::Waiting | State::Working)
    }
}
/// What stands in a box that can be scrolled, how wide it is, for which screen, and on what colour.
type Shown = (String, i32, u32, crate::art::Color);
struct Panel {
    h: HWND,
    /// The rounded shape behind the card.
    back: HWND,
    board: kit::Board,
    icon: icon::Icon,
    book: Option<form::Book>,
    /// The settings. What they say counts for all of the panel.
    pages: Pages,
    orders: Sender<Order>,
    shortcut: Option<win::Hotkey>,
    escape: Option<win::Escape>,
    phones: std::sync::Arc<Mirror>,
    ears: hearing::Hearing,
    question: Option<Question>,
    sides: Vec<Beside>,
    /// What came of a job beside, to be told in a quiet moment.
    later: Vec<(String, Instant)>,
    /// How much of the answer was said out loud.
    telling: crate::voice::Aloud,
    working: bool,
    you: String,
    heard: String,
    by: String,
    steps: Vec<String>,
    answer: String,
    hits: Vec<crate::web::Hit>,
    hint: (String, Instant),
    /// What stands in the two fields.
    draft: String,
    filter: String,
    /// The card shows, and the field to type into is on it.
    open: bool,
    typing: bool,
    /// Where the card stands, with its rounded edge.
    at: (i32, i32, i32, i32),
    /// The rows in the list to pick from.
    rows: Vec<(usize, String, String)>,
    /// The boxes that can be scrolled, and how high they would be in full.
    rich: HashMap<i32, (Shown, i32)>,
    look: Look,
    born: Instant,
    glad: Option<Instant>,
    /// Since when nothing happens any more.
    quiet: Instant,
    /// When Esc was last pressed.
    esc: Option<Instant>,
    /// What the next request is about.
    about: Vec<std::path::PathBuf>,
    /// The files he had in hand, the newest first, by the names an answer calls them.
    things: Vec<(String, std::path::PathBuf)>,
    /// What can be clicked in the text that is shown now.
    spots: RefCell<Vec<words::Spot>>,
}
/// A file or folder on a disk of this PC. Any other drive may be far away and keep the panel waiting.
fn on_disk(s: &str) -> Option<std::path::PathBuf> {
    let p = crate::paths::path(s);
    let t = p.to_str()?;
    let fixed = t.as_bytes().get(1) == Some(&b':') && unsafe { windows::Win32::Storage::FileSystem::GetDriveTypeW(&HSTRING::from(t.get(..2)?.to_owned() + "\\")) } == 3;
    (fixed && p.exists()).then_some(p)
}
/// You clicked it, so it opens. What would run something is only shown in its folder.
fn follow(goal: words::Goal) {
    thread::spawn(move || {
        let shell = WinShell::new();
        let went = match &goal {
            words::Goal::Page(u) => shell.open_url(u),
            words::Goal::File(p) if !p.exists() => Err("That file is gone.".into()),
            words::Goal::File(p) if crate::guard::runs(p) => win::run("explorer.exe", &format!("/select,\"{}\"", p.display())),
            words::Goal::File(p) => shell.open_file(p),
        };
        if let Err(e) = went {
            shell.notify("Ronin", &e)
        }
    });
}
impl Panel {
    /// The link at this letter of the text.
    fn spot(&self, at: usize) -> Option<words::Goal> {
        self.spots.borrow().iter().find(|s| (s.from..s.to).contains(&at)).map(|s| s.goal.clone())
    }
    /// The mouse over the text: a hand over a link, and a click opens it.
    fn mouse(&self, m: u32, at: LPARAM) {
        if !matches!(m, WM_MOUSEMOVE | WM_LBUTTONUP) || self.spots.borrow().is_empty() {
            return;
        }
        let h = self.board.at(ANSWER);
        let p = POINTL { x: at.0 as i16 as i32, y: (at.0 >> 16) as i16 as i32 };
        let Some(goal) = self.spot(send(h, EM_CHARFROMPOS, 0, &p as *const _ as _) as usize) else { return };
        if m == WM_MOUSEMOVE {
            unsafe {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
            }
        } else if self.marked().is_some_and(|(a, b)| a == b) {
            follow(goal)
        }
    }
    /// What is marked in the text; both the same is only the cursor.
    fn marked(&self) -> Option<(usize, usize)> {
        let mut r = CHARRANGE::default();
        send(self.board.at(ANSWER), EM_EXGETSEL, 0, &mut r as *mut _ as _);
        Some((usize::try_from(r.cpMin).ok()?, usize::try_from(r.cpMax).ok()?))
    }
    /// Whether he lets you pick from a list right now.
    fn picks(&self) -> bool {
        self.question.as_ref().is_some_and(|q| !q.options.is_empty())
    }
    /// He works on what you asked, or waits for your answer.
    fn busy(&self) -> bool {
        self.working || self.question.is_some()
    }
    /// Said out loud, if you want that.
    fn aloud(&self, l: &[String]) {
        for t in l.iter().filter(|_| self.pages.config.speak) {
            win::voice::say(t, &self.pages.config)
        }
    }
    fn mood(&self) -> Mood {
        match () {
            _ if self.question.is_some() => Mood::Asking,
            _ if self.ears.held => Mood::Listening,
            _ if win::voice::sounds() || !self.working && win::voice::busy() => Mood::Speaking,
            _ if self.working && self.steps.is_empty() => Mood::Thinking,
            _ if self.working => Mood::Working,
            _ if self.ears.live => Mood::Listening,
            _ => Mood::Idle,
        }
    }
    /// He looks the way things are now. Something moves only while something goes on.
    fn feel(&mut self) {
        let mood = self.mood();
        if self.glad.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) {
            self.glad = None;
        }
        let glad = self.glad.is_some();
        let moves = mood != Mood::Idle || glad;
        let still = kit::still();
        let t = if still { 1.0 } else { self.born.elapsed().as_secs_f32() };
        let level = match mood {
            Mood::Listening => win::mic::LOUD.load(Ordering::Relaxed) as f32 / 1000.0,
            Mood::Speaking => win::voice::level(),
            _ => 0.0,
        };
        let new = Look { mood, glad, level, t: if moves { t } else { 1.0 }, still };
        let turned = (new.mood, new.glad) != (self.look.mood, self.look.glad);
        if new == self.look {
            return;
        }
        self.look = new;
        if self.icon.on {
            self.icon.draw(&new);
        }
        if self.open {
            self.board.look(new);
        }
        if turned {
            if mood == Mood::Idle {
                self.quiet = Instant::now();
            }
            self.icon.name(mood.word());
            self.draw();
            unsafe {
                if moves {
                    SetTimer(Some(self.h), BEAT, 33, None);
                } else {
                    let _ = KillTimer(Some(self.h), BEAT);
                }
            }
        }
    }
    /// Twice a second: what only shows for a while goes.
    fn tick(&mut self) {
        self.feel();
        // A job beside is told in a quiet moment: not into your words, nor into his own.
        self.later.retain(|l| l.1.elapsed().as_secs() < 120);
        if !self.later.is_empty() && !win::voice::busy() && self.heard.is_empty() && !self.ears.held && self.question.is_none() && !(self.working && !self.answer.is_empty()) {
            let t = self.later.remove(0).0;
            self.aloud(&[t])
        }
        if self.ears.tried.is_some_and(|t| t.elapsed().as_secs() >= 4) {
            self.ears.tried = None;
            let t = win::voice::trouble();
            if self.pages.config.voice_from == "server" && !t.is_empty() {
                self.pages.rest.voiced = format!("{t} You heard the built-in voice.");
                self.leaf(false)
            }
        }
        let since = self.hint.1.elapsed().as_secs();
        if !self.hint.0.is_empty() && since >= 8 {
            self.hint.0.clear();
            self.draw();
        }
        let idle = self.look.mood == Mood::Idle && !self.typing && self.draft.is_empty() && !self.sides.iter().any(Beside::on) && self.later.is_empty();
        if self.open && idle && self.quiet.elapsed().as_secs() >= if self.hits.is_empty() { 14 } else { 40 } && unsafe { GetForegroundWindow() } != self.h {
            self.hide()
        }
        if self.pages.rest.busy != self.busy() {
            self.pages.rest.busy ^= true;
            self.leaf(false)
        }
        if self.book.is_some() && self.pages.tick() {
            self.leaf(false)
        }
    }
    /// Esc is heard in other windows too, for as long as there is something to end.
    fn watch(&mut self) {
        if !self.open && !self.busy() && !self.sides.iter().any(Beside::on) && !win::glass::numbered() {
            self.escape = None;
        } else if self.escape.is_none() {
            let h = self.h.0 as usize;
            self.escape = win::Escape::new(move |twice| post(HWND(h as _), FAR, twice as _)).ok();
        }
    }
    /// Esc in another window takes the numbers away. Twice ends everything, side jobs too, also when the panel is hidden. The first of the two may have gone to the panel and closed it.
    fn far(&mut self, twice: bool) {
        if twice || unsafe { GetForegroundWindow() } != self.h {
            win::glass::unnumber()
        }
        if twice {
            self.stop(true);
            self.close()
        }
        self.watch()
    }
    fn beside(&mut self, id: u64, title: String, state: State, text: String) {
        // A job at its time that ended without a word leaves nothing behind.
        let gone = state == State::Stopped && text.is_empty();
        let new = Beside { id, title, state, text, whole: false };
        let over = !new.on();
        match self.sides.iter_mut().find(|b| b.id == id) {
            Some(b) if b.state == new.state && b.text == new.text => return,
            Some(b) => *b = new,
            None => self.sides.push(new),
        }
        if gone {
            self.sides.retain(|b| b.id != id);
        }
        self.watch();
        if over && !gone {
            let b = self.sides.iter().find(|b| b.id == id).unwrap();
            if b.state != State::Stopped {
                if self.pages.config.speak {
                    self.later.push((format!("{}. {}", b.title.replace('…', ""), crate::voice::gist(&b.text)), Instant::now()))
                }
                self.quiet = Instant::now();
                return self.peek();
            }
        }
        self.draw()
    }
    fn send(&self, order: Order) {
        if matches!(order, Order::Ask(_) | Order::Stop | Order::Halt(0) | Order::Quit) {
            win::voice::hush()
        }
        let _ = self.orders.send(order);
    }
    /// A line that goes by itself after a while.
    fn say(&mut self, s: impl Into<String>) {
        self.hint = (s.into(), Instant::now());
        self.draw()
    }
    /// Takes the files that were handed over, and shows what the next request is about.
    fn given(&mut self) {
        for p in GIVEN.take().into_iter().filter(|p| p.exists()) {
            if !self.about.contains(&p) && self.about.len() < 20 {
                self.about.push(p)
            }
        }
    }
    /// What stands in the empty field.
    fn cue(&self) -> String {
        match &self.about[..] {
            [] => "Tell Ronin what to do".into(),
            [p] => format!("Ask about {}", crate::paths::short(p)),
            l => format!("Ask about these {}", l.len()),
        }
    }
    /// The request, together with the files it is about.
    fn with_files(&mut self, ask: String) -> String {
        let l = std::mem::take(&mut self.about);
        if l.is_empty() {
            return ask;
        }
        let ask = if ask.trim().is_empty() { "What is this? Tell me in a few sentences.".into() } else { ask };
        format!("{ask}\n(This is about: {})", l.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("; "))
    }

    // Opening and closing.

    fn put_up(&mut self) {
        self.word();
        self.open = true;
        self.draw();
        unsafe {
            for h in [self.back, self.h] {
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            SetTimer(Some(self.h), TICK, 500, None);
        }
        self.watch()
    }
    /// The card comes up over the other windows, and the one you work in stays the one you work in.
    fn peek(&mut self) {
        if !self.open {
            self.send(Order::Wake);
        }
        self.put_up()
    }
    /// The card with the field to type into, and the keyboard goes there.
    fn write(&mut self) {
        self.given();
        self.send(Order::Wake);
        self.icon.show(true);
        self.typing = true;
        self.put_up();
        unsafe {
            let _ = SetForegroundWindow(self.h);
        }
        self.settle()
    }
    /// The keyboard goes to what you need next.
    fn settle(&self) {
        let many = self.question.as_ref().is_some_and(|q| q.options.len() > 6);
        focus(self.board.at(if many { FILTER } else if self.picks() { PICKS } else if self.typing { ASK } else if self.question.is_some() { NO } else { CLOSE }))
    }
    fn hide(&mut self) {
        (self.open, self.typing) = (false, false);
        self.draft.clear();
        show(self.h, false);
        show(self.back, false);
        if self.book.is_none() {
            unsafe {
                let _ = KillTimer(Some(self.h), TICK);
            }
        }
        self.watch()
    }
    /// He ends what he does. The jobs beside it end only with `all`.
    fn stop(&mut self, all: bool) {
        win::voice::hush();
        win::glass::unnumber();
        if all && (self.busy() || self.sides.iter().any(Beside::on)) {
            self.send(Order::Stop)
        } else if self.working {
            self.send(Order::Halt(0))
        }
    }
    fn close(&mut self) {
        if self.ears.live {
            self.ears.drop()
        }
        self.stop(false);
        self.hide();
        self.feel()
    }
    /// One tap: stops him if he is busy, closes him if he is open, and otherwise opens him.
    fn tap(&mut self) {
        if self.busy() || win::voice::busy() {
            self.stop(true)
        } else if self.open {
            self.close()
        } else {
            self.write();
            if self.pages.config.listen && !self.ears.live && crate::ear::here() {
                self.live(true)
            }
        }
        self.feel()
    }
    /// Esc on the card stops first, then closes. Twice in a row ends everything.
    fn escape(&mut self) {
        let twice = self.esc.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if twice {
            self.esc = None;
            self.stop(true);
            self.close()
        } else if win::glass::numbered() && !self.busy() {
            win::glass::unnumber()
        } else if self.busy() || win::voice::busy() {
            self.stop(true)
        } else {
            self.close()
        }
        self.feel()
    }

    // What you say to him.

    fn typed(&mut self) {
        let t = text(self.board.at(ASK));
        self.draft.clear();
        set(self.board.at(ASK), "");
        if let Some(on) = said::live(&t) {
            return self.live(on);
        }
        if self.question.is_some() && !t.trim().is_empty() {
            // Typed by hand, so nobody else in the room can have said it.
            let s = said::Scene { his: String::new(), open: false, ..self.scene() };
            match said::meant(&t, &s) {
                said::Do::Nothing => {}
                said::Do::Stop => self.stop(true),
                said::Do::Reply(yes) => self.pick(yes as usize),
                said::Do::Pick(n) => self.pick(n),
                said::Do::Tell(s) => self.say(s),
                said::Do::Ask(t) => {
                    self.pick(0);
                    self.request(t)
                }
            }
            return;
        }
        if t.trim().is_empty() && self.about.is_empty() {
            return;
        }
        self.request(t)
    }
    fn request(&mut self, t: String) {
        let new = crate::links::known::asked(&t).filter(|k| !crate::links::items().iter().any(|i| i.kind == k.id));
        if let Some(k) = new {
            if k.how == crate::links::known::How::Click {
                self.send(Order::Link(crate::engine::Linking::Add(Box::new(crate::links::Wish::of(k)))));
            } else {
                self.settings(None);
                self.pages.show(k);
                self.leaf(false);
                if let Some(b) = &self.book {
                    b.first()
                }
            }
            return;
        }
        if self.working {
            self.you = format!("{}\n{}", self.you, t.trim());
        }
        let t = self.with_files(t);
        self.send(Order::Ask(t));
        self.draw()
    }
    /// 0 is No or none of them, 1 is Yes or the first.
    fn pick(&mut self, n: usize) {
        // What was typed or clicked before you could read it doesn't count.
        if self.question.as_ref().is_none_or(|q| q.since.elapsed() < Duration::from_millis(600)) {
            return;
        }
        let q = self.question.take().unwrap();
        self.send(if q.options.is_empty() { Order::Reply { id: q.id, yes: n > 0 } } else { Order::Pick { id: q.id, n } });
        self.over()
    }
    /// The question is gone from the card.
    fn over(&mut self) {
        self.filter.clear();
        self.rows.clear();
        let mine = unsafe { GetForegroundWindow() } == self.h;
        self.feel();
        self.draw();
        if mine {
            self.settle()
        }
    }
    fn event(&mut self, event: Event) {
        let (news, deeds) = self.pages.hear(&event);
        self.deeds(deeds);
        if news {
            self.leaf(false)
        }
        match event {
            Event::Begun(t) => {
                win::voice::hush();
                self.telling = Default::default();
                self.working = true;
                self.heard.clear();
                self.answer.clear();
                self.hits.clear();
                self.by.clear();
                self.steps.clear();
                self.hint.0.clear();
                self.glad = None;
                self.you = t.split("\n(This is about: ").next().unwrap_or("").trim().into();
                self.sides.retain(Beside::on);
            }
            Event::Side { id, title, state, text } => return self.beside(id, title, state, text),
            Event::Thing(p) => {
                let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
                self.things.retain(|t| !t.0.eq_ignore_ascii_case(&n));
                self.things.insert(0, (n, p));
                self.things.truncate(60);
                return;
            }
            Event::Hits(l) => self.hits = l,
            Event::Step(s) => {
                if self.steps.last() == Some(&s) {
                    return;
                }
                self.steps.push(s);
            }
            Event::Words(s) => {
                if self.answer == s {
                    return;
                }
                let l = self.telling.words(&s, self.pages.config.speak_all);
                self.aloud(&l);
                self.answer = s;
            }
            Event::Answer { text, by, ok } => {
                let l = self.telling.end(&text, self.pages.config.speak_all);
                self.aloud(&l);
                (self.answer, self.by) = (text, by);
                self.glad = ok.then(Instant::now);
                self.quiet = Instant::now();
                self.draw();
                unsafe { NotifyWinEvent(EVENT_OBJECT_LIVEREGIONCHANGED, self.board.at(ANSWER), OBJID_CLIENT.0, 0) }
            }
            // A question that is still open belongs to a job beside this one.
            Event::Idle => {
                self.working = false;
                self.quiet = Instant::now();
            }
            e @ (Event::Question { .. } | Event::Choice { .. }) => {
                let (id, title, detail, serious, options) = match e {
                    Event::Question { id, title, detail, serious } => (id, title, detail, serious, vec![]),
                    Event::Choice { id, title, detail, options } => (id, title, detail, false, options),
                    _ => return,
                };
                self.aloud(std::slice::from_ref(&title));
                self.filter.clear();
                self.rows.clear();
                self.question = Some(Question { id, title, detail, serious, options, since: Instant::now() });
                self.watch();
                self.feel();
                self.peek();
                if unsafe { GetForegroundWindow() } == self.h {
                    self.settle()
                }
                return;
            }
            Event::Over(id) => {
                if self.question.as_ref().is_some_and(|q| q.id == id) {
                    self.question = None;
                    self.over();
                }
            }
            Event::Changed | Event::Near(_) | Event::Fetched { .. } | Event::Small(_) | Event::Eyes(_) | Event::Checked { .. } => {}
        }
        self.watch();
        self.feel();
        self.draw()
    }
    /// A button of the card, or a line of the menu.
    fn action(&mut self, id: i32) -> bool {
        match id {
            CLOSE => self.close(),
            STOP => self.stop(true),
            MIC => self.live(!self.ears.live),
            YES | NO => self.pick((id == YES) as usize),
            ASK => self.settle(),
            _ if (HIT..HIT + HITS as i32).contains(&id) => {
                if let Some(h) = self.hits.get((id - HIT) as usize) {
                    follow(if h.link.starts_with("http") { words::Goal::Page(h.link.clone()) } else { words::Goal::File(h.link.clone().into()) })
                }
            }
            _ if (SIDE..SIDE + 4 * SIDES as i32).contains(&id) => {
                let n = self.sides.len().saturating_sub(SIDES) + (id - SIDE) as usize / 4;
                let Some(s) = self.sides.get_mut(n) else { return true };
                if (id - SIDE) % 4 == 3 {
                    let id = s.id;
                    self.send(Order::Halt(id));
                } else if (id - SIDE) % 4 == 2 {
                    s.whole = !s.whole;
                    self.draw()
                }
            }
            _ => {}
        }
        true
    }

    // The settings.

    /// Opens them, at this page if it is told.
    fn settings(&mut self, page: Option<Page>) {
        if self.book.is_none() {
            self.pages.begin();
            match form::Book::open(self.h) {
                Ok(b) => self.book = Some(b),
                Err(e) => return self.say(e),
            }
            self.pages.rest.files = win::menu::on();
            self.pages.rest.voices = win::voice::voices();
            unsafe {
                SetTimer(Some(self.h), TICK, 500, None);
            }
        }
        if let Some(p) = page {
            self.pages.turn(p)
        }
        self.leaf(true);
        if let Some(b) = &self.book {
            b.front()
        }
    }
    /// The page is shown as it is now.
    fn leaf(&mut self, again: bool) {
        if let Some(Err(e)) = self.book.as_mut().map(|b| b.show(&self.pages, again)) {
            self.say(e)
        }
    }
    fn shut_settings(&mut self) {
        self.new_keys();
        self.book = None;
        if !self.open {
            unsafe {
                let _ = KillTimer(Some(self.h), TICK);
            }
        }
    }
    /// Something on the page was clicked.
    fn clicked(&mut self, c: HWND) {
        let Some(b) = self.book.as_ref().and_then(|b| b.part(c)) else { return };
        let act = match b.what {
            kit::What::Act(a) => Some(a),
            kit::What::Menu(now, l) => {
                let lines: Vec<(String, bool)> = l.iter().map(|x| (x.0.clone(), x.1.is_some())).collect();
                kit::choose(self.h, Some(c), &lines, &|i| !now.is_empty() && l[i].0 == now).and_then(|i| l.get(i).and_then(|x| x.1.clone()))
            }
            _ => None,
        };
        if let Some(a) = act {
            let d = self.pages.act(a);
            self.deeds(d);
            self.leaf(false);
        }
    }
    fn wrote(&mut self, c: HWND) {
        let Some(kit::What::Slot(s)) = self.book.as_ref().and_then(|b| b.part(c)).map(|b| b.what) else { return };
        if self.pages.write(s, &text(c)) {
            self.kept()
        }
        self.leaf(false)
    }
    /// You typed another shortcut and are done with it.
    fn new_keys(&mut self) {
        let t = self.pages.typed(Slot::Shortcut);
        if t.eq_ignore_ascii_case(&crate::pages::keys(&self.pages.config.hotkey)) {
            return;
        }
        let t = t.to_lowercase();
        // The old one goes first, for it may be a part of the new one.
        let old = self.shortcut.take();
        let new = shortcut(self.h, &t);
        self.pages.rest.trouble = None;
        match new {
            Ok(k) => {
                drop(old);
                self.shortcut = Some(k);
                self.pages.config.hotkey = t;
                self.kept();
            }
            Err(e) => {
                drop(old);
                self.shortcut = shortcut(self.h, &self.pages.config.hotkey).ok();
                self.pages.rest.trouble = Some(("shortcut", e));
            }
        }
        let k = crate::pages::keys(&self.pages.config.hotkey);
        self.pages.write(Slot::Shortcut, &k);
        self.leaf(false)
    }
    fn kept(&mut self) {
        if self.pages.config.save().is_err() {
            self.say("Cannot save settings.")
        }
        self.send(Order::Reload);
        self.phones.free(self.pages.config.overdrive);
        if !self.pages.config.speak {
            win::voice::hush()
        }
        self.draw()
    }
    fn deeds(&mut self, l: Vec<Deed>) {
        for d in l {
            match d {
                Deed::Kept => self.kept(),
                Deed::Sure(t, more, yes, a) => {
                    if self.sure(&t, &more, &yes) {
                        let d = self.pages.act(a);
                        self.deeds(d)
                    }
                }
                Deed::Corner => {
                    self.icon.place(None);
                    self.moved()
                }
                Deed::Startup(on) => {
                    let r = win::startup(on);
                    self.pages.rest.trouble = r.as_ref().err().map(|e| ("startup", e.clone()));
                    if r.is_ok() {
                        self.pages.config.startup = on;
                        self.kept()
                    }
                }
                Deed::Files(on) => {
                    self.pages.rest.trouble = win::menu::set(on).err().map(|e| ("files", e));
                    self.pages.rest.files = win::menu::on();
                }
                Deed::HearIt => {
                    win::voice::hush();
                    win::voice::retry();
                    win::voice::say(crate::voice::TRY, &self.pages.config);
                    self.ears.tried = Some(Instant::now())
                }
                Deed::Voices => self.voices(),
                Deed::Pack(p, g) => self.pack(p, g),
                Deed::Read(on) => self.read(on),
                Deed::Look => self.look_for_new(),
                Deed::Update(Get::Get) => self.get_new(),
                Deed::Update(_) => self.leave_new(),
                Deed::Hearing(Get::Get) => self.get_hearing(),
                Deed::Hearing(Get::Leave) => self.leave_hearing(),
                Deed::Hearing(Get::Drop) => self.lose_hearing(),
                Deed::Phone => self.phone(),
                Deed::Log => self.log(),
                Deed::Pick => {
                    let over = self.book.as_ref().map_or(self.h, |b| b.h);
                    if let Some(f) = pick_file(over) {
                        let d = self.pages.act(crate::pages::Act::QuickTake(f));
                        self.deeds(d)
                    }
                }
            }
        }
    }
    /// The icon was put somewhere else, or the screen is another one.
    fn moved(&mut self) {
        self.icon.draw(&self.look);
        self.draw()
    }
}
fn forward(link: Link, h: HWND) -> (Sender<Order>, mpsc::Receiver<Event>, std::sync::Arc<Mirror>) {
    let (tx, rx) = mpsc::channel();
    let phones = Mirror::new(link.orders.clone(), win::shut);
    let mirror = phones.clone();
    let id = h.0 as usize;
    thread::spawn(move || {
        let mut last = None::<Instant>;
        let mut pending = None;
        while let Some(mut event) = pending.take().or_else(|| link.events.recv().ok()) {
            if matches!(event, Event::Words(_)) {
                if let Some(t) = last {
                    while let Some(left) = Duration::from_millis(50).checked_sub(t.elapsed()) {
                        match link.events.recv_timeout(left) {
                            Ok(e @ Event::Words(_)) => event = e,
                            Ok(e) => {
                                pending = Some(e);
                                break;
                            }
                            Err(_) => break,
                        }
                    }
                }
                last = Some(Instant::now());
            }
            mirror.hear(&event);
            if tx.send(event).is_err() {
                break;
            }
            post(HWND(id as _), WAKE, 0)
        }
    });
    (link.orders, rx, phones)
}
pub fn run(link: Link) -> Res<()> {
    unsafe {
        let mutex = CreateMutexW(None, false, w!("Local\\RoninPanel")).map_err(|_| "Cannot start Ronin.")?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            for _ in 0..60 {
                if let Ok(h) = FindWindowW(CLASS, None) {
                    let mut pid = 0;
                    GetWindowThreadProcessId(h, Some(&mut pid));
                    let _ = AllowSetForegroundWindow(pid);
                    for f in std::env::args_os().skip(2) {
                        use std::os::windows::ffi::OsStrExt;
                        let t: Vec<u16> = f.encode_wide().collect();
                        let c = COPYDATASTRUCT { dwData: ABOUT, cbData: t.len() as u32 * 2, lpData: t.as_ptr() as _ };
                        let _ = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&c as *const _ as _), SMTO_ABORTIFHUNG, 3000, None);
                    }
                    post(h, OPEN, 0);
                    let _ = CloseHandle(mutex);
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(20))
            }
            return Err("Ronin is already starting.".into());
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        LoadLibraryW(w!("Msftedit.dll")).map_err(|_| "Cannot load RichEdit.")?;
        let instance = GetModuleHandleW(None).map_err(|_| "Cannot load Ronin.")?.into();
        let icon = LoadIconW(Some(instance), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).map_err(|_| "Cannot load the icon.")?;
        RegisterClassW(&WNDCLASSW { hInstance: instance, lpszClassName: CLASS, lpfnWndProc: Some(proc), hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
        let back = card::backdrop()?;
        let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("Ronin"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 1, 1, Some(back), None, Some(instance), None).map_err(|_| "Cannot open the panel.")?;
        let mut config = Config::load();
        config.phone |= DEMO.load(Ordering::Relaxed);
        let key = shortcut(h, &config.hotkey);
        let mut tray = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as _, hWnd: h, uID: 1, uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE, hIcon: icon, uCallbackMessage: TRAY, ..Default::default() };
        tray.szTip[..5].copy_from_slice(w!("Ronin").as_wide());
        if !Shell_NotifyIconW(NIM_ADD, &tray).as_bool() {
            // Right after signing in the taskbar may be too busy to answer. That is no reason to be gone.
            SetTimer(Some(h), ICON, 2000, None);
        }
        win::TRAY.store(h.0 as _, Ordering::Relaxed);
        win::glass::ON.store(true, Ordering::Relaxed);
        if key.is_ok() {
            let _ = SetPropW(h, w!("RoninReady"), Some(HANDLE(1 as _)));
        }
        let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
        let plans = link.plans.clone();
        let (orders, events, phones) = forward(link, h);
        let hidden = std::env::args().any(|a| a == "--hidden" || a == "--after");
        let now = Instant::now();
        let spot = config.spot;
        let welcomed = config.welcomed;
        let mut pages = Pages::new(config, orders.clone(), std::sync::Arc::new(WinShell::new()));
        phones.free(pages.config.overdrive);
        (pages.plans, pages.phones, pages.demo) = (plans, Some(phones.clone()), DEMO.load(Ordering::Relaxed));
        let mut panel = Panel {
            h,
            back,
            board: kit::Board::new(h),
            icon: icon::Icon::new(h, spot)?,
            book: None,
            pages,
            orders,
            shortcut: None,
            escape: None,
            phones,
            ears: hearing::Hearing::new(h),
            question: None,
            sides: vec![],
            later: vec![],
            telling: Default::default(),
            working: false,
            you: String::new(),
            heard: String::new(),
            by: String::new(),
            steps: vec![],
            answer: String::new(),
            hits: vec![],
            hint: (String::new(), now),
            draft: String::new(),
            filter: String::new(),
            open: false,
            typing: false,
            at: (0, 0, 0, 0),
            rows: vec![],
            rich: HashMap::new(),
            look: Look { t: 1.0, ..Default::default() },
            born: now,
            glad: None,
            quiet: now,
            esc: None,
            about: vec![],
            things: vec![],
            spots: Default::default(),
        };
        panel.icon.place(spot);
        panel.icon.draw(&panel.look);
        panel.icon.show(true);
        for (at, w) in win::MINE.iter().zip([h, back, panel.icon.h]) {
            at.store(w.0 as _, Ordering::Relaxed);
        }
        panel.phone();
        panel.daily();
        DragAcceptFiles(h, true);
        if win::menu::on() {
            // He may have been moved to another folder since.
            let _ = win::menu::set(true);
        }
        GIVEN.with_borrow_mut(|l| l.extend(std::env::args_os().skip(1).skip_while(|a| a != "--about").skip(1).map(std::path::PathBuf::from)));
        match key {
            Ok(k) => panel.shortcut = Some(k),
            Err(e) => {
                panel.peek();
                panel.say(e)
            }
        }
        if GIVEN.with_borrow(|l| !l.is_empty()) {
            panel.write()
        } else if !welcomed && !hidden {
            panel.settings(None)
        }
        let (mut msg, mut had) = (MSG::default(), None);
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let m = msg.message;
            let (wp, lp) = (msg.wParam.0, msg.lParam);
            if m == taskbar {
                let _ = Shell_NotifyIconW(NIM_ADD, &tray);
                continue;
            }
            if msg.hwnd == h {
                let mut known = true;
                match m {
                    WAKE => {
                        // All there are: some of their knocks may have gone unheard.
                        while let Ok(e) = events.try_recv() {
                            panel.event(e)
                        }
                    }
                    WM_TIMER if wp == ICON => {
                        // It may be there although the answer came too late.
                        if Shell_NotifyIconW(NIM_MODIFY, &tray).as_bool() || Shell_NotifyIconW(NIM_ADD, &tray).as_bool() {
                            let _ = KillTimer(Some(h), ICON);
                        }
                    }
                    WM_TIMER if wp == AGAIN => {
                        let _ = KillTimer(Some(h), AGAIN);
                        for (m, w, l) in LATE.take() {
                            let _ = PostMessageW(Some(h), m, WPARAM(w), LPARAM(l));
                        }
                    }
                    WM_TIMER if wp == TICK => panel.tick(),
                    WM_TIMER if wp == BEAT => panel.feel(),
                    OPEN => panel.write(),
                    TOGGLE => panel.tap(),
                    FAR => panel.far(wp == 1),
                    hearing::KEY => panel.key([win::Key::Down, win::Key::Tap, win::Key::Held, win::Key::Up][wp.min(3)]),
                    hearing::HEARD => panel.heard(),
                    MENU => {
                        if !panel.menu() {
                            break;
                        }
                    }
                    ACTION => {
                        panel.action(wp as i32);
                    }
                    EDITED if wp as i32 == ASK => panel.draft = text(panel.board.at(ASK)),
                    EDITED => {
                        panel.filter = text(panel.board.at(FILTER));
                        panel.draw()
                    }
                    icon::MOVED => {
                        if wp == 0 {
                            let r = panel.icon.at().0;
                            panel.pages.config.spot = Some((r.left, r.top));
                            panel.kept()
                        }
                        let s = panel.pages.config.spot;
                        panel.icon.place(s);
                        panel.moved()
                    }
                    LAYOUT => panel.draw(),
                    THEME => {
                        panel.moved();
                        panel.leaf(true)
                    }
                    form::CLICK => panel.clicked(HWND(wp as _)),
                    form::TYPED => panel.wrote(HWND(wp as _)),
                    form::TURN => {
                        if let Some(p) = panel.book.as_ref().and_then(|b| b.picked()).filter(|p| *p != panel.pages.page) {
                            panel.pages.turn(p);
                            panel.leaf(false)
                        }
                    }
                    form::SHUT => panel.shut_settings(),
                    form::DRAG => {
                        if let Some(b) = &mut panel.book {
                            b.drag(wp == 1, lp.0 as i32)
                        }
                    }
                    _ => known = false,
                }
                if known {
                    continue;
                }
            }
            if panel.book.as_ref().is_some_and(|b| b.owns(msg.hwnd)) {
                panel.leafing(&msg, &mut had);
                continue;
            }
            if !panel.keyed(&msg) && !IsDialogMessageW(h, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if msg.hwnd.is_invalid() {
                continue;
            }
            if m == WM_LBUTTONUP && panel.picks() && msg.hwnd == panel.board.at(PICKS) {
                // One click on a line is enough.
                if let Some(n) = panel.pointed(lp) {
                    panel.pick(n)
                }
            } else if msg.hwnd == panel.board.at(ANSWER) {
                panel.mouse(m, lp)
            }
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &tray);
        panel.send(Order::Quit);
        drop(panel);
        let _ = DestroyWindow(h);
        let _ = CloseHandle(mutex);
        CoUninitialize();
        Ok(())
    }
}
impl Panel {
    /// The keyboard and the wheel on the card. True: that was all there is to do.
    fn keyed(&mut self, msg: &MSG) -> bool {
        let id = unsafe { GetDlgCtrlID(msg.hwnd) };
        if msg.message == WM_MOUSEWHEEL {
            // Over a box that is longer than what shows of it.
            let at = unsafe {
                let p = POINT { x: msg.lParam.0 as i16 as i32, y: (msg.lParam.0 >> 16) as i16 as i32 };
                WindowFromPoint(p)
            };
            let lines = -((msg.wParam.0 >> 16) as i16 as isize) * 3 / 120;
            if at == self.board.at(PICKS) {
                let top = send(at, LB_GETTOPINDEX, 0, 0) + lines.signum();
                send(at, LB_SETTOPINDEX, top.max(0) as _, 0);
            } else if at == self.board.at(ANSWER) || at == self.board.at(DETAIL) {
                send(at, windows::Win32::UI::Controls::EM_LINESCROLL, 0, lines);
                self.draw()
            }
            return true;
        }
        if !matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) || !(msg.hwnd == self.h || unsafe { IsChild(self.h, msg.hwnd) }.as_bool()) {
            return false;
        }
        let key = msg.wParam.0;
        let again = msg.lParam.0 & (1 << 30) != 0;
        if key == 27 {
            if !again {
                self.escape()
            }
            return true;
        }
        if key == 13 && again {
            return true;
        }
        match (key, id) {
            (13, ASK) => self.typed(),
            (13, FILTER | PICKS) => {
                if let Some(n) = self.chosen() {
                    self.pick(n)
                }
            }
            // From the field down into the list, and back.
            (40, FILTER) => focus(self.board.at(PICKS)),
            (13, ANSWER) => {
                if let Some(goal) = self.marked().and_then(|m| self.spot(m.0)) {
                    follow(goal)
                }
            }
            (13, YES | NO) => {
                // Enter never says Yes to something serious. That takes a click or the space bar.
                if let Some(yes) = enter_reply(id, self.question.as_ref().is_some_and(|q| q.serious)) {
                    self.pick(yes as usize)
                }
            }
            (13, _) => {
                self.action(id);
            }
            (32 | 78 | 89, YES | NO) if again => {}
            _ => return false,
        }
        true
    }
    /// A message for the settings window.
    fn leafing(&mut self, msg: &MSG, had: &mut Option<isize>) {
        let Some(b) = &mut self.book else { return };
        let top = b.h;
        let mut done = true;
        match (msg.message, msg.wParam.0) {
            (WM_MOUSEWHEEL, w) => b.roll((w >> 16) as i16 as i32),
            (WM_KEYDOWN, 27) => return self.shut_settings(),
            (WM_KEYDOWN, 13) => {
                let (f, main) = (unsafe { GetFocus() }, b.enter());
                if b.part(f).is_some_and(|x| x.what == kit::What::Slot(Slot::Shortcut)) {
                    self.new_keys()
                } else if let Some(c) = main {
                    self.clicked(c)
                }
            }
            (WM_KEYDOWN, k @ (33 | 34)) => b.roll(if k == 33 { 600 } else { -600 }),
            _ => done = false,
        }
        if !done {
            unsafe {
                if !IsDialogMessageW(top, msg).as_bool() {
                    let _ = TranslateMessage(msg);
                    DispatchMessageW(msg);
                }
            }
        }
        // Where the keyboard went is shown, and what was typed as a new shortcut counts once you leave it.
        let now = unsafe { GetFocus() }.0 as isize;
        if *had != Some(now) {
            let left = had.replace(now).and_then(|w| self.book.as_ref()?.part(HWND(w as _)));
            if let Some(b) = &mut self.book {
                b.follow()
            }
            if left.is_some_and(|x| x.what == kit::What::Slot(Slot::Shortcut)) {
                self.new_keys()
            }
        }
    }
}
pub fn demo() -> Res<()> {
    let (orders, rx) = mpsc::channel();
    let (tx, events) = mpsc::channel();
    thread::spawn(move || {
        let sample="**Ready to help**\n\nAsk me to find a file or work in an open window.\n\n- Try a short request\n- Press Esc twice to stop";
        if !std::env::args().any(|a| a == "--hidden") {
            let _ = tx.send(Event::Answer {
                text: sample.into(),
                by: "Ronin".into(),
                ok: true,
            });
        }
        while let Ok(order) = rx.recv() {
            let side = |state, text: &str| Event::Side { id: 7, title: "Slow one".into(), state, text: text.into() };
            match order {
                Order::Ask(s) if s == "two at once" => {
                    let _ = tx.send(Event::Begun(s));
                    let _ = tx.send(side(State::Working, "Reading"));
                }
                Order::Ask(s) if s == "one more thing" => {
                    let _ = tx.send(Event::Answer { text: "That came through.".into(), by: "Ronin".into(), ok: true });
                    let _ = tx.send(Event::Idle);
                }
                Order::Ask(s) if s == "something to click" => {
                    let f = std::env::temp_dir().join("Ronin demo.txt");
                    let _ = std::fs::write(&f, "It opened.");
                    let _ = tx.send(Event::Begun(s));
                    let _ = tx.send(Event::Thing(f.clone()));
                    let hit = |title: &str, link: String, note: &str| crate::web::Hit { title: title.into(), link, note: note.into() };
                    let _ = tx.send(Event::Hits(vec![hit("Ronin demo.txt", f.display().to_string(), "~\\Temp · just now"), hit("Their page", "https://example.com/a".into(), "")]));
                    let _ = tx.send(Event::Answer { text: "Ronin demo.txt is **ready**. More is on [their page](https://example.com/a), and in ~\\ too.".into(), by: "Ronin".into(), ok: true });
                    let _ = tx.send(Event::Idle);
                }
                Order::Ask(s) if s == "which one" => {
                    let _ = tx.send(Event::Begun(s));
                    let _ = tx.send(Event::Choice { id: 2, title: "Which one?".into(), detail: String::new(), options: vec![("Visual Studio 2022".into(), String::new()), ("Visual Studio Code".into(), "the small one".into()), ("Visual Studio Installer".into(), String::new())] });
                }
                Order::Ask(s) if s == "without a brain" => {
                    let _ = tx.send(Event::Begun(s));
                    let _ = tx.send(Event::Answer { text: crate::brain::NONE.into(), by: "Ronin".into(), ok: false });
                    let _ = tx.send(Event::Idle);
                }
                Order::SignIn(m) => {
                    let _ = tx.send(Event::Fetched { text: format!("{}: only a demo.", m.name), done: true, ok: false });
                }
                Order::Pick { id, n } => {
                    let _ = tx.send(Event::Over(id));
                    let _ = tx.send(Event::Answer { text: format!("Number {n} it is."), by: "Ronin".into(), ok: true });
                    let _ = tx.send(Event::Idle);
                }
                Order::Near => {
                    let _ = tx.send(Event::Near(vec![crate::near::Found { name: "Ollama".into(), url: "http://127.0.0.1:11434/v1".into(), place: "This PC".into(), models: vec!["demo:1b".into(), "demo:9b".into()] }]));
                }
                Order::Ask(s) if s == "in a moment" => {
                    let _ = tx.send(Event::Begun(s));
                    let tx = tx.clone();
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(900));
                        for t in ["Nearly.", "It came."] {
                            let _ = tx.send(Event::Answer { text: t.into(), by: "Ronin".into(), ok: true });
                        }
                        let _ = tx.send(Event::Idle);
                    });
                }
                Order::Ask(s) => {
                    let _ = tx.send(Event::Begun(s.clone()));
                    let _ = tx.send(Event::Step("Reading".into()));
                    for word in ["One", "One moment"] {
                        let _ = tx.send(Event::Words(word.into()));
                        thread::sleep(Duration::from_millis(100))
                    }
                    let _ = tx.send(Event::Question {
                        id: 1,
                        title: "Continue?".into(),
                        detail: s,
                        serious: true,
                    });
                }
                Order::Reply { id, yes } => {
                    let _ = tx.send(Event::Over(id));
                    let _ = tx.send(Event::Answer {
                        text: if yes { "Yes" } else { "No" }.into(),
                        by: "Ronin".into(),
                        ok: true,
                    });
                    let _ = tx.send(Event::Idle);
                }
                Order::Check { mind, how, .. } => {
                    let _ = tx.send(Event::Checked { brain: mind.name.clone(), how, ok: Some(true), text: "Only a demo.".into(), models: vec![] });
                }
                Order::Stop | Order::Halt(_) => {
                    let _ = tx.send(side(State::Stopped, "Stopped."));
                    let _ = tx.send(Event::Over(1));
                    let _ = tx.send(Event::Idle);
                }
                Order::Quit => break,
                _ => {}
            }
        }
    });
    // A real list, in a file of its own, with one job that is far away.
    let file = std::env::temp_dir().join(format!("ronin-demo-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let plans = crate::engine::keeper(std::sync::Arc::new(WinShell::new()), file.clone())?;
    plans.add("water the plants", plans.rule("09:00", "every day", None, false)?, None, None)?;
    DEMO.store(true, Ordering::Relaxed);
    crate::config::test();
    // What is changed there is kept at once, and must never be your own.
    let own = std::env::temp_dir().join(format!("ronin-demo-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&own);
    std::env::set_var("RONIN_TRIAL", &own);
    if !std::env::args().any(|a| a == "--new") {
        Config { welcomed: true, ..Config::load() }.save().map_err(|e| e.to_string())?;
    }
    let r = run(Link { orders, events, plans: Some(plans) });
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_dir_all(own);
    r
}
