//! Work in a window that stays behind the one you use, as on the Mac. Where a program doesn't take it that way, its window comes forward and yours comes back when the job is done.
use super::*;
use windows::Win32::{Graphics::Gdi::ScreenToClient, UI::Input::KeyboardAndMouse::*};

/// The window he had to bring forward, and the one that was in front.
static AWAY: std::sync::Mutex<Option<(usize, usize)>> = std::sync::Mutex::new(None);
fn away() -> std::sync::MutexGuard<'static, Option<(usize, usize)>> {
    AWAY.lock().unwrap_or_else(|e| e.into_inner())
}
/// The one you use: in front, or right behind his own card.
fn yours() -> Option<HWND> {
    unsafe {
        let h = GetForegroundWindow();
        if !h.is_invalid() && pid(h) != std::process::id() {
            return Some(h);
        }
        handles(None).into_iter().find(|&h| pid(h) != std::process::id() && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && GetWindowTextLengthW(h) > 0)
    }
}
/// Brings it forward for as long as the job takes.
pub(super) fn raise(h: HWND) -> Res<()> {
    if let Some(was) = yours().filter(|w| *w != h) {
        let first = away().map_or(was.0 as usize, |a| a.1);
        *away() = Some((h.0 as usize, first));
    }
    input::bring(h)
}
/// You want to see that window, so it stays.
pub(super) fn stay() {
    *away() = None;
}
/// The job is over. If you went somewhere else meanwhile, that is left alone.
pub(super) fn home() {
    let Some((h, was)) = away().take() else { return };
    let was = HWND(was as _);
    unsafe {
        if GetForegroundWindow().0 as usize == h && h != was.0 as usize && IsWindow(Some(was)).as_bool() && !IsIconic(was).as_bool() && !input::busy() {
            let _ = input::bring(was);
        }
    }
}
/// Some programs jump forward by themselves when a button of theirs is pressed. Then yours gets the front back, unless a menu is open there.
pub(super) struct Back(HWND, HWND);
impl Back {
    pub fn new(h: HWND) -> Back {
        Back(h, unsafe { GetForegroundWindow() })
    }
}
impl Drop for Back {
    fn drop(&mut self) {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as _, ..Default::default() };
        unsafe {
            if self.0 != self.1 && !self.1.is_invalid() && GetForegroundWindow() == self.0 && !(GetGUIThreadInfo(GetWindowThreadProcessId(self.0, None), &mut g).is_ok() && !g.hwndMenuOwner.is_invalid()) {
                let _ = SetForegroundWindow(self.1);
            }
        }
    }
}
/// Controls that Windows itself brings along take a posted click or key. Browsers and most others leave it without a word.
fn classic(h: HWND) -> bool {
    let c = class(h).to_lowercase();
    edit(h) || ["button", "listbox", "combobox", "syslistview32", "systreeview32", "systabcontrol32", "toolbarwindow32", "msctls_trackbar32", "msctls_updown32", "scintilla"].contains(&c.as_str())
}
fn edit(h: HWND) -> bool {
    let c = class(h).to_lowercase();
    c == "edit" || c.starts_with("richedit")
}
fn belongs(h: HWND, child: HWND) -> bool {
    unsafe { !child.is_invalid() && GetAncestor(child, GA_ROOT) == h && pid(child) == pid(h) && IsWindowEnabled(child).as_bool() }
}
/// What lies there in this window, whatever stands in front of it, and the place in its own measure.
fn under(h: HWND, x: i32, y: i32) -> Option<(HWND, LPARAM)> {
    let mut at = h;
    for _ in 0..32 {
        let mut p = POINT { x, y };
        unsafe {
            if !ScreenToClient(at, &mut p).as_bool() || !belongs(h, at) {
                return None;
            }
            let next = ChildWindowFromPointEx(at, p, CWP_SKIPINVISIBLE | CWP_SKIPTRANSPARENT);
            if next == at {
                return Some((at, LPARAM((p.x as i16 as u16 as isize) | ((p.y as i16 as u16 as isize) << 16))));
            }
            at = next;
        }
    }
    None
}
fn post(to: HWND, msg: u32, key: usize, data: LPARAM) -> Res<()> {
    unsafe { PostMessageW(Some(to), msg, WPARAM(key), data).map_err(err) }
}
fn back(h: HWND) -> bool {
    unsafe { GetForegroundWindow() != h }
}
pub(super) fn click(id: u64, x: i32, y: i32, how: Press) -> Res<bool> {
    let h = check(id)?;
    input::go()?;
    if back(h) && unsafe { !IsIconic(h).as_bool() } {
        if let Some((to, at)) = under(h, x, y).filter(|u| classic(u.0)) {
            let (down, up, key) = if how == Press::Right { (WM_RBUTTONDOWN, WM_RBUTTONUP, 2) } else { (WM_LBUTTONDOWN, WM_LBUTTONUP, 1) };
            post(to, down, key, at)?;
            post(to, up, 0, at)?;
            if how == Press::Twice {
                post(to, WM_LBUTTONDBLCLK, key, at)?;
                post(to, up, 0, at)?;
            }
            wait(80);
            return Ok(false);
        }
    }
    input::click(id, x, y, how)
}
/// The field of this window that has the keyboard, or its only one.
fn field(h: HWND) -> Option<HWND> {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as _, ..Default::default() };
    let on = unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(h, None), &mut g) }.is_ok().then_some(g.hwndFocus).filter(|&f| belongs(h, f) && f != h);
    if on.is_some() {
        return on.filter(|&f| edit(f));
    }
    let mut l = handles(Some(h)).into_iter().filter(|&c| belongs(h, c) && edit(c));
    l.next().filter(|_| l.next().is_none())
}
/// False: this window takes no text from behind.
pub(super) fn type_text(h: HWND, s: &str) -> Res<bool> {
    let Some(to) = field(h).filter(|_| back(h) && !s.contains(['\r', '\n'])) else { return Ok(false) };
    for c in s.encode_utf16() {
        input::go()?;
        post(to, WM_CHAR, c as _, LPARAM(1))?;
    }
    wait(80);
    Ok(true)
}
/// Only keys without Ctrl and the like: a posted Ctrl isn't held down for the program.
pub(super) fn keys(h: HWND, s: &str) -> Res<bool> {
    let (mods, v) = input::parse(s)?;
    let Some(to) = field(h).filter(|_| back(h) && mods.is_empty() && v < 176) else { return Ok(false) };
    let bits = 1 | ((unsafe { MapVirtualKeyW(v as u32, MAPVK_VK_TO_VSC) } as isize) << 16) | if matches!(v, 33..=40 | 45 | 46) { 1 << 24 } else { 0 };
    post(to, WM_KEYDOWN, v as _, LPARAM(bits))?;
    post(to, WM_KEYUP, v as _, LPARAM(bits | 0xc0000000))?;
    wait(80);
    Ok(true)
}
