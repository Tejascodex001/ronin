//! Where windows stand, the wheel over them, and the light of the screen.
use super::*;
use windows::Win32::{
    Devices::Display::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{Rpc::*, Variant::*, Wmi::*},
    UI::HiDpi::GetDpiForWindow,
};

fn bounds(h: HWND) -> Res<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.map_err(err)?;
    Ok(r)
}
/// What you see of a window: Windows draws an unseen edge around it.
pub(crate) fn seen(h: HWND) -> Res<RECT> {
    let mut r = RECT::default();
    if unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as _) }.is_ok() {
        return Ok(r);
    }
    bounds(h)
}
unsafe extern "system" fn screen(m: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
    (*(all.0 as *mut Vec<HMONITOR>)).push(m);
    true.into()
}
fn screens() -> Vec<HMONITOR> {
    let mut all: Vec<HMONITOR> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(screen), LPARAM(&mut all as *mut _ as _));
    }
    all
}
/// The part of a screen that the taskbar leaves free.
pub(crate) fn free(m: HMONITOR) -> Res<RECT> {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as _, ..Default::default() };
    if !unsafe { GetMonitorInfoW(m, &mut i) }.as_bool() {
        return Err("Windows doesn't tell how big the screen is.".into());
    }
    Ok(i.rcWork)
}
fn until(ok: impl Fn() -> bool) -> bool {
    for _ in 0..50 {
        if ok() {
            return true;
        }
        wait(20)
    }
    ok()
}
fn show(h: HWND, how: SHOW_WINDOW_CMD) {
    unsafe {
        let _ = ShowWindowAsync(h, how);
    }
}
/// So that what you see of it fills `want`.
fn put(h: HWND, want: RECT) -> Res<()> {
    let sized = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & WS_THICKFRAME.0 != 0;
    // A second time: on a screen with another scale the unseen edge changes with it.
    for _ in 0..2 {
        let (out, see) = (bounds(h)?, seen(h)?);
        let (x, y) = (want.left - (see.left - out.left), want.top - (see.top - out.top));
        let (w, t) = (want.right - want.left + (out.right - out.left) - (see.right - see.left), want.bottom - want.top + (out.bottom - out.top) - (see.bottom - see.top));
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | if sized { SWP_NOACTIVATE } else { SWP_NOSIZE };
        unsafe { SetWindowPos(h, None, x, y, w, t, flags) }.map_err(err)?;
        if until(|| seen(h).is_ok_and(|r| (r.left - want.left).abs() <= 2 && (r.top - want.top).abs() <= 2 && (!sized || (r.right - want.right).abs() <= 2 && (r.bottom - want.bottom).abs() <= 2))) {
            return Ok(());
        }
    }
    // Some windows have a smallest or a fixed size. In its place is what counts.
    let r = seen(h)?;
    if (r.left - want.left).abs() <= 10 && (r.top - want.top).abs() <= 10 {
        return Ok(());
    }
    Err("That window did not go there.".into())
}
pub(super) fn place(h: HWND, spot: Spot) -> Res<()> {
    let (small, big) = unsafe { (IsIconic(h).as_bool(), IsZoomed(h).as_bool()) };
    let can = |s: WINDOW_STYLE| unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32 & s.0 != 0;
    match spot {
        Spot::Hidden => {
            show(h, SW_MINIMIZE);
            return until(|| unsafe { IsIconic(h) }.as_bool()).then_some(()).ok_or("That window did not go down.".into());
        }
        Spot::Whole => {
            if !can(WS_MAXIMIZEBOX) {
                return Err("That window has a fixed size.".into());
            }
            show(h, SW_MAXIMIZE);
            if !until(|| unsafe { IsZoomed(h) }.as_bool()) {
                return Err("That window did not get bigger.".into());
            }
        }
        Spot::Before => {
            if small || big {
                show(h, SW_RESTORE);
            }
            if !until(|| unsafe { !IsIconic(h).as_bool() && (small || !IsZoomed(h).as_bool()) }) {
                return Err("That window did not come back.".into());
            }
        }
        _ => {
            let all = screens();
            let here = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
            if spot == Spot::Other && all.len() < 2 {
                return Err("There is only one screen.".into());
            }
            if small || big {
                show(h, SW_SHOWNORMAL);
                if !until(|| unsafe { !IsIconic(h).as_bool() && !IsZoomed(h).as_bool() }) {
                    return Err("That window did not come back to its size.".into());
                }
            }
            let f = free(here)?;
            let (w, t) = (f.right - f.left, f.bottom - f.top);
            let want = match spot {
                Spot::Left => RECT { right: f.left + w / 2, ..f },
                Spot::Right => RECT { left: f.left + w / 2, ..f },
                Spot::Top => RECT { bottom: f.top + t / 2, ..f },
                Spot::Bottom => RECT { top: f.top + t / 2, ..f },
                _ => {
                    let at = all.iter().position(|m| *m == here).unwrap_or(0);
                    let (n, r) = (free(all[(at + 1) % all.len()])?, seen(h)?);
                    // The same share of the new screen as of the old one.
                    let x = |v: i32| n.left + ((v - f.left) as i64 * (n.right - n.left) as i64 / w.max(1) as i64) as i32;
                    let y = |v: i32| n.top + ((v - f.top) as i64 * (n.bottom - n.top) as i64 / t.max(1) as i64) as i32;
                    let c = RECT { left: x(r.left).clamp(n.left, n.right - 100), top: y(r.top).clamp(n.top, n.bottom - 100), right: x(r.right), bottom: y(r.bottom) };
                    RECT { right: c.right.clamp(c.left + 100, n.right), bottom: c.bottom.clamp(c.top + 100, n.bottom), ..c }
                }
            };
            put(h, want)?;
            if big && spot == Spot::Other {
                show(h, SW_MAXIMIZE);
            }
        }
    }
    // It is where you wanted it; being in front as well is a bonus.
    let _ = input::bring(h);
    Ok(())
}
/// How many notches of the wheel, and how often.
pub(super) fn notches(height: i32, dpi: u32, far: Far) -> (i32, u32) {
    // One notch is three lines, about 100 pixels at the usual size.
    let one = 100.0 * dpi.max(96) as f64 / 96.0;
    let n = |share: f64| ((height as f64 * share / one).round() as i32).clamp(1, 60);
    match far {
        Far::Bit => (n(0.25), 1),
        Far::Page => (n(0.8), 1),
        Far::Lot => (n(2.4), 1),
        Far::End => (240, 12),
    }
}
/// The middle of the biggest part that scrolls. The part the pointer is on goes first: that is the one you mean.
fn roller(ui: &IUIAutomation2, h: HWND, flat: bool) -> windows::core::Result<Option<(i32, i32)>> {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p)?;
        let (has, turns) = if flat { (UIA_IsScrollPatternAvailablePropertyId, UIA_ScrollHorizontallyScrollablePropertyId) } else { (UIA_IsScrollPatternAvailablePropertyId, UIA_ScrollVerticallyScrollablePropertyId) };
        let yes = VARIANT::from(true);
        let can = ui.CreateAndCondition(&ui.CreatePropertyCondition(has, &yes)?, &ui.CreatePropertyCondition(turns, &yes)?)?;
        let ask = ui.CreateCacheRequest()?;
        ask.AddProperty(UIA_BoundingRectanglePropertyId)?;
        let all = ui.ElementFromHandle(h)?.FindAllBuildCache(TreeScope_Subtree, &can, &ask)?;
        let mut best = None;
        for i in 0..all.Length()? {
            let r = all.GetElement(i)?.CachedBoundingRectangle()?;
            let (w, t) = ((r.right - r.left) as i64, (r.bottom - r.top) as i64);
            if w < 10 || t < 10 {
                continue;
            }
            let under = (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y);
            // Of those under the pointer the smallest is the innermost.
            let rank = (under, if under { -w * t } else { w * t });
            if best.is_none_or(|(b, _)| rank > b) {
                best = Some((rank, if under { (p.x, p.y) } else { (r.left + w as i32 / 2, r.top + t as i32 / 2) }));
            }
        }
        Ok(best.map(|b| b.1))
    }
}
/// The whole of these windows scrolls, and to look through a long page for its parts takes too long.
fn page(h: HWND) -> bool {
    let c = class(h);
    c.starts_with("Chrome_WidgetWin") || c == "MozillaWindowClass"
}
pub(super) fn wheel(ui: Option<&IUIAutomation2>, h: HWND, way: Way, far: Far) -> Res<()> {
    if unsafe { IsIconic(h) }.as_bool() {
        return Err("That window is down in the taskbar.".into());
    }
    let mut routing = MOUSEWHEEL_ROUTING_MOUSE_POS;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETMOUSEWHEELROUTING, 0, Some(&mut routing as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    // With that setting off, the wheel goes to the window in front, wherever the pointer is.
    if routing != MOUSEWHEEL_ROUTING_MOUSE_POS {
        input::bring(h)?;
    }
    let r = seen(h)?;
    let (n, times) = notches(r.bottom - r.top, unsafe { GetDpiForWindow(h) }, far);
    let (n, flat) = match way {
        Way::Up | Way::Top => (n, false),
        Way::Down | Way::Bottom => (-n, false),
        Way::Right => (n, true),
        Way::Left => (-n, true),
    };
    let spot = if page(h) { None } else { ui.and_then(|u| roller(u, h, flat).ok().flatten()) };
    // Without an answer: where the pointer is, unless that is a row of tabs or buttons at the top.
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    let spot = spot.or((p.y > r.top + 130 * unsafe { GetDpiForWindow(h) }.max(96) as i32 / 96).then_some((p.x, p.y)));
    input::wheel(h, r, spot, n * 120, flat, times)
}

/// Laptops tell and take their brightness through WMI, screens on a cable through the cable itself.
fn wmi() -> windows::core::Result<IWbemServices> {
    unsafe {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let none = BSTR::new();
        let s = l.ConnectServer(&BSTR::from("ROOT\\WMI"), &none, &none, &none, 0, &none, None)?;
        CoSetProxyBlanket(&s, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(s)
    }
}
fn ask(s: &IWbemServices, class: &str) -> windows::core::Result<Vec<IWbemClassObject>> {
    unsafe {
        let e = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(format!("SELECT * FROM {class} WHERE Active=TRUE")), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
        let mut all = vec![];
        loop {
            let (mut one, mut n) = ([None], 0);
            e.Next(3000, &mut one, &mut n).ok()?;
            match one[0].take() {
                Some(o) if n > 0 => all.push(o),
                _ => return Ok(all),
            }
        }
    }
}
fn own_light() -> windows::core::Result<Option<u32>> {
    let s = wmi()?;
    let Some(o) = ask(&s, "WmiMonitorBrightness")?.into_iter().next() else { return Ok(None) };
    let mut v = VARIANT::default();
    unsafe { o.Get(w!("CurrentBrightness"), 0, &mut v, None, None)? };
    Ok(Some(u32::try_from(&v)?))
}
fn set_own_light(percent: u32) -> windows::core::Result<bool> {
    let s = wmi()?;
    let all = ask(&s, "WmiMonitorBrightnessMethods")?;
    unsafe {
        for o in &all {
            let mut path = VARIANT::default();
            o.Get(w!("__PATH"), 0, &mut path, None, None)?;
            let mut class = None;
            s.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
            let (mut shape, mut out) = (None, None);
            class.ok_or(windows::core::Error::from(E_FAIL))?.GetMethod(w!("WmiSetBrightness"), 0, &mut shape, &mut out)?;
            let input = shape.ok_or(windows::core::Error::from(E_FAIL))?.SpawnInstance(0)?;
            input.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            input.Put(w!("Brightness"), 0, &VARIANT::from(percent as u8), 0)?;
            s.ExecMethod(&BSTR::try_from(&path)?, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &input, None, None)?;
        }
    }
    Ok(!all.is_empty())
}
/// Every screen on a cable that answers: its handle, darkest, now, brightest.
fn wired<T>(mut f: impl FnMut(HANDLE, u32, u32, u32) -> T) -> Vec<T> {
    let mut all = vec![];
    for m in screens() {
        unsafe {
            let mut n = 0;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).is_err() || n == 0 {
                continue;
            }
            let mut p = vec![PHYSICAL_MONITOR::default(); n as usize];
            if GetPhysicalMonitorsFromHMONITOR(m, &mut p).is_err() {
                continue;
            }
            for one in &p {
                let (h, mut low, mut now, mut high) = (one.hPhysicalMonitor, 0, 0, 0);
                if GetMonitorBrightness(h, &mut low, &mut now, &mut high) != 0 && high > low {
                    all.push(f(h, low, now, high));
                }
            }
            let _ = DestroyPhysicalMonitors(&p);
        }
    }
    all
}
const DARK: &str = "This screen doesn't let programs change its brightness. Use its own buttons.";
pub(super) fn light() -> Res<u32> {
    let _com = Apartment::enter(COINIT_MULTITHREADED).ok();
    if let Ok(Some(v)) = own_light() {
        return Ok(v.min(100));
    }
    wired(|_, low, now, high| (now.saturating_sub(low) * 100 + (high - low) / 2) / (high - low)).first().copied().ok_or(DARK.into())
}
pub(super) fn set_light(percent: u32) -> Res<()> {
    let _com = Apartment::enter(COINIT_MULTITHREADED).ok();
    let percent = percent.min(100);
    let own = set_own_light(percent).unwrap_or(false);
    let wired = wired(|h, low, _, high| unsafe { SetMonitorBrightness(h, low + (high - low) * percent / 100) } != 0);
    if own || wired.contains(&true) { Ok(()) } else { Err(DARK.into()) }
}
