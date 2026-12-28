//! The window owns all controls. Other threads only leave messages in its queue.
use crate::{
    config::{Config, Mind},
    desk::{Res, Shell},
    engine::{Event, Link, Order},
    win::{self, WinShell},
};
use std::{
    cell::Cell,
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
        System::{Com::*, LibraryLoader::*, Registry::*, Threading::*},
        UI::{
            Accessibility::{CAccPropServices, IAccPropServices, PROPID_ACC_NAME},
            Controls::{RichEdit::*, SetWindowTheme, EM_SETLIMITTEXT},
            HiDpi::*,
            Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
};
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
thread_local! {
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
    unsafe {
        if let Ok(props) =
            CoCreateInstance::<_, IAccPropServices>(&CAccPropServices, None, CLSCTX_INPROC_SERVER)
        {
            let _ = props.SetHwndPropStr(
                c,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                PROPID_ACC_NAME,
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
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CLOSE => {
            win::voice::hush();
            show(h, false)
        }
        WM_DESTROY => PostQuitMessage(0),
        WM_COMMAND => {
            if w.0 >> 16 == 0 || w.0 >> 16 == CBN_SELCHANGE as usize {
                post(h, ACTION, w.0 & 65535)
            }
        }
        WM_SIZE => post(h, LAYOUT, 0),
        WM_SETTINGCHANGE => post(h, THEME, 0),
        WM_DPICHANGED => {
            let r = &*(l.0 as *const RECT);
            let _ = SetWindowPos(
                h,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            post(h, THEME, 0)
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(l.0 as *mut MINMAXINFO);
            let d = GetDpiForWindow(h).max(96) as i32;
            mm.ptMinTrackSize = POINT {
                x: 530 * d / 96,
                y: 490 * d / 96,
            };
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            let (fg, bg, brush) = COLORS.get();
            let dc = HDC(w.0 as _);
            SetTextColor(dc, fg);
            SetBkColor(dc, bg);
            return LRESULT(brush.0 as _);
        }
        WM_ERASEBKGND => {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            FillRect(HDC(w.0 as _), &r, COLORS.get().2);
            return LRESULT(1);
        }
        TRAY => match l.0 as u32 {
            WM_LBUTTONUP => post(h, OPEN, 0),
            WM_RBUTTONUP | WM_CONTEXTMENU => {
                if let Ok(menu) = CreatePopupMenu() {
                    for (id, label) in [
                        (SHOW, w!("Open")),
                        (SETTINGS, w!("Settings")),
                        (QUIT, w!("Quit")),
                    ] {
                        let _ = AppendMenuW(menu, MF_STRING, id as _, label);
                    }
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    let _ = SetForegroundWindow(h);
                    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, None, h, None);
                    let _ = DestroyMenu(menu);
                }
            }
            _ => {}
        },
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
fn shortcut(h: HWND, s: &str) -> Res<win::Hotkey> {
    let id = h.0 as usize;
    win::hotkey(s, move || post(HWND(id as _), TOGGLE, 0))
}
struct Question {
    id: u64,
    body: String,
    serious: bool,
    since: Instant,
}
struct Panel {
    h: HWND,
    orders: Sender<Order>,
    shortcut: Option<win::Hotkey>,
    escape: Option<win::Escape>,
    font: HFONT,
    dark: bool,
    question: Option<Question>,
    answer: String,
    working: bool,
    settings: Option<settings::Editor>,
    fetching: bool,
    fetch_note: String,
    config: Config,
    step: String,
}
impl Panel {
    fn send(&self, order: Order) {
        if matches!(
            order,
            Order::Ask(_) | Order::New | Order::Stop | Order::Quit
        ) {
            win::voice::hush()
        }
        let _ = self.orders.send(order);
    }
    fn open(&self) {
        self.send(Order::Wake);
        unsafe {
            let _ = ShowWindow(self.h, SW_RESTORE);
            let _ = SetForegroundWindow(self.h);
        }
        focus(ctrl(
            self.h,
            if self.question.is_some() {
                NO
            } else if self.settings.is_some() {
                settings::LIST
            } else {
                ASK
            },
        ));
    }
    fn theme(&mut self) {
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
            self.dark = light == 0;
            let dark = self.dark as i32;
            let _ = DwmSetWindowAttribute(
                self.h,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as _,
                4,
            );
            let (fg, bg) = if self.dark {
                (COLORREF(0xf0ecea), COLORREF(0x2a2421))
            } else {
                (COLORREF(0x2d221a), COLORREF(0xfaf9f8))
            };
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
            for id in 10..80 {
                if let Ok(c) = GetDlgItem(Some(self.h), id) {
                    let _ = SetWindowTheme(
                        c,
                        if self.dark {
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
            let _ = InvalidateRect(Some(self.h), None, true);
        }
    }
    fn layout(&self) {
        let h = self.h;
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(h, &mut r);
        }
        let d = unsafe { GetDpiForWindow(h) }.max(96) as i32;
        let (w, b) = (r.right * 96 / d, r.bottom * 96 / d);
        if let Some(editor) = &self.settings {
            settings::layout(h, w, b, editor);
            return;
        }
        let asking = self.question.is_some();
        for id in [YES, NO, ASK, SEND, STOP, NEW, SETTINGS] {
            show(ctrl(h, id), false)
        }
        place(h, STEP, 20, 18, w - 248, 28);
        if !asking {
            place(h, NEW, w - 210, 10, 78, 32);
            place(h, SETTINGS, w - 124, 10, 104, 32);
        }
        place(h, ANSWER, 20, 58, w - 40, b - 138);
        if asking {
            place(h, YES, w - 224, b - 58, 98, 38);
            place(h, NO, w - 116, b - 58, 96, 38);
            place(h, STOP, 20, b - 58, 90, 38);
        } else {
            place(h, ASK, 20, b - 54, w - 150, 32);
            place(
                h,
                if self.working { STOP } else { SEND },
                w - 116,
                b - 58,
                96,
                38,
            );
            unsafe {
                let _ = EnableWindow(ctrl(h, ASK), !self.working);
            }
        }
    }
    fn draw(&self) {
        if self.settings.is_some() {
            return;
        }
        set(
            ctrl(self.h, STEP),
            if self.question.is_some() {
                "Ronin needs your answer"
            } else {
                &self.step
            },
        );
        let body = self.question.as_ref().map_or(&self.answer, |q| &q.body);
        let bytes = words::render(body, self.dark, self.question.is_some());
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
        if self
            .question
            .as_ref()
            .is_some_and(|q| q.since.elapsed() >= Duration::from_millis(600))
        {
            if let Some(q) = self.question.take() {
                self.send(Order::Reply { id: q.id, yes });
                self.step = "Working".into();
                self.layout();
                self.draw();
            }
        }
    }
    fn event(&mut self, event: Event) {
        let mut layout = true;
        match event {
            Event::Begun(_) => {
                win::voice::hush();
                self.working = true;
                self.answer.clear();
                self.step = "Working".into();
                let orders = self.orders.clone();
                self.escape = win::Escape::new(move || {
                    win::voice::hush();
                    let _ = orders.send(Order::Stop);
                })
                .ok();
            }
            Event::Step(s) => {
                self.step = s;
                layout = false
            }
            Event::Words(s) => {
                self.answer = s;
                layout = false
            }
            Event::Answer { text, by, .. } => {
                if self.config.speak {
                    win::voice::say(&text)
                }
                self.answer = text;
                self.step = by;
            }
            Event::Idle => {
                self.working = false;
                self.escape = None;
                self.question = None;
                if self.step == "Working" {
                    self.step = "Ronin".into()
                }
            }
            Event::Question {
                id,
                title,
                detail,
                serious,
            } => {
                self.leave_settings();
                self.question = Some(Question {
                    id,
                    body: format!("{title}\n\n{detail}"),
                    serious,
                    since: Instant::now(),
                });
            }
            Event::Over(id) => {
                if self.question.as_ref().is_some_and(|q| q.id == id) {
                    self.question = None
                }
            }
            Event::Fetched { text, done, .. } => {
                self.fetched(text, done);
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
        self.draw();
        if self.question.is_some() && layout {
            self.open()
        } else if !self.working
            && self.settings.is_none()
            && unsafe { GetForegroundWindow() } == self.h
        {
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
                self.answer.clear();
                self.step = "Ronin".into();
                self.draw();
            }
            SEND if !self.working => {
                let ask = text(ctrl(h, ASK));
                if !ask.trim().is_empty() {
                    set(ctrl(h, ASK), "");
                    self.send(Order::Ask(ask));
                }
            }
            _ => {}
        }
        Ok(true)
    }
}
fn forward(link: Link, h: HWND) -> (Sender<Order>, mpsc::Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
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
            if tx.send(event).is_err() {
                break;
            }
            post(HWND(id as _), WAKE, 0)
        }
    });
    (link.orders, rx)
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
        let config = Config::load();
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
            return Err("Cannot add Ronin to the tray.".into());
        }
        win::TRAY.store(h.0 as _, Ordering::Relaxed);
        if key.is_ok() {
            let _ = SetPropW(h, w!("RoninReady"), Some(HANDLE(1 as _)));
        }
        let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
        let (orders, events) = forward(link, h);
        let hidden = std::env::args().any(|a| a == "--hidden") && key.is_ok();
        let mut panel = Panel {
            h,
            orders,
            step: key.as_ref().err().cloned().unwrap_or("Ronin".into()),
            shortcut: key.ok(),
            config,
            font: HFONT::default(),
            dark: false,
            question: None,
            answer: String::new(),
            working: false,
            settings: None,
            fetching: false,
            fetch_note: String::new(),
            escape: None,
        };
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
            let ask = child(
                h,
                ASK,
                w!("EDIT"),
                "",
                WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32,
            )?;
            label(ask, "Ask Ronin");
            send(
                ask,
                windows::Win32::UI::Controls::EM_SETCUEBANNER,
                1,
                w!("Ask Ronin").as_ptr() as _,
            );
            for (id, name) in [
                (SEND, "&Send"),
                (STOP, "S&top"),
                (YES, "&Yes"),
                (NO, "&No"),
                (SETTINGS, "Se&ttings"),
                (NEW, "Ne&w"),
            ] {
                button(h, id, name)?;
            }
            ready = true;
            p.theme();
            Ok(())
        };
        if !hidden {
            init(&mut panel)?;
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
                        if let Ok(e) = events.try_recv() {
                            init(&mut panel)?;
                            panel.event(e)
                        }
                        continue;
                    }
                    OPEN | TOGGLE => {
                        init(&mut panel)?;
                        if m == TOGGLE && IsWindowVisible(h).as_bool() {
                            win::voice::hush();
                            show(h, false)
                        } else {
                            panel.open()
                        }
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
                                panel.theme()
                            } else {
                                panel.layout()
                            }
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            if m == WM_KEYDOWN || m == WM_SYSKEYDOWN {
                let key = msg.wParam.0;
                if key == 27 {
                    win::voice::hush();
                    show(h, false);
                    continue;
                }
                if let Some(q) = &panel.question {
                    if q.since.elapsed() < Duration::from_millis(600)
                        || (matches!(key, 13 | 32 | 78 | 89) && msg.lParam.0 & (1 << 30) != 0)
                    {
                        continue;
                    }
                    if key == 13 {
                        panel.reply(!q.serious && GetFocus() != ctrl(h, NO));
                        continue;
                    }
                } else if key == 13 && GetFocus() == ctrl(h, ASK) {
                    post(h, ACTION, SEND as _);
                    continue;
                }
            }
            if !IsDialogMessageW(h, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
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
            match order {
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
                    let _ = tx.send(Event::Over(1));
                    let _ = tx.send(Event::Idle);
                }
                Order::Quit => break,
                _ => {}
            }
        }
    });
    run(Link { orders, events })
}
