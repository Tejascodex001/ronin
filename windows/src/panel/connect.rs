//! A small window with the code that lets a phone in: a picture to scan, and the same to type.
use super::*;
use crate::phone::{link, reach, spaced, Phone};
use qrcodegen::{QrCode, QrCodeEcc};
use std::sync::Arc;
use windows::Win32::UI::Controls::EM_SETSEL;

const CONNECT: PCWSTR = w!("RoninConnect");
struct Open {
    h: HWND,
    phone: Arc<Phone>,
    qr: QrCode,
    until: Instant,
    /// How many phones there were. One more: it worked.
    had: usize,
    over: bool,
    font: HFONT,
}
thread_local! { static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) }; }
/// Where a phone finds this PC. The demo has no Tailscale, so it takes this PC for the phone.
pub(super) fn seen(p: &Phone) -> Option<std::net::SocketAddr> {
    reach(p).or_else(|| p.addresses().into_iter().next().filter(|_| DEMO.load(Ordering::Relaxed)))
}
/// Whether this message is for that window or something in it.
pub(super) fn owns(h: HWND) -> bool {
    OPEN.with_borrow(|o| o.as_ref().is_some_and(|o| o.h == h || unsafe { IsChild(o.h, h) }.as_bool()))
}
pub(super) fn show(phone: Arc<Phone>) -> Res<()> {
    close();
    let at = seen(&phone).ok_or("Your phone can't reach this PC yet. Put Tailscale on both, sign in to the same account, and try again.")?;
    let code = phone.new_code()?;
    let qr = QrCode::encode_text(&link(at, &code), QrCodeEcc::Medium).map_err(|_| "Cannot draw the code.")?;
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|_| "Cannot open the window.")?.into();
        // The second time it is there already.
        RegisterClassW(&WNDCLASSW { hInstance: instance, lpszClassName: CONNECT, lpfnWndProc: Some(proc), hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hbrBackground: HBRUSH(6 as _), ..Default::default() });
        let d = GetDpiForSystem() as i32;
        let px = |n: i32| n * d / 96;
        let mut r = RECT { left: 0, top: 0, right: px(520), bottom: px(252) };
        let style = WS_CAPTION | WS_SYSMENU;
        let _ = AdjustWindowRect(&mut r, style, false);
        let (w, hgt) = (r.right - r.left, r.bottom - r.top);
        let h = CreateWindowExW(WS_EX_TOPMOST, CONNECT, w!("Connect a phone"), style, (GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - hgt) / 2, w, hgt, None, None, Some(instance), None).map_err(|_| "Cannot open the window.")?;
        let font = CreateFontW(-px(15), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, Default::default(), Default::default(), CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let t = child(h, 1, w!("EDIT"), "", (WS_TABSTOP | WS_VISIBLE).0 | (ES_MULTILINE | ES_READONLY) as u32)?;
        label(t, "How to connect");
        send(t, WM_SETFONT, font.0 as _, 1);
        let _ = MoveWindow(t, px(232), px(20), px(272), px(216), true);
        set(t, &format!("Point the phone's camera at this and open the link.\r\n\r\nOr open {at} in the phone's browser and type\r\n{}\r\n\r\nIt works once, for five minutes. Whoever has this code can give commands to this PC, so don't send it to anybody.", spaced(&code)));
        OPEN.set(Some(Open { h, had: phone.devices().len(), phone, qr, until: Instant::now() + Duration::from_secs(300), over: false, font }));
        SetTimer(Some(h), 1, 500, None);
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        focus(t);
        send(t, EM_SETSEL, 0, 0);
    }
    Ok(())
}
pub(super) fn close() {
    if let Some(h) = OPEN.with_borrow(|o| o.as_ref().map(|o| o.h)) {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}
fn paint(h: HWND) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut p);
        OPEN.with_borrow(|o| {
            let Some(o) = o.as_ref().filter(|o| !o.over) else { return };
            // White behind it in any colours, or no camera reads it.
            let side = 196 * GetDpiForWindow(h) as i32 / 96;
            let from = 18 * GetDpiForWindow(h) as i32 / 96;
            FillRect(dc, &RECT { left: from, top: from, right: from + side, bottom: from + side }, HBRUSH(GetStockObject(WHITE_BRUSH).0));
            let n = o.qr.size();
            let one = side / (n + 8);
            let at = from + (side - one * n) / 2;
            for (x, y) in (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).filter(|(x, y)| o.qr.get_module(*x, *y)) {
                FillRect(dc, &RECT { left: at + x * one, top: at + y * one, right: at + (x + 1) * one, bottom: at + (y + 1) * one }, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            }
        });
        let _ = EndPaint(h, &p);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => paint(h),
        WM_TIMER => {
            let say = OPEN.with_borrow_mut(|o| {
                let o = o.as_mut().filter(|o| !o.over)?;
                let l = o.phone.devices();
                let t = if l.len() > o.had {
                    format!("{} is connected.\r\n\r\nIt can say what you can say here, and answer Yes or No. To take it off again, open the menu at Ronin's icon, Phone.", l.last().map_or("Your phone", |d| &d.name))
                } else if Instant::now() > o.until || !o.phone.pairing() {
                    "This code has run out. Close this and make a new one.".into()
                } else {
                    return None;
                };
                o.over = true;
                Some(t)
            });
            if let Some(t) = say {
                set(ctrl(h, 1), &t);
                let _ = InvalidateRect(Some(h), None, true);
            }
        }
        WM_DESTROY => {
            if let Some(o) = OPEN.take() {
                o.phone.cancel_code();
                let _ = DeleteObject(o.font.into());
            }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
