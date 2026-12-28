//! The clear window over the screen. Clicks go through it, it never takes the keyboard, and it lives on a thread of its own, made when it is first needed.
use super::*;
use crate::{
    glass::{paced, time, way, Canvas, BLUE, WHITE},
    numbers::places,
};
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc::{channel, Receiver, Sender},
        Mutex,
    },
};
use windows::Win32::{Graphics::Dwm::DwmFlush, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::HiDpi::GetDpiForWindow};

/// Only the panel shows his pointer. On the command line nobody watches.
pub static ON: AtomicBool = AtomicBool::new(false);
static NUMBERED: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
static LINE: Mutex<Option<Sender<(HWNDS, Sign, Sender<()>)>>> = Mutex::new(None);
/// A window's handle on its way to another thread.
#[derive(Clone, Copy)]
struct HWNDS(u64);
const NEWS: u32 = WM_APP + 1;
const USED: u32 = WM_APP + 2;
const RINGS: Duration = Duration::from_secs(8);
const NUMBERS: Duration = Duration::from_secs(180);
const REST: Duration = Duration::from_millis(1600);

pub fn numbered() -> bool {
    NUMBERED.load(SeqCst)
}
/// Esc takes the numbers away.
pub fn unnumber() {
    if numbered() {
        crate::numbers::GONE.store(true, SeqCst);
        unsafe {
            let _ = PostThreadMessageW(THREAD.load(SeqCst), USED, WPARAM(0), LPARAM(0));
        }
    }
}
pub(super) fn sign(win: u64, s: Sign) {
    if matches!(s, Sign::Go(..)) && !ON.load(SeqCst) || matches!(s, Sign::Clear) && THREAD.load(SeqCst) == 0 {
        return;
    }
    let (done, wait) = channel();
    {
        let mut line = LINE.lock().unwrap_or_else(|e| e.into_inner());
        if line.is_none() {
            let (tx, rx) = channel();
            let (ready, up) = channel();
            let went = thread::Builder::new().name("glass".into()).stack_size(512 << 10).spawn(move || live(rx, ready));
            if went.is_err() || up.recv_timeout(Duration::from_secs(2)).is_err() {
                return;
            }
            *line = Some(tx);
        }
        if line.as_ref().is_none_or(|l| l.send((HWNDS(win), s, done)).is_err()) {
            return;
        }
    }
    unsafe {
        let _ = PostThreadMessageW(THREAD.load(SeqCst), NEWS, WPARAM(0), LPARAM(0));
    }
    // The picture must never hold up the work.
    let _ = wait.recv_timeout(Duration::from_millis(600));
}
unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}
/// Your own hand is at work again: what the numbers stood on may be gone the next moment.
unsafe extern "system" fn hand(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MOUSEWHEEL) {
        let at = &*(l.0 as *const MSLLHOOKSTRUCT);
        // Ronin's own panel is where the number is typed.
        if at.flags & LLMHF_INJECTED == 0 && pid(WindowFromPoint(at.pt)) != std::process::id() {
            let _ = PostThreadMessageW(THREAD.load(SeqCst), USED, WPARAM(0), LPARAM(0));
        }
    }
    CallNextHookEx(None, code, w, l)
}
struct Sheet(HWND);
impl Sheet {
    fn new() -> Option<Sheet> {
        unsafe {
            let i = GetModuleHandleW(None).ok()?.into();
            RegisterClassW(&WNDCLASSW { hInstance: i, lpszClassName: w!("RoninGlass"), lpfnWndProc: Some(plain), ..Default::default() });
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("RoninGlass"), None, WS_POPUP, 0, 0, 1, 1, None, None, Some(i), None).ok().map(Sheet)
        }
    }
    /// The picture, with words written on it, at this place on the screen.
    fn show(&self, at: (i32, i32), c: &Canvas, words: &[(Rect, String, i32)]) {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let head = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as _, biWidth: c.w as _, biHeight: -(c.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            if let Ok(b) = CreateDIBSection(Some(dc), &head, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(dc, b.into());
                let px = std::slice::from_raw_parts_mut(bits as *mut u32, c.w * c.h);
                px.copy_from_slice(&c.px);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0xffffff));
                for (r, t, size) in words {
                    let f = CreateFontW(-size, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe UI"));
                    let was = SelectObject(dc, f.into());
                    let mut t: Vec<u16> = t.encode_utf16().collect();
                    let mut r = RECT { left: r.0, top: r.1, right: r.0 + r.2, bottom: r.1 + r.3 };
                    DrawTextW(dc, &mut t, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
                    SelectObject(dc, was);
                    let _ = DeleteObject(f.into());
                }
                let _ = GdiFlush();
                // Writing leaves its spots clear, so how solid each one was is put back.
                for (p, was) in px.iter_mut().zip(&c.px) {
                    *p = *p & 0xffffff | was & 0xff000000;
                }
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as _, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as _, ..Default::default() };
                let _ = UpdateLayeredWindow(self.0, Some(screen), Some(&POINT { x: at.0, y: at.1 }), Some(&SIZE { cx: c.w as _, cy: c.h as _ }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
                SelectObject(dc, old);
                let _ = DeleteObject(b.into());
                let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
        }
    }
    fn to(&self, (x, y): (i32, i32)) {
        unsafe {
            let _ = SetWindowPos(self.0, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_HIDE);
        }
    }
}
/// The numbers or rings that show, over which window, where that stood, and until when.
struct Up {
    win: HWND,
    at: RECT,
    until: Instant,
    _hook: Hook,
}
struct Hook(HHOOK);
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.0);
        }
    }
}
fn frame(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { (IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && GetWindowRect(h, &mut r).is_ok()).then_some(r) }
}
fn live(line: Receiver<(HWNDS, Sign, Sender<()>)>, ready: Sender<()>) {
    unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        THREAD.store(GetCurrentThreadId(), SeqCst);
        let (Some(marks), Some(arrow), Some(edge)) = (Sheet::new(), Sheet::new(), Sheet::new()) else { return };
        let _ = ready.send(());
        let up: RefCell<Option<Up>> = RefCell::new(None);
        let gone = || {
            marks.hide();
            up.replace(None);
            NUMBERED.store(false, SeqCst);
        };
        // Where the pointer stands, and since when.
        let mut hand_at: Option<((i32, i32), Instant)> = None;
        let mut shown = false;
        let mut timer = 0;
        loop {
            // Nothing shows, nothing ticks.
            let need = up.borrow().is_some() || shown;
            if need && timer == 0 {
                timer = SetTimer(None, 0, 200, None);
            } else if !need && timer != 0 {
                let _ = KillTimer(None, timer);
                timer = 0;
            }
            if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                return;
            }
            match msg.message {
                WM_TIMER if msg.hwnd.is_invalid() => {
                    let over = up.borrow().as_ref().is_some_and(|u| Instant::now() > u.until || frame(u.win) != Some(u.at));
                    if over {
                        gone()
                    }
                    if shown && hand_at.is_some_and(|h| h.1.elapsed() > REST) {
                        arrow.hide();
                        edge.hide();
                        shown = false;
                    }
                }
                USED => gone(),
                NEWS => {
                    while let Ok((win, s, done)) = line.try_recv() {
                        let h = hwnd(win.0);
                        let k = (GetDpiForWindow(h).max(96) as f32 / 96.0).max(1.0);
                        match s {
                            Sign::Clear => {
                                gone();
                                arrow.hide();
                                edge.hide();
                                shown = false;
                            }
                            Sign::Numbers(l) => {
                                gone();
                                arrow.hide();
                                edge.hide();
                                if let Some(at) = frame(h) {
                                    numbers(&marks, &l, k);
                                    if let Ok(k) = SetWindowsHookExW(WH_MOUSE_LL, Some(hand), None, 0) {
                                        up.replace(Some(Up { win: h, at, until: Instant::now() + NUMBERS, _hook: Hook(k) }));
                                        NUMBERED.store(true, SeqCst);
                                    } else {
                                        marks.hide()
                                    }
                                }
                            }
                            Sign::Rings(l) => {
                                gone();
                                if let Some(at) = frame(h) {
                                    rings(&marks, &l, k);
                                    if let Ok(k) = SetWindowsHookExW(WH_MOUSE_LL, Some(hand), None, 0) {
                                        up.replace(Some(Up { win: h, at, until: Instant::now() + RINGS, _hook: Hook(k) }));
                                    }
                                }
                            }
                            Sign::Go(r, words) => {
                                edge.hide();
                                let to = (r.0 + r.2 / 2, r.1 + r.3 / 2);
                                go(&arrow, &edge, hand_at.map(|h| h.0), to, r, &words, k);
                                hand_at = Some((to, Instant::now()));
                                shown = true;
                            }
                        }
                        let _ = done.send(());
                    }
                }
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}
/// The smallest part of the screen that holds all of these.
fn around(l: impl Iterator<Item = Rect>) -> Rect {
    let (a, b, c, d) = l.fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |m, r| (m.0.min(r.0), m.1.min(r.1), m.2.max(r.0 + r.2), m.3.max(r.1 + r.3)));
    (a, b, (c - a).clamp(1, 16_000), (d - b).clamp(1, 16_000))
}
fn whole() -> Rect {
    unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) }
}
fn numbers(on: &Sheet, l: &[Rect], k: f32) {
    let p = places(l, whole(), k);
    let all = around(p.iter().map(|r| (r.0 - 2, r.1 - 2, r.2 + 4, r.3 + 4)));
    let mut c = Canvas::new(all.2, all.3);
    let mut words = vec![];
    for (i, r) in p.iter().enumerate() {
        let r = (r.0 - all.0, r.1 - all.1, r.2, r.3);
        c.rounded(r, 4.5 * k, Some((BLUE, 1.0)), Some((WHITE, k)));
        words.push((r, (i + 1).to_string(), (11.0 * k) as i32));
    }
    on.show((all.0, all.1), &c, &words);
}
/// About as wide as these words get. A little too much only looks airy.
fn width(t: &str, k: f32) -> i32 {
    ((t.chars().count() as f32 * 7.6 + 18.0) * k) as i32
}
fn rings(on: &Sheet, l: &[(Rect, String)], k: f32) {
    let px = |n: f32| (n * k) as i32;
    let screen = whole();
    let mut parts = vec![];
    for (r, t) in l {
        let ring = (r.0 - px(7.0), r.1 - px(7.0), r.2 + px(14.0), r.3 + px(14.0));
        let (w, h) = (width(t, k), px(22.0));
        // Below it, or above when there is no room.
        let y = if ring.1 + ring.3 + h + px(6.0) < screen.1 + screen.3 { ring.1 + ring.3 + px(4.0) } else { ring.1 - h - px(4.0) };
        let x = (r.0 + r.2 / 2 - w / 2).clamp(screen.0, (screen.0 + screen.2 - w).max(screen.0));
        parts.push((ring, (x, y, w, h), t));
    }
    let all = around(parts.iter().flat_map(|p| [p.0, p.1]).map(|r| (r.0 - 4, r.1 - 4, r.2 + 8, r.3 + 8)));
    let (mut c, mut words) = (Canvas::new(all.2, all.3), vec![]);
    let here = |r: Rect| (r.0 - all.0, r.1 - all.1, r.2, r.3);
    for (ring, label, t) in parts {
        let round = (ring.3 as f32 / 2.0).min(22.0 * k);
        c.rounded(here(ring), round, None, Some((WHITE, 5.0 * k)));
        c.rounded(here(ring), round, None, Some((BLUE, 3.0 * k)));
        if !t.is_empty() {
            c.rounded(here(label), 11.0 * k, Some((BLUE, 1.0)), Some((WHITE, k)));
            words.push((here(label), t.clone(), px(12.0)));
        }
    }
    on.show((all.0, all.1), &c, &words);
}
fn go(arrow: &Sheet, edge: &Sheet, from: Option<(i32, i32)>, to: (i32, i32), r: Rect, words: &str, k: f32) {
    let px = |n: f32| (n * k) as i32;
    let tip = (px(4.0), px(4.0));
    let words = crate::text::first(words.trim(), 40).to_string();
    let label = (tip.0 + px(17.0), tip.1 + px(19.0), width(&words, k), px(20.0));
    let mut c = Canvas::new(label.0 + if words.is_empty() { px(4.0) } else { label.2 + 2 }, label.1 + label.3 + px(4.0));
    c.arrow(tip, k);
    let mut texts = vec![];
    if !words.is_empty() {
        c.rounded(label, 10.0 * k, Some((BLUE, 0.96)), Some((WHITE, k)));
        texts.push((label, words, px(11.5)));
    }
    let put = |p: (i32, i32)| (p.0 - tip.0, p.1 - tip.1);
    // The first time it just appears a little beside the thing.
    let from = from.unwrap_or((to.0 - px(90.0), to.1 + px(60.0)));
    arrow.show(put(from), &c, &texts);
    let mut glides = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut glides as *mut _ as _), Default::default());
    }
    let long = if glides.as_bool() { paced() * time(((to.0 - from.0) as f32).hypot((to.1 - from.1) as f32), r.2.min(r.3) as f32) } else { 0.0 };
    let t0 = Instant::now();
    loop {
        let t = if long > 0.0 { t0.elapsed().as_secs_f32() / long } else { 1.0 };
        arrow.to(put(way(from, to, t)));
        if t >= 1.0 {
            break;
        }
        // One picture of the screen at a time.
        if unsafe { DwmFlush() }.is_err() {
            wait(8);
        }
    }
    if r.2 > 3 && r.3 > 3 && r.2 < px(700.0) && r.3 < px(260.0) {
        let mut c = Canvas::new(r.2 + px(8.0), r.3 + px(8.0));
        c.rounded((px(1.0), px(1.0), r.2 + px(6.0), r.3 + px(6.0)), 6.0 * k, Some((BLUE, 0.10)), Some((BLUE, 2.0 * k)));
        edge.show((r.0 - px(4.0), r.1 - px(4.0)), &c, &[]);
    }
}
