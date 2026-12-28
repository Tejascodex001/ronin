//! The window owns all controls. Other threads only leave messages in its queue.
use crate::{
    config::{Config, Mind},
    desk::{Res, Shell},
    engine::{Event, Keeper, Link, Order, State},
    phone::Mirror,
    win::{self, WinShell},
};
use std::{
    cell::{Cell, RefCell},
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
                HIGHCONTRASTW, PROPID_ACC_DESCRIPTION, PROPID_ACC_NAME,
            },
            Controls::{RichEdit::*, SetWindowTheme, EM_CHARFROMPOS, EM_SETLIMITTEXT},
            HiDpi::*,
            Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
mod connect;
mod first;
mod geometry;
mod hearing;
mod menus;
mod service;
mod settings;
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
/// Only shown to the tests.
static DEMO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const AGAIN: usize = 1;
const ICON: usize = 2;
const ASK: i32 = 10;
const SEND: i32 = 11;
const STOP: i32 = 12;
const YES: i32 = 13;
const NO: i32 = 14;
const SETTINGS: i32 = 15;
const NEW: i32 = 16;
const STEP: i32 = 17;
const ANSWER: i32 = 18;
const QUIT: i32 = 19;
const SHOW: i32 = 20;
const PICKS: i32 = 21;
/// The mark on a message that carries a file's path from "Ask Ronin".
const ABOUT: usize = 0x726f_6e69;
thread_local! {
    /// Files that were handed to him, until the panel takes them.
    static GIVEN: RefCell<Vec<std::path::PathBuf>> = const { RefCell::new(vec![]) };
    /// What came while a menu, a box or a moving window had the queue.
    static LATE: RefCell<Vec<(u32, usize)>> = const { RefCell::new(vec![]) };
    static CONTRAST: Cell<bool> = const { Cell::new(false) };
    static COLORS:Cell<(COLORREF,COLORREF,HBRUSH)>=Cell::default();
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
fn ctrl(h: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(h), id).unwrap_or_default() }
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
fn button(h: HWND, id: i32, name: &str) -> Res<HWND> {
    child(h, id, w!("BUTTON"), name, WS_TABSTOP.0)
}
fn place(h: HWND, id: i32, x: i32, y: i32, w: i32, height: i32) {
    unsafe {
        let dpi = GetDpiForWindow(h) as i32;
        let px = |n: i32| n * dpi / 96;
        let _ = SetWindowPos(
            ctrl(h, id),
            None,
            px(x),
            px(y),
            px(w),
            px(height),
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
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
unsafe fn fit_window(h: HWND, r: RECT) {
    let mut x = (r.left, r.right - r.left);
    let mut y = (r.top, r.bottom - r.top);
    if let Some(work) = work_area(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST)) {
        x = geometry::fit(x.0, x.1, work.left, work.right);
        y = geometry::fit(y.0, y.1, work.top, work.bottom);
    }
    let _ = SetWindowPos(h, None, x.0, y.0, x.1, y.1, SWP_NOZORDER | SWP_NOACTIVATE);
}

// The native single-line edit keeps its caret, cue and accessibility support.
// The parent draws only the padding and border around it.
unsafe fn ask_frame(h: HWND) -> Option<RECT> {
    let edit = GetDlgItem(Some(h), ASK).ok()?;
    if !IsWindowVisible(edit).as_bool() {
        return None;
    }
    let mut r = RECT::default();
    GetWindowRect(edit, &mut r).ok()?;
    let mut p = [POINT {
        x: r.left,
        y: r.top,
    }];
    MapWindowPoints(None, Some(h), &mut p);
    let d = GetDpiForWindow(h) as i32;
    let (x, y) = (10 * d / 96, 8 * d / 96);
    Some(RECT {
        left: p[0].x - x,
        top: p[0].y - y,
        right: p[0].x + r.right - r.left + x,
        bottom: p[0].y + r.bottom - r.top + y,
    })
}
unsafe fn paint_frame(h: HWND, dc: HDC, r: RECT) {
    let (fg, bg, brush) = COLORS.get();
    let focused = GetFocus() == ctrl(h, ASK);
    let color = if CONTRAST.get() {
        if focused {
            COLORREF(GetSysColor(COLOR_HIGHLIGHT))
        } else {
            fg
        }
    } else {
        match (bg.0 == 0x2a2421, focused) {
            (true, true) => COLORREF(0xffcf80),
            (true, false) => COLORREF(0x827b76),
            (false, true) => COLORREF(0xb65c00),
            (false, false) => COLORREF(0xd3cec9),
        }
    };
    let d = GetDpiForWindow(h) as i32;
    let pen = CreatePen(PS_SOLID, if focused { 2 * d / 96 } else { d / 96 }, color);
    let old = SelectObject(dc, pen.into());
    let fill = SelectObject(dc, brush.into());
    let _ = RoundRect(
        dc,
        r.left,
        r.top,
        r.right,
        r.bottom,
        10 * d / 96,
        10 * d / 96,
    );
    SelectObject(dc, fill);
    SelectObject(dc, old);
    let _ = DeleteObject(pen.into());
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CLOSE => {
            win::voice::hush();
            show(h, false)
        }
        WM_DESTROY => PostQuitMessage(0),
        WM_COMMAND => {
            if w.0 as u16 == ASK as u16 && matches!((w.0 >> 16) as u32, EN_SETFOCUS | EN_KILLFOCUS)
            {
                if let Some(r) = ask_frame(h) {
                    let _ = InvalidateRect(Some(h), Some(&r), true);
                }
            }
            // Going through the list with the arrows picks nothing yet.
            if w.0 >> 16 == 0 || w.0 as u16 != PICKS as u16 && w.0 >> 16 == CBN_SELCHANGE as usize {
                post(h, ACTION, w.0 & 65535)
            }
        }
        WM_SIZE if w.0 != SIZE_MINIMIZED as usize => post(h, LAYOUT, 0),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => post(h, THEME, 0),
        WM_DPICHANGED => {
            fit_window(h, *(l.0 as *const RECT));
            post(h, THEME, 0)
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(l.0 as *mut MINMAXINFO);
            let d = GetDpiForWindow(h).max(96) as i32;
            mm.ptMinTrackSize = POINT {
                x: 530 * d / 96,
                y: 336 * d / 96,
            };
            if let Some(work) = work_area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) {
                mm.ptMinTrackSize.x = mm.ptMinTrackSize.x.min(work.right - work.left);
                mm.ptMinTrackSize.y = mm.ptMinTrackSize.y.min(work.bottom - work.top);
            }
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            let (fg, bg, brush) = COLORS.get();
            let dc = HDC(w.0 as _);
            SetTextColor(dc, fg);
            SetBkColor(dc, bg);
            return LRESULT(brush.0 as _);
        }
        WM_LBUTTONDOWN => {
            let point = POINT {
                x: l.0 as i16 as i32,
                y: (l.0 >> 16) as i16 as i32,
            };
            if ask_frame(h).is_some_and(|r| PtInRect(&r, point).as_bool()) {
                focus(ctrl(h, ASK));
            }
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut paint);
            if let Some(r) = ask_frame(h) {
                paint_frame(h, dc, r);
            }
            let _ = EndPaint(h, &paint);
        }
        WM_ERASEBKGND => {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            FillRect(HDC(w.0 as _), &r, COLORS.get().2);
            return LRESULT(1);
        }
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
        WAKE | ACTION | TOGGLE | OPEN | LAYOUT | THEME | MENU | hearing::KEY | hearing::HEARD => {
            LATE.with_borrow_mut(|l| {
                if !l.contains(&(m, w.0)) {
                    l.push((m, w.0))
                }
            });
            SetTimer(Some(h), AGAIN, 30, None);
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
#[test]
fn enter_only_accepts_a_focused_nonserious_yes() {
    assert_eq!(enter_reply(YES, false), Some(true));
    assert_eq!(enter_reply(NO, true), Some(false));
    for id in [YES, STOP, ANSWER, ASK] {
        assert_eq!(enter_reply(id, true), None);
    }
    for id in [STOP, ANSWER, ASK] {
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
    body: String,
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
}
impl Beside {
    fn on(&self) -> bool {
        matches!(self.state, State::Waiting | State::Working)
    }
}
/// What he says, and under it the jobs that run beside it.
fn whole(answer: &str, sides: &[Beside], steps: bool) -> String {
    let mut s = answer.trim_end().to_string();
    for b in sides {
        let t = b.text.trim();
        s += if s.is_empty() { "" } else { "\n\n" };
        s += &format!("**{}**", b.title.replace('*', ""));
        s += &match b.state {
            State::Waiting => "  waits for its turn".into(),
            State::Working if t.is_empty() || !steps => "  Working".into(),
            State::Working => format!("  {t}"),
            State::Stopped => "  stopped".into(),
            State::Failed => format!("  did not work\n\n{t}"),
            State::Done => format!("\n\n{t}"),
        };
    }
    s
}
#[test]
fn side_jobs_stand_under_the_answer() {
    let b = |state, text: &str| Beside { id: 1, title: "A*b".into(), state, text: text.into() };
    assert_eq!(whole("Hi.\n", &[], true), "Hi.");
    assert_eq!(whole("", &[b(State::Working, "")], true), "**Ab**  Working");
    assert_eq!(whole("", &[b(State::Working, "Reading")], false), "**Ab**  Working");
    assert_eq!(whole("Hi.", &[b(State::Done, "Found."), b(State::Stopped, "")], false), "Hi.\n\n**Ab**\n\nFound.\n\n**Ab**  stopped");
    assert!(b(State::Waiting, "").on() && !b(State::Failed, "").on());
}
struct Panel {
    sides: Vec<Beside>,
    h: HWND,
    orders: Sender<Order>,
    shortcut: Option<win::Hotkey>,
    escape: Option<win::Escape>,
    font: HFONT,
    dark: bool,
    dpi: u32,
    question: Option<Question>,
    answer: String,
    working: bool,
    settings: Option<settings::Editor>,
    fetching: bool,
    fetch_note: String,
    /// The brain picked on the first page, while it is still coming.
    first: Option<crate::config::Mind>,
    config: Config,
    step: String,
    plans: Option<std::sync::Arc<Keeper>>,
    phones: std::sync::Arc<Mirror>,
    ears: hearing::Hearing,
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
        let h = ctrl(self.h, ANSWER);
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
        send(ctrl(self.h, ANSWER), EM_EXGETSEL, 0, &mut r as *mut _ as _);
        Some((usize::try_from(r.cpMin).ok()?, usize::try_from(r.cpMax).ok()?))
    }
    /// Something can be stopped: his job, or one beside it.
    fn busy(&self) -> bool {
        self.working || self.sides.iter().any(Beside::on)
    }
    /// Esc twice stops him for as long as anything runs.
    fn listen(&mut self) {
        if !self.busy() {
            self.escape = None;
        } else if self.escape.is_none() {
            let orders = self.orders.clone();
            self.escape = win::Escape::new(move || {
                win::voice::hush();
                let _ = orders.send(Order::Stop);
            })
            .ok();
        }
    }
    fn beside(&mut self, id: u64, title: String, state: State, text: String) {
        let was = self.busy();
        // A job at its time that ended without a word leaves nothing behind.
        let gone = state == State::Stopped && text.is_empty();
        let new = Beside { id, title, state, text };
        let over = !new.on();
        match self.sides.iter_mut().find(|b| b.id == id) {
            Some(b) if b.state == new.state && b.text == new.text => return,
            Some(b) => *b = new,
            None => self.sides.push(new),
        }
        if gone {
            self.sides.retain(|b| b.id != id);
        }
        self.listen();
        if was != self.busy() && self.settings.is_none() {
            let lost = unsafe { GetFocus() } == ctrl(self.h, STOP);
            self.layout();
            if lost && self.question.is_none() {
                focus(ctrl(self.h, ASK));
            }
        }
        if self.settings.is_none() && self.question.is_none() {
            self.draw_body();
        }
        if over && !gone {
            let b = self.sides.iter().find(|b| b.id == id).unwrap();
            if b.state != State::Stopped {
                if self.config.speak && !self.working {
                    win::voice::say(&format!("{}. {}", b.title, b.text));
                }
                unsafe {
                    if !IsWindowVisible(self.h).as_bool() {
                        let _ = ShowWindow(self.h, SW_SHOWNOACTIVATE);
                    }
                    NotifyWinEvent(EVENT_OBJECT_LIVEREGIONCHANGED, ctrl(self.h, ANSWER), OBJID_CLIENT.0, 0);
                }
            }
        }
    }
    fn send(&self, order: Order) {
        if matches!(
            order,
            Order::Ask(_) | Order::New | Order::Stop | Order::Quit
        ) {
            win::voice::hush()
        }
        let _ = self.orders.send(order);
    }
    /// Takes the files that were handed over, and shows what the next request is about.
    fn given(&mut self) {
        let new = GIVEN.take();
        if new.is_empty() {
            return;
        }
        for p in new.into_iter().filter(|p| p.exists()) {
            if !self.about.contains(&p) && self.about.len() < 20 {
                self.about.push(p)
            }
        }
        self.cue();
    }
    fn cue(&self) {
        let s = HSTRING::from(match &self.about[..] {
            [] => "Ask Ronin".into(),
            [p] => format!("Ask about {}", crate::paths::short(p)),
            l => format!("Ask about these {}", l.len()),
        });
        send(ctrl(self.h, ASK), windows::Win32::UI::Controls::EM_SETCUEBANNER, 1, s.as_ptr() as _);
    }
    /// The request, together with the files it is about.
    fn with_files(&mut self, ask: String) -> String {
        let l = std::mem::take(&mut self.about);
        if l.is_empty() {
            return ask;
        }
        self.cue();
        let ask = if ask.trim().is_empty() { "What is this? Tell me in a few sentences.".into() } else { ask };
        format!("{ask}\n(This is about: {})", l.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("; "))
    }
    fn open(&self) {
        self.send(Order::Wake);
        unsafe {
            let _ = ShowWindow(self.h, SW_RESTORE);
            let _ = SetForegroundWindow(self.h);
        }
        focus(ctrl(
            self.h,
            if self.picks() {
                PICKS
            } else if self.question.is_some() {
                NO
            } else if self.settings.is_some() {
                settings::LIST
            } else {
                ASK
            },
        ));
    }
    fn theme(&mut self, force: bool) {
        unsafe {
            let mut light = 1u32;
            let _ = RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut light as *mut _ as _),
                Some(&mut 4),
            );
            let mut hc = HIGHCONTRASTW {
                cbSize: size_of::<HIGHCONTRASTW>() as _,
                ..Default::default()
            };
            let contrast = SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                Some(&mut hc as *mut _ as _),
                Default::default(),
            )
            .is_ok()
                && hc.dwFlags.contains(HCF_HIGHCONTRASTON);
            let dpi = GetDpiForWindow(self.h);
            let dark = !contrast && light == 0;
            let (fg, bg) = if contrast {
                (
                    COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
                    COLORREF(GetSysColor(COLOR_WINDOW)),
                )
            } else if dark {
                (COLORREF(0xf0ecea), COLORREF(0x2a2421))
            } else {
                (COLORREF(0x2d221a), COLORREF(0xfaf9f8))
            };
            if !force
                && self.dpi == dpi
                && self.dark == dark
                && CONTRAST.get() == contrast
                && COLORS.get().0 == fg
                && COLORS.get().1 == bg
            {
                return;
            }
            CONTRAST.set(contrast);
            self.dpi = dpi;
            self.dark = dark;
            let dark = self.dark as i32;
            let _ = DwmSetWindowAttribute(
                self.h,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as _,
                4,
            );
            let old = COLORS.replace((fg, bg, CreateSolidBrush(bg))).2;
            if !old.is_invalid() {
                let _ = DeleteObject(old.into());
            }
            let font = CreateFontW(
                -((GetDpiForWindow(self.h) * 16 / 96) as i32),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            for id in ASK..=settings::LAST {
                if let Ok(c) = GetDlgItem(Some(self.h), id) {
                    let _ = SetWindowTheme(
                        c,
                        if contrast {
                            PCWSTR::null()
                        } else if self.dark {
                            w!("DarkMode_Explorer")
                        } else {
                            w!("Explorer")
                        },
                        None,
                    );
                    send(c, WM_SETFONT, font.0 as _, 1);
                }
            }
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
            self.font = font;
            send(ctrl(self.h, ANSWER), EM_SETBKGNDCOLOR, 0, bg.0 as _);
            self.draw();
            self.layout();
        }
    }
    /// Whether he lets you pick from a list right now.
    fn picks(&self) -> bool {
        self.question.as_ref().is_some_and(|q| !q.options.is_empty())
    }
    fn layout(&self) {
        let h = self.h;
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(h, &mut r);
        }
        let d = unsafe { GetDpiForWindow(h) }.max(96) as i32;
        let (w, b) = (r.right * 96 / d, r.bottom * 96 / d);
        unsafe {
            let _ = InvalidateRect(Some(h), None, true);
        }
        if let Some(editor) = &self.settings {
            settings::layout(h, w, b, editor);
            return;
        }
        let asking = self.question.is_some();
        let hidden: &[i32] = if asking {
            &[ASK, SEND, NEW, SETTINGS]
        } else if self.busy() {
            &[YES, NO]
        } else {
            &[YES, NO, STOP]
        };
        for &id in hidden {
            show(ctrl(h, id), false);
        }
        let list = asking && self.picks();
        if !list {
            show(ctrl(h, PICKS), false);
        }
        place(h, STEP, 20, 18, w - 248, 28);
        if !asking {
            place(h, NEW, w - 210, 10, 78, 32);
            place(h, SETTINGS, w - 124, 10, 104, 32);
        }
        // A list needs its room more than the question over it.
        let top = if !list { b - 138 } else if self.question.as_ref().is_some_and(|q| q.body.trim().contains('\n')) { (b - 138) / 3 } else { 34 };
        place(h, ANSWER, 20, 58, w - 40, top);
        if list {
            place(h, PICKS, 20, 66 + top, w - 40, b - 146 - top);
        }
        if asking {
            set(ctrl(h, YES), if list { "&Choose" } else { "&Yes" });
            let own = self.question.as_ref().is_some_and(Question::own);
            set(ctrl(h, NO), if own { "&Later" } else if list { "&None" } else { "&No" });
            place(h, YES, w - 224, b - 58, 98, 38);
            place(h, NO, w - 116, b - 58, 96, 38);
            if own && !self.busy() {
                show(ctrl(h, STOP), false);
            } else {
                place(h, STOP, 20, b - 58, 90, 38);
            }
        } else {
            // While he works you can still tell him more, or ask for something else.
            let stop = if self.busy() { 108 } else { 0 };
            place(h, ASK, 30, b - 50, w - 170 - stop, 22);
            if stop > 0 {
                place(h, STOP, w - 224, b - 58, 96, 38);
            }
            place(h, SEND, w - 116, b - 58, 96, 38);
        }
    }
    fn draw(&self) {
        if self.settings.is_some() {
            return;
        }
        self.draw_step();
        self.draw_body();
    }
    fn draw_step(&self) {
        let s = if self.question.is_some() {
            if self.question.as_ref().is_some_and(Question::own) { "A brain for Ronin" } else { "Ronin needs your answer" }
        } else if self.working && !self.config.steps {
            "Working"
        } else {
            &self.step
        };
        // While the microphone stays on, you can always see that it does.
        let on = if self.ears.live { "  ·  listening" } else { "" };
        set(ctrl(self.h, STEP), &format!("{s}{on}"));
    }
    fn draw_body(&self) {
        let body = &self.question.as_ref().map_or_else(|| whole(&self.answer, &self.sides, self.config.steps), |q| q.body.clone());
        let (fg, _, _) = COLORS.get();
        let link = if CONTRAST.get() { unsafe { GetSysColor(COLOR_HOTLIGHT) } } else if self.dark { 0xffcf80 } else { 0xb65c00 };
        let things = words::Things { names: &self.things, there: &on_disk };
        let (bytes, spots) = words::render(body, fg.0, link, self.question.is_some(), &things);
        self.spots.replace(spots);
        let params = SETTEXTEX {
            flags: 0,
            codepage: 0,
        };
        let h = ctrl(self.h, ANSWER);
        send(
            h,
            EM_SETTEXTEX,
            &params as *const _ as _,
            bytes.as_ptr() as _,
        );
    }
    fn reply(&mut self, yes: bool) {
        let n = if !yes { 0 } else if self.picks() { (send(ctrl(self.h, PICKS), LB_GETCURSEL, 0, 0) + 1).max(0) as usize } else { 1 };
        if yes && n == 0 {
            return focus(ctrl(self.h, PICKS));
        }
        self.pick(n)
    }
    /// Fills the list to pick from.
    fn offer(&self, options: &[(String, String)]) {
        let list = ctrl(self.h, PICKS);
        send(list, LB_RESETCONTENT, 0, 0);
        for (i, (t, note)) in options.iter().enumerate() {
            let line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            let s = HSTRING::from(format!("{}   {}{}{}", i + 1, line(t), if note.trim().is_empty() { "" } else { "  ·  " }, line(note)));
            send(list, LB_ADDSTRING, 0, s.as_ptr() as _);
        }
        send(list, LB_SETCURSEL, 0, 0);
    }
    /// 0 is No or none of them, 1 is Yes or the first.
    fn pick(&mut self, n: usize) {
        if self
            .question
            .as_ref()
            .is_some_and(|q| q.since.elapsed() >= Duration::from_millis(600))
        {
            if let Some(q) = self.question.take() {
                if q.own() {
                    self.step = "Ronin".into();
                    self.layout();
                    if let Err(e) = self.picked(q.id, n) {
                        self.step = e;
                    }
                    self.draw();
                    if self.settings.is_none() {
                        self.open();
                    }
                    return;
                }
                self.send(if q.options.is_empty() { Order::Reply { id: q.id, yes: n > 0 } } else { Order::Pick { id: q.id, n } });
                self.step = if self.working { "Working" } else { "Ronin" }.into();
                self.layout();
                self.draw();
                focus(ctrl(self.h, ASK));
            }
        }
    }
    fn event(&mut self, event: Event) {
        let mut layout = true;
        let mut body_changed = true;
        let mut announce = false;
        let mut step_changed = true;
        match event {
            Event::Begun(_) => {
                win::voice::hush();
                self.working = true;
                self.answer.clear();
                self.step = self.ears.words.take().map_or("Working".into(), |w| format!("“{}”", crate::text::first(&w, 70)));
                self.sides.retain(Beside::on);
                self.listen();
            }
            Event::Side { id, title, state, text } => {
                self.beside(id, title, state, text);
                return;
            }
            Event::Thing(p) => {
                let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
                self.things.retain(|t| !t.0.eq_ignore_ascii_case(&n));
                self.things.insert(0, (n, p));
                self.things.truncate(60);
                return;
            }
            Event::Changed => {
                // Open settings show what you are changing there right now.
                if self.settings.is_none() {
                    self.config = Config::load();
                }
                return;
            }
            Event::Near(l) => {
                self.offered(l);
                return;
            }
            Event::Step(s) => {
                if self.step == s {
                    return;
                }
                self.step = s;
                if self.settings.is_none() && self.question.is_none() {
                    self.draw_step();
                }
                return;
            }
            Event::Words(s) => {
                if self.answer == s {
                    return;
                }
                self.answer = s;
                if self.settings.is_none() && self.question.is_none() {
                    self.draw_body();
                }
                return;
            }
            Event::Answer { text, by, .. } => {
                if self.config.speak {
                    win::voice::say(&text)
                }
                body_changed = self.answer != text;
                self.answer = text;
                self.step = by;
                layout = false;
                announce = true;
                if self.lacks(&self.answer.clone()) {
                    self.answer.clear();
                    layout = true;
                    step_changed = true;
                }
            }
            Event::Idle => {
                // A question that is still open belongs to a job beside this one.
                body_changed = false;
                layout = self.working && self.question.as_ref().is_none_or(Question::own);
                self.working = false;
                self.listen();
                step_changed = self.step == "Working";
                if self.step == "Working" {
                    self.step = "Ronin".into()
                }
            }
            e @ (Event::Question { .. } | Event::Choice { .. }) => {
                let (id, title, detail, serious, options) = match e {
                    Event::Question { id, title, detail, serious } => (id, title, detail, serious, vec![]),
                    Event::Choice { id, title, detail, options } => (id, title, detail, false, options),
                    _ => return,
                };
                self.leave_settings();
                self.offer(&options);
                if self.config.speak {
                    win::voice::say(&[vec![title.clone()], options.iter().take(6).map(|o| o.0.clone()).collect()].concat().join(". "))
                }
                accessible(
                    ctrl(self.h, NO),
                    PROPID_ACC_DESCRIPTION,
                    &format!("{title} Review the Answer field for details."),
                );
                self.question = Some(Question {
                    id,
                    body: if detail.trim().is_empty() { title } else { format!("{title}\n\n{detail}") },
                    serious,
                    options,
                    since: Instant::now(),
                });
            }
            Event::Over(id) => {
                if self.question.as_ref().is_some_and(|q| q.id == id) {
                    self.question = None
                } else {
                    return;
                }
            }
            Event::Fetched { text, done, ok } => {
                self.fetched(text, done);
                if done && ok {
                    if let Err(e) = self.arrived() {
                        set(ctrl(self.h, settings::NOTE), &e)
                    }
                }
                return;
            }
            Event::Tried { brain, text, .. } => {
                if self.settings.is_some() {
                    set(ctrl(self.h, settings::NOTE), &format!("{brain}  {text}"));
                    return;
                }
                self.step = brain;
                self.answer = text;
            }
        }
        if layout {
            self.layout()
        }
        if self.settings.is_none() {
            if step_changed {
                self.draw_step();
            }
            if body_changed {
                self.draw_body();
            }
            if announce {
                unsafe {
                    NotifyWinEvent(
                        EVENT_OBJECT_LIVEREGIONCHANGED,
                        ctrl(self.h, ANSWER),
                        OBJID_CLIENT.0,
                        0,
                    );
                }
            }
        }
        if self.question.is_some() && layout {
            self.open()
        } else if self.question.is_none() && self.settings.is_none() && unsafe { GetForegroundWindow() } == self.h {
            focus(ctrl(self.h, ASK))
        }
    }
    fn action(&mut self, id: i32) -> Res<bool> {
        let h = self.h;
        match id {
            QUIT => {
                self.send(Order::Quit);
                return Ok(false);
            }
            SHOW => self.open(),
            STOP => self.send(Order::Stop),
            YES | NO => self.reply(id == YES),
            _ if self.question.is_some() => self.open(),
            SETTINGS => {
                self.edit()?;
                self.open()
            }
            _ if self.settings.is_some() => self.change(id)?,
            NEW if !self.working => {
                self.send(Order::New);
                self.phones.clear();
                self.answer.clear();
                self.things.clear();
                self.about.clear();
                self.cue();
                self.sides.retain(Beside::on);
                self.step = "Ronin".into();
                self.draw();
            }
            SEND => {
                let ask = text(ctrl(h, ASK));
                if let Some(on) = crate::said::live(&ask) {
                    set(ctrl(h, ASK), "");
                    self.live(on);
                } else if let Some(k) = crate::links::known::asked(&ask).filter(|k| !crate::links::items().iter().any(|i| i.kind == k.id)) {
                    set(ctrl(h, ASK), "");
                    self.service(Some(k));
                } else if !ask.trim().is_empty() || !self.about.is_empty() {
                    let ask = self.with_files(ask);
                    set(ctrl(h, ASK), "");
                    self.send(Order::Ask(ask));
                }
            }
            _ => {}
        }
        Ok(true)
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
        let mutex = CreateMutexW(None, false, w!("Local\\RoninPanel"))
            .map_err(|_| "Cannot start Ronin.")?;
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
        let instance = GetModuleHandleW(None)
            .map_err(|_| "Cannot load Ronin.")?
            .into();
        let icon = LoadIconW(Some(instance), PCWSTR(1 as _))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .map_err(|_| "Cannot load the icon.")?;
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpszClassName: CLASS,
            lpfnWndProc: Some(proc),
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        });
        let d = GetDpiForSystem() as i32;
        let h = CreateWindowExW(
            Default::default(),
            CLASS,
            w!("Ronin"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            630 * d / 96,
            530 * d / 96,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|_| "Cannot open the panel.")?;
        let mut initial = RECT::default();
        if GetWindowRect(h, &mut initial).is_ok() {
            fit_window(h, initial);
        }
        let mut config = Config::load();
        config.phone |= DEMO.load(Ordering::Relaxed);
        let key = shortcut(h, &config.hotkey);
        let mut tray = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as _,
            hWnd: h,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            hIcon: icon,
            uCallbackMessage: TRAY,
            ..Default::default()
        };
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
        let hidden = std::env::args().any(|a| a == "--hidden") && key.is_ok();
        let mut panel = Panel {
            sides: vec![],
            h,
            orders,
            step: key.as_ref().err().cloned().unwrap_or("Ronin".into()),
            shortcut: key.ok(),
            config,
            font: HFONT::default(),
            dark: false,
            dpi: 0,
            question: None,
            answer: String::new(),
            working: false,
            settings: None,
            fetching: false,
            fetch_note: String::new(),
            first: None,
            escape: None,
            plans,
            phones,
            ears: hearing::Hearing::new(h),
            about: vec![],
            things: vec![],
            spots: Default::default(),
        };
        panel.phone();
        let mut ready = false;
        let mut init = |p: &mut Panel| -> Res<()> {
            if ready {
                return Ok(());
            }
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            LoadLibraryW(w!("Msftedit.dll")).map_err(|_| "Cannot load RichEdit.")?;
            child(h, STEP, w!("STATIC"), "Ronin", 0)?;
            child(
                h,
                ANSWER,
                w!("RICHEDIT50W"),
                "",
                WS_TABSTOP.0 | WS_VSCROLL.0 | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32,
            )?;
            label(ctrl(h, ANSWER), "Answer");
            send(ctrl(h, ANSWER), EM_SETLIMITTEXT, 0x7ffffffe, 0);
            let ask = child(h, ASK, w!("EDIT"), "", WS_TABSTOP.0 | ES_AUTOHSCROLL as u32)?;
            label(ask, "Ask Ronin");
            label(child(h, PICKS, w!("LISTBOX"), "", WS_TABSTOP.0 | WS_VSCROLL.0 | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32)?, "List");
            send(
                ask,
                windows::Win32::UI::Controls::EM_SETCUEBANNER,
                1,
                w!("Ask Ronin").as_ptr() as _,
            );
            for (id, name) in [
                (SEND, "&Send"),
                (STOP, "Sto&p"),
                (YES, "&Yes"),
                (NO, "&No"),
                (SETTINGS, "Se&ttings"),
                (NEW, "Ne&w"),
            ] {
                button(h, id, name)?;
            }
            ready = true;
            p.theme(true);
            Ok(())
        };
        DragAcceptFiles(h, true);
        if win::menu::on() {
            // He may have been moved to another folder since.
            let _ = win::menu::set(true);
        }
        GIVEN.with_borrow_mut(|l| l.extend(std::env::args_os().skip(1).skip_while(|a| a != "--about").skip(1).map(std::path::PathBuf::from)));
        if !hidden {
            init(&mut panel)?;
            panel.given();
            panel.greet();
            panel.open()
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let m = msg.message;
            if m == taskbar {
                let _ = Shell_NotifyIconW(NIM_ADD, &tray);
                continue;
            }
            if msg.hwnd == h {
                match m {
                    WAKE => {
                        // All there are: some of their knocks may have gone unheard.
                        while let Ok(e) = events.try_recv() {
                            init(&mut panel)?;
                            panel.event(e)
                        }
                        continue;
                    }
                    WM_TIMER if msg.wParam.0 == ICON => {
                        // It may be there although the answer came too late.
                        if Shell_NotifyIconW(NIM_MODIFY, &tray).as_bool() || Shell_NotifyIconW(NIM_ADD, &tray).as_bool() {
                            let _ = KillTimer(Some(h), ICON);
                        }
                        continue;
                    }
                    WM_TIMER if msg.wParam.0 == AGAIN => {
                        let _ = KillTimer(Some(h), AGAIN);
                        for (m, w) in LATE.take() {
                            post(h, m, w)
                        }
                        continue;
                    }
                    OPEN | TOGGLE => {
                        init(&mut panel)?;
                        if m == TOGGLE && IsWindowVisible(h).as_bool() {
                            win::voice::hush();
                            show(h, false)
                        } else {
                            panel.given();
                            panel.greet();
                            panel.open()
                        }
                        continue;
                    }
                    hearing::KEY => {
                        let k = [win::Key::Down, win::Key::Tap, win::Key::Held, win::Key::Up][msg.wParam.0.min(3)];
                        if k == win::Key::Held {
                            init(&mut panel)?;
                        }
                        panel.key(k);
                        continue;
                    }
                    hearing::HEARD => {
                        init(&mut panel)?;
                        panel.heard();
                        continue;
                    }
                    MENU => {
                        init(&mut panel)?;
                        panel.icon_menu();
                        continue;
                    }
                    ACTION => {
                        init(&mut panel)?;
                        match panel.action(msg.wParam.0 as i32) {
                            Ok(false) => break,
                            Ok(true) => {}
                            Err(e) => {
                                if panel.settings.is_some() {
                                    set(ctrl(h, settings::NOTE), &e)
                                } else {
                                    panel.step = e;
                                    panel.draw()
                                }
                            }
                        }
                        continue;
                    }
                    THEME | LAYOUT => {
                        if GetDlgItem(Some(h), ASK).is_ok() {
                            if m == THEME {
                                panel.theme(false)
                            } else {
                                panel.layout()
                            }
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            if service::owns(msg.hwnd) {
                if !service::key(&msg) {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                continue;
            }
            if connect::owns(msg.hwnd) {
                if m == WM_KEYDOWN && msg.wParam.0 == 27 {
                    connect::close();
                } else {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                continue;
            }
            if m == WM_KEYDOWN || m == WM_SYSKEYDOWN {
                let key = msg.wParam.0;
                let focused = GetFocus();
                let id = GetDlgCtrlID(focused);
                if matches!(key, 13 | 27)
                    && panel.settings.is_some()
                    && matches!(id, settings::LIST | settings::PRESET | settings::KIND)
                    && send(focused, CB_GETDROPPEDSTATE, 0, 0) != 0
                {
                    DispatchMessageW(&msg);
                    continue;
                }
                if key == 27 {
                    win::voice::hush();
                    if panel.settings.is_some() {
                        panel.leave_settings();
                    } else {
                        show(h, false);
                    }
                    continue;
                }
                if let Some(q) = &panel.question {
                    if q.since.elapsed() < Duration::from_millis(600)
                        || (matches!(key, 13 | 32 | 78 | 89) && msg.lParam.0 & (1 << 30) != 0)
                    {
                        continue;
                    }
                    if key == 13 && panel.picks() && matches!(id, PICKS | YES | NO) {
                        panel.reply(id != NO);
                        continue;
                    }
                    if key == 13 {
                        // Enter on Stop or on the text must never authorize a step.
                        // Serious Yes still requires an explicit click or Space.
                        if id == STOP {
                            panel.send(Order::Stop);
                        } else if let Some(yes) = enter_reply(id, q.serious) {
                            panel.reply(yes);
                        }
                        continue;
                    }
                } else if key == 13 && id == ANSWER {
                    if let Some(goal) = panel.marked().and_then(|m| panel.spot(m.0)) {
                        follow(goal)
                    }
                    continue;
                } else if key == 13
                    && (id == ASK
                        || matches!(id, SEND | NEW | SETTINGS | STOP)
                        || settings::is_button(id))
                {
                    post(h, ACTION, if id == ASK { SEND } else { id } as _);
                    continue;
                }
            }
            if !IsDialogMessageW(h, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if m == WM_LBUTTONUP && !msg.hwnd.is_invalid() && msg.hwnd == ctrl(h, PICKS) && panel.picks() {
                // One click on a line is enough. The other half says whether it was below the last one.
                let at = send(msg.hwnd, LB_ITEMFROMPOINT, 0, msg.lParam.0);
                if at >> 16 == 0 {
                    panel.pick(at as usize + 1)
                }
            }
            if !msg.hwnd.is_invalid() && msg.hwnd == ctrl(h, ANSWER) {
                panel.mouse(m, msg.lParam)
            }
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &tray);
        let _ = DestroyWindow(h);
        let _ = DeleteObject(panel.font.into());
        let _ = DeleteObject(COLORS.get().2.into());
        let _ = CloseHandle(mutex);
        if ready {
            CoUninitialize()
        }
        Ok(())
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
                    let _ = tx.send(Event::Thing(f));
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
                Order::Reply { yes, .. } => {
                    let _ = tx.send(Event::Answer {
                        text: if yes { "Yes" } else { "No" }.into(),
                        by: "Ronin".into(),
                        ok: true,
                    });
                    let _ = tx.send(Event::Idle);
                }
                Order::Try(brain) => {
                    let _ = tx.send(Event::Tried {
                        brain,
                        text: "Demo only".into(),
                        ok: true,
                    });
                }
                Order::Stop => {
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
    let r = run(Link { orders, events, plans: Some(plans) });
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("ronin-demo-{}", std::process::id())));
    r
}
