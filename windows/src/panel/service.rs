//! A small window for a service that wants a key, or a client you make there yourself, and for one that is not in the list.
use super::*;
use crate::engine::Linking;
use crate::links::{self, known::{How, Known}, Wish};
use windows::Win32::UI::Controls::EM_SETSEL;

const SERVICE: PCWSTR = w!("RoninService");
// Enter presses the first and Esc the second in every window that asks Windows for its keys.
const GO: i32 = 1;
const CANCEL: i32 = 2;
const TEXT: i32 = 5;
const PAGE: i32 = 6;
const COPY: i32 = 7;
const FIELD: i32 = 10;
struct Open {
    h: HWND,
    known: Option<&'static Known>,
    orders: mpsc::Sender<Order>,
    fields: usize,
    font: HFONT,
}
thread_local! { static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) }; }
pub(super) fn owns(h: HWND) -> bool {
    OPEN.with_borrow(|o| o.as_ref().is_some_and(|o| o.h == h || unsafe { IsChild(o.h, h) }.as_bool()))
}
/// Tab, Enter and Esc work as in every other window.
pub(super) fn key(msg: &MSG) -> bool {
    OPEN.with_borrow(|o| o.as_ref().map(|o| o.h)).is_some_and(|h| unsafe { IsDialogMessageW(h, msg) }.as_bool())
}
/// The names of the fields, and whether what stands in them is to be hidden.
fn fields(k: Option<&Known>) -> &'static [(&'static str, bool)] {
    match k.map(|k| k.how) {
        None => &[("Name", false), ("Address or command", false), ("Key, if it gave you one", true)],
        Some(How::Key) => &[("Token", true)],
        Some(_) => &[("Client ID", false), ("Client secret", true)],
    }
}
fn told(k: Option<&Known>) -> String {
    let Some(k) = k else {
        return "Any service that speaks MCP, by its address, such as https://example.com/mcp. Or a program on this PC that does, by its command, such as npx -y some-server. A key the program needs can stand in front, like NAME=value.\r\n\r\nOnly add what you trust: a service sees what he sends it, and a program can read your files.".into();
    };
    let made = !k.like.is_empty() && links::items().iter().any(|i| i.kind.starts_with(k.like));
    let l: Vec<_> = k.steps.iter().enumerate().map(|(n, s)| format!("{}. {s}", n + 1)).collect();
    format!("{}{}", if made { "You already made a client for Google, so you can leave both fields empty.\r\n\r\n" } else { "" }, l.join("\r\n\r\n"))
}
pub(super) fn show(k: Option<&'static Known>, orders: mpsc::Sender<Order>) -> Res<()> {
    close();
    unsafe {
        let instance = GetModuleHandleW(None).map_err(|_| "Cannot open the window.")?.into();
        RegisterClassW(&WNDCLASSW { hInstance: instance, lpszClassName: SERVICE, lpfnWndProc: Some(proc), hIcon: LoadIconW(Some(instance), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), hbrBackground: HBRUSH(6 as _), ..Default::default() });
        let d = GetDpiForSystem() as i32;
        let px = |n: i32| n * d / 96;
        let l = fields(k);
        let (text, page) = (if k.is_none() { 150 } else { 214 }, k.is_some_and(|k| !k.link.1.is_empty()));
        let top = 18 + text + if page { 44 } else { 6 };
        let tall = top + 36 * l.len() as i32 + 54;
        let mut r = RECT { left: 0, top: 0, right: px(500), bottom: px(tall) };
        let style = WS_CAPTION | WS_SYSMENU;
        let _ = AdjustWindowRect(&mut r, style, false);
        let (w, hgt) = (r.right - r.left, r.bottom - r.top);
        let title = HSTRING::from(format!("Connect {}", k.map_or("another service", |k| k.name)));
        let h = CreateWindowExW(Default::default(), SERVICE, &title, style, (GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - hgt) / 2, w, hgt, None, None, Some(instance), None).map_err(|_| "Cannot open the window.")?;
        let font = CreateFontW(-px(15), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, Default::default(), Default::default(), CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        OPEN.set(Some(Open { h, known: k, orders, fields: l.len(), font }));
        let put = |id: i32, class: PCWSTR, text: &str, style: u32, at: (i32, i32, i32, i32)| -> Res<HWND> {
            let c = child(h, id, class, text, style | WS_VISIBLE.0)?;
            send(c, WM_SETFONT, font.0 as _, 1);
            let _ = MoveWindow(c, px(at.0), px(at.1), px(at.2), px(at.3), true);
            Ok(c)
        };
        let t = put(TEXT, w!("EDIT"), "", WS_TABSTOP.0 | WS_VSCROLL.0 | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32, (18, 18, 464, text))?;
        label(t, "How to connect it");
        set(t, &told(k));
        if let Some(k) = k.filter(|_| page) {
            put(PAGE, w!("BUTTON"), k.link.0, WS_TABSTOP.0, (18, 24 + text, 220, 30))?;
            if !k.copy.is_empty() {
                put(COPY, w!("BUTTON"), "Copy the text", WS_TABSTOP.0, (250, 24 + text, 130, 30))?;
            }
        }
        let mut first = None;
        for (i, (name, hidden)) in l.iter().enumerate() {
            let y = top + 36 * i as i32;
            put(FIELD + 10 + i as i32, w!("STATIC"), name, 0, (18, y + 4, 156, 24))?;
            let c = put(FIELD + i as i32, w!("EDIT"), "", WS_BORDER.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32 | if *hidden { ES_PASSWORD as u32 } else { 0 }, (176, y, 306, 27))?;
            label(c, name);
            first = first.or(Some(c));
        }
        put(GO, w!("BUTTON"), "Connect", WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32, (284, tall - 46, 96, 32))?;
        put(CANCEL, w!("BUTTON"), "Cancel", WS_TABSTOP.0, (386, tall - 46, 96, 32))?;
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        focus(first.unwrap_or(t));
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
/// What the fields say. `Err` names what is missing.
fn wish(k: Option<&Known>, l: &[String]) -> Res<Wish> {
    let mut w = k.map_or(Wish::default(), Wish::of);
    match k.map(|k| k.how) {
        None => {
            if l[1].is_empty() {
                return Err("Fill in the address or the command.".into());
            }
            // An address has no spaces, and a program on this PC no https:// in front.
            let net = l[1].contains("://") || !l[1].contains([' ', '\\', '=']) && l[1].contains('.') && !l[1].to_lowercase().ends_with(".exe");
            (w.name, w.key) = (l[0].clone(), l[2].clone());
            *if net { &mut w.url } else { &mut w.command } = l[1].clone();
        }
        Some(How::Key) if l[0].is_empty() => return Err("Paste the token first.".into()),
        Some(How::Key) => w.key = l[0].clone(),
        Some(_) => {
            let made = !w.like.is_empty() && links::items().iter().any(|i| i.kind.starts_with(&w.like));
            if l[0].is_empty() && !made {
                return Err("Paste the client ID first.".into());
            }
            (w.client, w.pass) = (l[0].clone(), l[1].clone());
        }
    }
    Ok(w)
}
fn pressed(h: HWND, id: i32) {
    let Some((k, n)) = OPEN.with_borrow(|o| o.as_ref().map(|o| (o.known, o.fields))) else { return };
    let shell = WinShell::new();
    match id {
        CANCEL => close(),
        PAGE => {
            if let Some(k) = k {
                let _ = shell.open_url(k.link.1);
            }
        }
        COPY => {
            if let Some(k) = k {
                set(ctrl(h, COPY), if shell.set_clipboard(k.copy).is_ok() { "Copied" } else { "Not copied" })
            }
        }
        GO => {
            let l: Vec<String> = (0..n).map(|i| text(ctrl(h, FIELD + i as i32)).trim().to_string()).collect();
            match wish(k, &l) {
                Ok(w) => {
                    OPEN.with_borrow(|o| o.as_ref().map(|o| o.orders.send(Order::Link(Linking::Add(Box::new(w))))));
                    close()
                }
                Err(e) => {
                    let _ = unsafe { MessageBoxW(Some(h), &HSTRING::from(e), w!("Ronin"), MB_OK | MB_ICONINFORMATION) };
                }
            }
        }
        _ => {}
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND if w.0 >> 16 == 0 => pressed(h, (w.0 & 0xffff) as i32),
        WM_CTLCOLORSTATIC => return LRESULT(unsafe { GetSysColorBrush(COLOR_WINDOW) }.0 as _),
        WM_DESTROY => {
            if let Some(o) = OPEN.take() {
                let _ = unsafe { DeleteObject(o.font.into()) };
            }
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}
#[test]
fn what_the_fields_mean() {
    let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let own = |a: &str| wish(None, &s(&["", a, ""])).map(|w| (w.url, w.command));
    for a in ["https://example.com/mcp", "example.com/mcp"] {
        assert_eq!(own(a), Ok((a.into(), String::new())));
    }
    for a in ["npx -y some-server", r"C:\tools\server.exe", "server.exe", "KEY=1 https-server"] {
        assert_eq!(own(a), Ok((String::new(), a.into())));
    }
    let k = |id: &str| links::known::ALL.iter().find(|k| k.id == id);
    assert!(wish(k("github"), &s(&[""])).is_err() && wish(k("slack"), &s(&["", "x"])).is_err());
    assert_eq!(wish(k("slack"), &s(&["a", "b"])).map(|w| (w.client, w.pass, w.sign)), Ok(("a".into(), "b".into(), true)));
}
