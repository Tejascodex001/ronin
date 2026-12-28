use super::*;
use std::{
    cell::RefCell,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
};
use windows::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::*};

static LAST: AtomicU32 = AtomicU32::new(0);
thread_local! {static HEED:RefCell<crate::wire::Stop>=RefCell::default();}
/// From now on this thread sends nothing more once `stop` is set.
pub(super) fn heed(stop: &crate::wire::Stop) {
    HEED.with_borrow_mut(|h| *h = stop.clone())
}
pub(super) fn go() -> Res<()> {
    if HEED.with_borrow(|h| h.load(Ordering::SeqCst)) {
        return Err("Stopped.".into());
    }
    Ok(())
}
fn last_input() -> u32 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as _,
        ..Default::default()
    };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
    }
    info.dwTime
}
pub(super) fn busy() -> bool {
    let t = last_input();
    t != LAST.load(Ordering::Relaxed) && unsafe { GetTickCount() }.wrapping_sub(t) < 650
}
pub(super) fn foreground(h: HWND) -> Res<()> {
    if unsafe { GetForegroundWindow() } != h {
        return Err("Another window is in front. Stopped.".into());
    }
    Ok(())
}
pub(super) fn bring(h: HWND) -> Res<()> {
    go()?;
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        if foreground(h).is_err() {
            let _ = SetForegroundWindow(h);
        }
        for i in 0..30 {
            if foreground(h).is_ok() && !IsIconic(h).as_bool() {
                return Ok(());
            }
            // Windows lets a program change the front window only after input of its own.
            // Key 0xE8 has no meaning anywhere. Never while you type.
            if i % 8 == 4 && !busy() {
                let _ = send(None, &[key(0xE8, 0, Default::default()), key(0xE8, 0, KEYEVENTF_KEYUP)]);
                let _ = SetForegroundWindow(h);
            }
            wait(20)
        }
    }
    Err("Bring that window to the front first.".into())
}
fn send(h: Option<HWND>, events: &[INPUT]) -> Res<()> {
    // Without a window it is the button that must come up again, stopped or not.
    if let Some(h) = h {
        go()?;
        foreground(h)?
    }
    let n = unsafe { SendInput(events, size_of::<INPUT>() as _) };
    LAST.store(last_input(), Ordering::Relaxed);
    if n != events.len() as u32 {
        return Err("Windows blocked the input.".into());
    }
    Ok(())
}
fn key(v: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(v),
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
pub(super) fn type_text(h: HWND, text: &str) -> Res<()> {
    foreground(h)?;
    let mut events = Vec::with_capacity(68);
    for c in text.chars() {
        for &mut u in c.encode_utf16(&mut [0; 2]) {
            events.push(key(0, u, KEYEVENTF_UNICODE));
            events.push(key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        if events.len() >= 64 {
            send(Some(h), &events)?;
            events.clear();
            wait(5)
        }
    }
    if !events.is_empty() {
        send(Some(h), &events)?
    }
    Ok(())
}
pub(super) fn parse(s: &str) -> Res<(Vec<u16>, u16)> {
    let mut parts = s.split('+').map(|s| s.trim().to_ascii_lowercase());
    let k = parts.next_back().unwrap_or_default();
    let mut mods = vec![];
    for p in parts {
        mods.push(match p.as_str() {
            "ctrl" | "control" => 17,
            "shift" => 16,
            "alt" => 18,
            "win" => 91,
            _ => return Err("Unknown modifier.".into()),
        })
    }
    let code = match k.as_str() {
        "backspace" => 8,
        "tab" => 9,
        "enter" | "return" => 13,
        "esc" | "escape" => 27,
        "space" => 32,
        "pageup" => 33,
        "pagedown" => 34,
        "end" => 35,
        "home" => 36,
        "left" => 37,
        "up" => 38,
        "right" => 39,
        "down" => 40,
        "insert" => 45,
        "delete" | "del" => 46,
        "next" => 176,
        "previous" => 177,
        "stop" => 178,
        "playpause" => 179,
        ";" => 186,
        "=" | "plus" => 187,
        "," => 188,
        "-" => 189,
        "." => 190,
        "/" => 191,
        _ if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
            k.as_bytes()[0].to_ascii_uppercase() as u16
        }
        _ => k
            .strip_prefix('f')
            .and_then(|n| n.parse::<u16>().ok())
            .filter(|v| (1..=24).contains(v))
            .map(|v| 111 + v)
            .ok_or("Unknown key.")?,
    };
    Ok((mods, code))
}
pub(super) fn keys(h: Option<HWND>, s: &str) -> Res<()> {
    let (mut keys, k) = parse(s)?;
    keys.push(k);
    if let Some(h) = h {
        foreground(h)?
    }
    // Without this mark an arrow counts as one of the number pad, and Shift with it is lost while Num Lock is on.
    let far = |v: u16| if matches!(v, 33..=40 | 45 | 46 | 91) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    let events: Vec<_> = keys
        .iter()
        .map(|&v| key(v, 0, far(v)))
        .chain(keys.iter().rev().map(|&v| key(v, 0, far(v) | KEYEVENTF_KEYUP)))
        .collect();
    send(h, &events)
}
fn mouse(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
fn point(h: HWND, x: i32, y: i32) -> Res<()> {
    go()?;
    foreground(h)?;
    unsafe {
        let hit = WindowFromPoint(POINT { x, y });
        if hit.0.is_null()
            || GetAncestor(hit, GA_ROOTOWNER) != GetAncestor(h, GA_ROOTOWNER)
            || GetAncestor(hit, GA_ROOT) != h && GetAncestor(hit, GA_ROOTOWNER) != h
        {
            return Err("Another window covers that spot.".into());
        }
        SetCursorPos(x, y).map_err(err)?;
        let mut p = POINT::default();
        GetCursorPos(&mut p).map_err(err)?;
        if p.x != x || p.y != y || WindowFromPoint(p) != hit {
            return Err("That spot moved.".into());
        }
    }
    Ok(())
}
/// Ronin's own card and icon lie over everything. They step aside while he clicks what is under them.
struct Aside(Vec<HWND>);
impl Aside {
    fn over(l: &[(i32, i32)]) -> Aside {
        unsafe {
            if !l.iter().any(|&(x, y)| pid(WindowFromPoint(POINT { x, y })) == std::process::id()) {
                return Aside(vec![]);
            }
            let l: Vec<HWND> = super::MINE.iter().map(|h| hwnd(h.load(std::sync::atomic::Ordering::Relaxed))).filter(|h| IsWindowVisible(*h).as_bool()).collect();
            for h in &l {
                let _ = ShowWindow(*h, SW_HIDE);
            }
            wait(15);
            Aside(l)
        }
    }
}
impl Drop for Aside {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            // What was clicked gets the click first.
            wait(40);
        }
        for h in self.0.iter().rev() {
            unsafe {
                let _ = ShowWindow(*h, SW_SHOWNOACTIVATE);
            }
        }
    }
}
/// Turns the wheel over a window that need not be in front. The pointer goes back to where you left it.
pub(super) fn wheel(h: HWND, r: RECT, first: Option<(i32, i32)>, delta: i32, flat: bool, times: u32) -> Res<()> {
    go()?;
    let over = |x: i32, y: i32| unsafe {
        let hit = WindowFromPoint(POINT { x, y });
        !hit.0.is_null() && (GetAncestor(hit, GA_ROOT) == h || GetAncestor(hit, GA_ROOTOWNER) == h)
    };
    let mut was = POINT::default();
    unsafe { GetCursorPos(&mut was) }.map_err(err)?;
    let (w, t) = (r.right - r.left, r.bottom - r.top);
    // Ronin's own panel may lie over the middle.
    let spots = [(50, 55), (50, 80), (25, 55), (75, 55), (25, 80), (75, 80), (50, 30)].map(|(a, b)| (r.left + w * a / 100, r.top + t * b / 100));
    let (x, y) = first.into_iter().chain(spots).find(|&(x, y)| over(x, y)).ok_or("Another window covers that one.")?;
    let moved = (x, y) != (was.x, was.y);
    if moved {
        unsafe { SetCursorPos(x, y) }.map_err(err)?;
    }
    let mut turn = mouse(if flat { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL });
    turn.Anonymous.mi.mouseData = delta as u32;
    let done = (0..times).try_for_each(|i| {
        if i > 0 {
            wait(8)
        }
        go()?;
        if !over(x, y) {
            return Err("Another window came over that one.".to_string());
        }
        send(None, &[turn])
    });
    if moved {
        // Windows hands the wheel to what is under the pointer when it gets to it.
        wait(40);
        let mut now = POINT::default();
        unsafe {
            if GetCursorPos(&mut now).is_ok() && (now.x, now.y) == (x, y) {
                let _ = SetCursorPos(was.x, was.y);
            }
        }
    }
    done
}
pub(super) fn click(id: u64, x: i32, y: i32, how: Press) -> Res<bool> {
    let h = check(id)?;
    let raised = foreground(h).is_err();
    let _aside = Aside::over(&[(x, y)]);
    super::behind::raise(h)?;
    let (down, up) = if how == Press::Right {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    for _ in 0..if how == Press::Twice { 2 } else { 1 } {
        point(h, x, y)?;
        send(Some(h), &[mouse(down), mouse(up)])?
    }
    Ok(raised)
}
pub(super) fn drag(h: HWND, (x, y): (i32, i32), (a, b): (i32, i32)) -> Res<()> {
    let _aside = Aside::over(&[(x, y), (a, b)]);
    bring(h)?;
    point(h, x, y)?;
    send(Some(h), &[mouse(MOUSEEVENTF_LEFTDOWN)])?;
    let moved = (1..=20).try_for_each(|n| {
        wait(10);
        point(h, x + (a - x) * n / 20, y + (b - y) * n / 20)
    });
    let up = send(None, &[mouse(MOUSEEVENTF_LEFTUP)]);
    moved.and(up)
}

pub struct Hotkey(u32, Option<thread::JoinHandle<()>>);
impl Drop for Hotkey {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.1.take() {
            if t.thread().id() != thread::current().id() {
                let _ = t.join();
            }
        }
    }
}
fn listen(
    start: impl FnOnce() -> Res<()> + Send + 'static,
    mut on: impl FnMut() + Send + 'static,
) -> Res<Hotkey> {
    let (tx, rx) = mpsc::channel();
    let t = thread::spawn(move || unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let result = start();
        let ok = result.is_ok();
        let _ = tx.send(result.map(|_| GetCurrentThreadId()));
        if !ok {
            return;
        }
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_HOTKEY {
                on()
            }
        }
    });
    Ok(Hotkey(
        rx.recv().map_err(|_| "Cannot watch the keyboard.")??,
        Some(t),
    ))
}
/// What happened to the shortcut. A short press is a `Tap`, a long one `Held` and then `Up`. `Down` comes when it may become a long one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Down,
    Tap,
    Held,
    Up,
}
pub fn hotkey(s: &str, mut on: impl FnMut(Key) + Send + 'static) -> Res<Hotkey> {
    let (mods, k) = parse(s)?;
    let flags = mods.into_iter().fold(MOD_NOREPEAT, |m, v| {
        m | match v {
            17 => MOD_CONTROL,
            18 => MOD_ALT,
            16 => MOD_SHIFT,
            _ => MOD_WIN,
        }
    });
    listen(
        move || unsafe {
            RegisterHotKey(None, 1, flags, k as _)
                .map_err(|_| "That shortcut is taken. Choose another.".into())
        },
        move || {
            let (start, mut down, mut held) = (Instant::now(), false, false);
            while unsafe { GetAsyncKeyState(k as _) } < 0 && start.elapsed().as_secs() < 300 {
                if !down && start.elapsed().as_millis() > 120 {
                    down = true;
                    on(Key::Down)
                }
                if !held && start.elapsed().as_millis() > 350 {
                    held = true;
                    on(Key::Held)
                }
                wait(12)
            }
            on(if held { Key::Up } else { Key::Tap })
        },
    )
}

#[derive(Default)]
struct Taps {
    down: bool,
    first: Option<Instant>,
}
thread_local! {static TAPS:RefCell<Taps>=RefCell::default();}
unsafe extern "system" fn escape_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if k.vkCode == 27 && !k.flags.contains(LLKHF_INJECTED) {
            TAPS.with_borrow_mut(|t| {
                let down = !k.flags.contains(LLKHF_UP);
                if down && !t.down {
                    if t.first
                        .take()
                        .is_some_and(|a| a.elapsed() <= Duration::from_millis(600))
                    {
                        let _ = PostThreadMessageW(
                            GetCurrentThreadId(),
                            WM_HOTKEY,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    } else {
                        t.first = Some(Instant::now())
                    }
                }
                t.down = down;
            })
        }
    }
    CallNextHookEx(None, code, w, l)
}
pub struct Escape {
    _watch: Hotkey,
}
impl Escape {
    /// Keep this guard only between Begun and Idle. The thread owns the hook.
    pub fn new(on: impl FnMut() + Send + 'static) -> Res<Self> {
        let watch = listen(
            || unsafe {
                TAPS.with_borrow_mut(|t| t.down = GetAsyncKeyState(27) < 0);
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(escape_hook), None, 0)
                    .map(|_| ())
                    .map_err(err)
            },
            on,
        )?;
        Ok(Self { _watch: watch })
    }
}
