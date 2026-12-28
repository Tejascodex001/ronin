//! The small round icon. Click it to open him, drag it anywhere, right-click for the menu.
use super::*;
use super::kit::{contrast, float};
use crate::art::Look;
use crate::glass::Canvas;

/// It was dropped somewhere else.
pub(super) const MOVED: u32 = WM_APP + 16;
/// How big it is, and how much room its shadow takes around it.
pub(super) const SIZE: i32 = 44;
const EDGE: i32 = 14;
thread_local!(static PULL: Cell<Option<(POINT, POINT, bool)>> = const { Cell::new(None) });

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let main = HWND(GetWindowLongPtrW(h, GWLP_USERDATA) as _);
    match m {
        WM_LBUTTONDOWN => {
            let (mut p, mut r) = (POINT::default(), RECT::default());
            let _ = GetCursorPos(&mut p);
            let _ = GetWindowRect(h, &mut r);
            PULL.set(Some((p, POINT { x: r.left, y: r.top }, false)));
            SetCapture(h);
        }
        WM_MOUSEMOVE => {
            if let Some((from, start, moved)) = PULL.get() {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let (x, y) = (p.x - from.x, p.y - from.y);
                if moved || (x as f32).hypot(y as f32) > 4.0 * GetDpiForWindow(h) as f32 / 96.0 {
                    PULL.set(Some((from, start, true)));
                    let _ = SetWindowPos(h, None, start.x + x, start.y + y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    post(main, LAYOUT, 0)
                }
            }
        }
        WM_LBUTTONUP => {
            // Letting go of the mouse clears it.
            let pull = PULL.take();
            let _ = ReleaseCapture();
            match pull {
                Some((_, _, true)) => post(main, MOVED, 0),
                Some(_) => post(main, TOGGLE, 0),
                None => {}
            }
        }
        WM_CAPTURECHANGED => PULL.set(None),
        WM_RBUTTONUP | WM_CONTEXTMENU => post(main, MENU, 0),
        WM_DISPLAYCHANGE | WM_DPICHANGED => post(main, MOVED, 1),
        // For a screen reader and for whoever has no mouse: pressing it is the same as a click.
        WM_COMMAND => post(main, TOGGLE, 0),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
pub(super) struct Icon {
    pub h: HWND,
    pub on: bool,
    /// The middle of it is here when it was never moved.
    spot: Option<(i32, i32)>,
}
impl Icon {
    pub fn new(main: HWND, spot: Option<(i32, i32)>) -> Res<Icon> {
        unsafe {
            let i = GetModuleHandleW(None).map_err(|_| "Cannot show the icon.")?.into();
            RegisterClassW(&WNDCLASSW { hInstance: i, lpszClassName: w!("RoninIcon"), lpfnWndProc: Some(proc), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
            let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("RoninIcon"), w!("Ronin, resting"), WS_POPUP, 0, 0, 1, 1, None, None, Some(i), None).map_err(|_| "Cannot show the icon.")?;
            SetWindowLongPtrW(h, GWLP_USERDATA, main.0 as _);
            Ok(Icon { h, on: false, spot })
        }
    }
    /// Its place without the shadow, and the size of the screen it is on.
    pub fn at(&self) -> (RECT, RECT, i32) {
        unsafe {
            let mut r = RECT::default();
            let _ = GetWindowRect(self.h, &mut r);
            let d = GetDpiForWindow(self.h).max(96) as i32;
            let e = EDGE * d / 96;
            let me = RECT { left: r.left + e, top: r.top + e, right: r.right - e, bottom: r.bottom - e };
            let work = work_area(MonitorFromRect(&me, MONITOR_DEFAULTTONEAREST)).unwrap_or(me);
            (me, work, d)
        }
    }
    /// To the place where you left it, or into the corner at the bottom right, and always where it can be seen.
    pub fn place(&mut self, spot: Option<(i32, i32)>) {
        self.spot = spot;
        unsafe {
            // It learns the size of letters there only when it is there.
            for _ in 0..2 {
                let d = GetDpiForWindow(self.h).max(96) as i32;
                let (z, e) = (SIZE * d / 96, EDGE * d / 96);
                let from = self.spot.map_or(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), |s| MonitorFromPoint(POINT { x: s.0 + z / 2, y: s.1 + z / 2 }, MONITOR_DEFAULTTONEAREST));
                let Some(a) = work_area(from) else { return };
                let (x, y) = self.spot.unwrap_or((a.right - z - 16 * d / 96, a.bottom - z - 16 * d / 96));
                let (x, y) = (x.clamp(a.left, (a.right - z).max(a.left)), y.clamp(a.top, (a.bottom - z).max(a.top)));
                let _ = SetWindowPos(self.h, None, x - e, y - e, z + 2 * e, z + 2 * e, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }
    pub fn draw(&self, l: &Look) {
        let (r, _, d) = self.at();
        let (z, e) = (SIZE * d / 96, EDGE * d / 96);
        let (zf, ef) = (z as f32, e as f32);
        let mut c = Canvas::new(z + 2 * e, z + 2 * e);
        // Two pixels stay free around it, as on the Mac.
        let k = 2.0 * d as f32 / 96.0;
        c.shadow((ef + k, ef + k, zf - 2.0 * k, zf - 2.0 * k), zf / 2.0 - k, ef * 0.8, 0.38);
        c.round((ef + k, ef + k), zf - 2.0 * k, l);
        if contrast() {
            c.rounded((e, e, z, z), zf / 2.0, None, Some((crate::glass::WHITE, 2.0)))
        }
        float(self.h, (r.left - e, r.top - e), &c);
    }
    pub fn name(&self, s: &str) {
        let s = format!("Ronin, {s}");
        if text(self.h) != s {
            set(self.h, &s);
        }
    }
    pub fn show(&mut self, on: bool) {
        self.on = on;
        unsafe {
            let _ = ShowWindow(self.h, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            if on {
                let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
}
