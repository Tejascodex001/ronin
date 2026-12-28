//! What the card and the settings are built from: the colours of the Mac, the letters, and small parts that Windows and a screen reader know, drawn the way the Mac draws them.
use super::*;
use crate::art::{Color, Look, Sign};
use crate::glass::Canvas;
use crate::pages::{self, Slot};
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::UI::Controls::*;

pub(super) const HERE: i32 = 1000;
pub(super) const WHITE: Color = (255, 255, 255);
/// How a STATIC shows its words: & is only a letter, long words break, clicks are told, dots at the end, all in one line.
const PLAIN: u32 = 0x80;
const BREAKS: u32 = 0x2000;
const CLICKS: u32 = 0x100;
const DOTS: u32 = 0x4000;
const ONE_LINE: u32 = 0xc;
/// The colours of the settings.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Paint {
    pub bar: Color,
    pub chosen: Color,
    pub edge: Color,
    pub page: Color,
    pub group: Color,
    pub rule: Color,
    pub push: Color,
    pub off: Color,
    pub knob: Color,
    pub ink: Color,
    pub head: Color,
    pub quiet: Color,
    pub accent: Color,
    pub link: Color,
    pub green: Color,
    pub red: Color,
    pub orange: Color,
    pub grey: Color,
}
const fn grey(n: u8) -> Color {
    (n, n, n)
}
const DARK: Paint = Paint { bar: grey(0x28), chosen: grey(0x46), edge: grey(0x34), page: grey(0x1e), group: grey(0x25), rule: grey(0x2f), push: grey(0x36), off: grey(0x3a), knob: grey(0xe3), ink: grey(0xde), head: grey(0xdd), quiet: grey(0x9d), accent: (10, 132, 255), link: (65, 156, 255), green: (104, 206, 103), red: (235, 83, 78), orange: (255, 159, 10), grey: grey(0x49) };
const LIGHT: Paint = Paint { bar: grey(0xf0), chosen: grey(0xdc), edge: grey(0xe6), page: grey(0xff), group: grey(0xf7), rule: grey(0xeb), push: grey(0xe4), off: grey(0xdf), knob: grey(0xff), ink: grey(0x26), head: grey(0x27), quiet: grey(0x7c), accent: (0, 122, 255), link: (0, 104, 218), green: (52, 175, 72), red: (215, 45, 38), orange: (201, 112, 0), grey: grey(0xc4) };
pub(super) fn rgb(c: COLORREF) -> Color {
    (c.0 as u8, (c.0 >> 8) as u8, (c.0 >> 16) as u8)
}
pub(super) fn cr(c: Color) -> COLORREF {
    COLORREF(c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16)
}
/// This much of `b` over `a`.
pub(super) fn mix(a: Color, b: Color, k: f32) -> Color {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}
pub(super) fn contrast() -> bool {
    unsafe {
        let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as _, ..Default::default() };
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as _), Default::default()).is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
    }
}
pub(super) fn dark() -> bool {
    let mut light = 1u32;
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut light as *mut _ as _), Some(&mut 4));
    }
    light == 0
}
/// No movement, as set in Windows.
pub(super) fn still() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default());
    }
    !on.as_bool()
}
impl Paint {
    pub fn now() -> Paint {
        if contrast() { Paint::plain() } else if dark() { DARK } else { LIGHT }
    }
    /// Who chose colours that are easy to tell apart gets exactly those.
    pub fn plain() -> Paint {
        let s = |i| rgb(COLORREF(unsafe { GetSysColor(i) }));
        let (ink, back, mark) = (s(COLOR_WINDOWTEXT), s(COLOR_WINDOW), s(COLOR_HIGHLIGHT));
        Paint { bar: back, chosen: mark, edge: ink, page: back, group: back, rule: ink, push: s(COLOR_BTNFACE), off: s(COLOR_GRAYTEXT), knob: ink, ink, head: ink, quiet: ink, accent: mark, link: s(COLOR_HOTLIGHT), green: ink, red: ink, orange: ink, grey: s(COLOR_GRAYTEXT) }
    }
}
/// Letters, in tenths of a pixel at the usual size of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Face {
    pub size: u16,
    pub bold: bool,
    pub mono: bool,
}
pub(super) const fn face(size: u16) -> Face {
    Face { size, bold: false, mono: false }
}
impl Face {
    pub const fn bold(self) -> Face {
        Face { bold: true, ..self }
    }
    pub const fn mono(self) -> Face {
        Face { mono: true, ..self }
    }
}
type Boards = HashMap<isize, Sheet>;
thread_local! {
    static FONTS: RefCell<HashMap<(Face, u32), isize>> = RefCell::default();
    static BRUSHES: RefCell<HashMap<Color, isize>> = RefCell::default();
    /// How each part looks, by its handle.
    static DRESSES: RefCell<HashMap<isize, (Dress, Face)>> = RefCell::default();
    /// What lies behind the parts, by the window they are in.
    static SHEETS: RefCell<Boards> = RefCell::default();
}
pub(super) fn font(f: Face, dpi: u32) -> HFONT {
    HFONT(FONTS.with_borrow_mut(|l| {
        *l.entry((f, dpi)).or_insert_with(|| unsafe {
            let make = |name: PCWSTR| CreateFontW(-((f.size as u32 * dpi + 480) as i32 / 960), 0, 0, 0, if f.bold { 600 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, name);
            make(if f.mono { w!("Consolas") } else { w!("Segoe UI") }).0 as isize
        })
    }) as _)
}
pub(super) fn brush(c: Color) -> HBRUSH {
    HBRUSH(BRUSHES.with_borrow_mut(|l| *l.entry(c).or_insert_with(|| unsafe { CreateSolidBrush(cr(c)).0 as isize })) as _)
}
/// How wide and high these words are when they may be this wide.
pub(super) fn measure(t: &str, f: Face, dpi: u32, wide: i32) -> (i32, i32) {
    unsafe {
        let dc = GetDC(None);
        let old = SelectObject(dc, font(f, dpi).into());
        let mut r = RECT { right: wide.max(1), ..Default::default() };
        let mut s: Vec<u16> = if t.is_empty() { " " } else { t }.replace('\n', "\r\n").encode_utf16().collect();
        DrawTextW(dc, &mut s, &mut r, DT_CALCRECT | DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | DT_EXPANDTABS);
        SelectObject(dc, old);
        ReleaseDC(None, dc);
        (r.right, r.bottom)
    }
}
/// At most this many lines of it, with dots where some is left out: at the end, or with `head` at the front.
pub(super) fn cut(t: &str, f: Face, dpi: u32, wide: i32, lines: i32, head: bool) -> (String, i32) {
    let high = measure("A", f, dpi, wide).1 * lines;
    let mut s = t.to_string();
    let mut h = measure(&s, f, dpi, wide).1;
    let mut n = s.chars().count();
    while h > high && n > 1 {
        n = n * 9 / 10;
        s = if head { format!("…{}", crate::text::last(t, n)) } else { format!("{}…", t.chars().take(n).collect::<String>().trim_end()) };
        h = measure(&s, f, dpi, wide).1;
    }
    (s, h)
}
pub(super) type Spot = (i32, i32, i32, i32);
/// Drawn behind the parts.
#[derive(Clone, PartialEq)]
pub(super) enum Shape {
    Block(Spot, i32, Color),
    Dot(Spot, Color),
    Done(Spot, Color, Color),
    Warn(Spot, Color, Color),
    Sign(Sign, Spot, Color),
    Dotted(Spot, Color),
    /// His face, as he looks now.
    Face(Spot),
    Code(Spot, Rc<qrcodegen::QrCode>),
}
#[derive(Clone, PartialEq, Default)]
pub(super) struct Sheet {
    pub back: Color,
    pub shapes: Vec<Shape>,
    /// How far it is scrolled, how high it is, and how high the window is.
    pub top: i32,
    pub tall: i32,
    pub high: i32,
    pub thumb: Option<(Spot, Color)>,
    pub look: Look,
}
pub(super) fn blank(w: i32, h: i32, c: Color) -> Canvas {
    let mut k = Canvas::new(w, h);
    k.px.fill(0xff000000 | (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32);
    k
}
pub(super) fn blit(dc: HDC, x: i32, y: i32, c: &Canvas) {
    unsafe {
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as _, biWidth: c.w as _, biHeight: -(c.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        SetDIBitsToDevice(dc, x, y, c.w as _, c.h as _, 0, 0, 0, c.h as _, c.px.as_ptr() as _, &head, DIB_RGB_COLORS);
    }
}
fn floats(s: Spot) -> (f32, f32, f32, f32) {
    (s.0 as f32, s.1 as f32, s.2 as f32, s.3 as f32)
}
/// Draws only the piece Windows asks for.
fn lay(h: HWND, s: &Sheet) {
    unsafe {
        let mut p = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut p);
        let r = p.rcPaint;
        let (w, t) = (r.right - r.left, r.bottom - r.top);
        if w > 0 && t > 0 {
            let mut c = blank(w, t, s.back);
            let one = |c: &mut Canvas, x: &Shape, top: i32| {
                let (Shape::Block(at, ..) | Shape::Dot(at, _) | Shape::Done(at, ..) | Shape::Warn(at, ..) | Shape::Sign(_, at, _) | Shape::Dotted(at, _) | Shape::Face(at) | Shape::Code(at, _)) = x;
                let at = (at.0 - r.left, at.1 - r.top - top, at.2, at.3);
                if at.0 >= w || at.1 >= t || at.0 + at.2 <= 0 || at.1 + at.3 <= 0 {
                    return;
                }
                let f = floats(at);
                match x {
                    Shape::Block(_, round, k) => c.block(f, *round as f32, *k, 1.0),
                    Shape::Dot(_, k) => c.dot((f.0 + f.2 / 2.0, f.1 + f.3 / 2.0), f.2 / 2.0, *k, 1.0),
                    Shape::Done(_, k, b) => c.done((f.0, f.1), f.2, *k, *b),
                    Shape::Warn(_, k, b) => c.warn((f.0, f.1), f.2, *k, *b),
                    Shape::Sign(g, _, k) => c.sign(*g, (f.0, f.1), f.2, 2.0, *k, 1.0),
                    Shape::Dotted(_, k) => c.dotted((f.0, f.1), f.2, *k),
                    Shape::Face(_) => c.face((f.0, f.1), f.2, &s.look),
                    Shape::Code(_, q) => {
                        c.block(f, 8.0, WHITE, 1.0);
                        let n = q.size() + 4;
                        let one = at.2 / n;
                        let edge = (at.2 - one * q.size()) / 2;
                        for (y, x) in (0..q.size()).flat_map(|y| (0..q.size()).map(move |x| (y, x))).filter(|(y, x)| q.get_module(*x, *y)) {
                            for (b, a) in (0..one).flat_map(|b| (0..one).map(move |a| (b, a))) {
                                let (px, py) = (at.0 + edge + x * one + a, at.1 + edge + y * one + b);
                                if px >= 0 && py >= 0 && px < w && py < t {
                                    c.put(px as _, py as _, (0, 0, 0), 1.0)
                                }
                            }
                        }
                    }
                }
            };
            for x in &s.shapes {
                one(&mut c, x, s.top)
            }
            if let Some((at, k)) = s.thumb {
                one(&mut c, &Shape::Block(at, at.2 / 2, k), 0)
            }
            blit(dc, r.left, r.top, &c);
        }
        let _ = EndPaint(h, &p);
    }
}
/// How a part looks.
#[derive(Clone, PartialEq)]
pub(super) enum Dress {
    Words { ink: Color, back: Color },
    /// A button: its colour, that of its words, what lies behind it, how round, and a sign in front of or behind the words.
    Push { fill: Color, ink: Color, back: Color, round: i32, sign: Option<Sign>, menu: bool },
    Icon { sign: Sign, ink: Color, back: Color, side: i32 },
    Link { ink: Color, back: Color },
    Pick { value: String, ink: Color, back: Color, circle: Color },
    Turn { on: bool, fill: Color, knob: Color, back: Color },
    /// One of several, with its words.
    Radio { on: bool, fill: Color, ink: Color, back: Color },
    /// Something he found: its name, and small below it where it is.
    Hit { title: String, note: String, ink: Color, quiet: Color, back: Color },
    /// The rows to pick from: number, title and note.
    Rows { rows: Rc<Vec<(usize, String, String)>>, tint: Color, ink: Color, quiet: Color, back: Color, over: Color },
    Side { rows: Rc<Vec<pages::Page>>, paint: Box<Paint> },
}
impl Dress {
    fn back(&self) -> Color {
        match self {
            Dress::Words { back, .. } | Dress::Push { back, .. } | Dress::Icon { back, .. } | Dress::Link { back, .. } | Dress::Pick { back, .. } | Dress::Turn { back, .. } | Dress::Radio { back, .. } | Dress::Hit { back, .. } | Dress::Rows { back, .. } => *back,
            Dress::Side { paint, .. } => paint.bar,
        }
    }
}
pub(super) fn words(dc: HDC, t: &str, f: Face, dpi: u32, c: Color, at: Spot, how: DRAW_TEXT_FORMAT) {
    // Windows reads the first letter even when it is told that there is none.
    if t.is_empty() {
        return;
    }
    unsafe {
        let old = SelectObject(dc, font(f, dpi).into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, cr(c));
        let mut r = RECT { left: at.0, top: at.1, right: at.0 + at.2, bottom: at.1 + at.3 };
        let mut s: Vec<u16> = t.encode_utf16().collect();
        DrawTextW(dc, &mut s, &mut r, how | DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER);
        SelectObject(dc, old);
    }
}
/// What Windows tells of a part that is to be drawn.
struct Now {
    grey: bool,
    down: bool,
    /// It has the keyboard, and you use the keyboard.
    ring: bool,
}
fn dress(h: HWND, dc: HDC, r: RECT, now: Now) {
    let Some((d, f)) = DRESSES.with_borrow(|l| l.get(&(h.0 as isize)).cloned()) else { return };
    let dpi = unsafe { GetDpiForWindow(h) };
    let p = |n: f32| n * dpi as f32 / 96.0;
    let (w, t) = (r.right - r.left, r.bottom - r.top);
    let (fw, ft) = (w as f32, t as f32);
    let mut c = blank(w, t, d.back());
    let faint = |ink: Color, back: Color| if now.grey { mix(back, ink, 0.35) } else { ink };
    let ring = |c: &mut Canvas, round: f32| {
        if now.ring {
            c.rounded((0, 0, w, t), round, None, Some((DARK.accent, p(2.0).max(2.0))))
        }
    };
    match &d {
        Dress::Words { .. } | Dress::Rows { .. } | Dress::Side { .. } => {}
        Dress::Push { fill, ink, back, round, sign, menu } => {
            let ink = faint(*ink, *back);
            let k = if now.down { mix(*fill, ink, 0.18) } else if now.grey { mix(*back, *fill, 0.6) } else { *fill };
            let round = (*round as f32).min(ft / 2.0);
            c.block((0.0, 0.0, fw, ft), round, k, 1.0);
            ring(&mut c, round);
            let name = text(h);
            let wide = measure(&name, f, dpi, i32::MAX / 4).0;
            let (side, gap) = (p(11.0), p(5.0));
            let all = wide as f32 + if sign.is_some() || *menu { side + gap } else { 0.0 };
            let mut x = (fw - all) / 2.0;
            if let Some(s) = sign {
                // The one for Stop is a full square, as on the Mac.
                if *s == Sign::Stop { c.block((x, (ft - p(8.0)) / 2.0, p(8.0), p(8.0)), p(1.5), ink, 1.0) } else { c.sign(*s, (x, (ft - side) / 2.0), side, 2.6, ink, 1.0) }
                x += side + gap;
            }
            if *menu {
                c.sign(Sign::Down, (x + wide as f32 + gap, (ft - side) / 2.0), side, 2.6, ink, 1.0)
            }
            blit(dc, r.left, r.top, &c);
            return words(dc, &name, f, dpi, ink, (r.left + x as i32, r.top, wide + 2, t), DT_LEFT);
        }
        Dress::Icon { sign, ink, back, side } => {
            let ink = if now.down { mix(*ink, WHITE, 0.4) } else { faint(*ink, *back) };
            let s = p(*side as f32);
            let at = ((fw - s) / 2.0, (ft - s) / 2.0);
            if *sign == Sign::Stop { c.block((at.0 + s * 0.17, at.1 + s * 0.17, s * 0.66, s * 0.66), s * 0.12, ink, 1.0) } else { c.sign(*sign, at, s, 2.1, ink, 1.0) }
            ring(&mut c, p(5.0));
        }
        Dress::Link { ink, back } => {
            ring(&mut c, p(4.0));
            blit(dc, r.left, r.top, &c);
            return words(dc, &text(h), f, dpi, if now.down { mix(*ink, *back, 0.4) } else { faint(*ink, *back) }, (r.left, r.top, w, t), DT_CENTER);
        }
        Dress::Pick { value, ink, back, circle } => {
            let s = p(20.0);
            let at = (fw - s, (ft - s) / 2.0);
            c.dot((at.0 + s / 2.0, ft / 2.0), s / 2.0, if now.down { mix(*circle, *ink, 0.2) } else { *circle }, 1.0);
            c.sign(Sign::Pick, (at.0 + p(4.0), at.1 + p(4.0)), p(12.0), 2.6, faint(*ink, *back), 1.0);
            ring(&mut c, p(6.0));
            blit(dc, r.left, r.top, &c);
            return words(dc, value, f, dpi, faint(*ink, *back), (r.left, r.top, w - p(26.0) as i32, t), DT_RIGHT | DT_END_ELLIPSIS);
        }
        Dress::Hit { title, note, ink, quiet, back } => {
            ring(&mut c, p(6.0));
            blit(dc, r.left, r.top, &c);
            let ink = if now.down { mix(*ink, *back, 0.4) } else { *ink };
            let (top, one) = (r.top + p(4.0) as i32, measure("A", f, dpi, 9999).1);
            words(dc, title, f, dpi, ink, (r.left, top, w, one), DT_LEFT | DT_END_ELLIPSIS);
            return words(dc, note, face(105), dpi, *quiet, (r.left, top + one + p(1.0) as i32, w, measure("A", face(105), dpi, 9999).1), DT_LEFT | DT_PATH_ELLIPSIS);
        }
        Dress::Radio { on, fill, ink, back } => {
            let s = p(16.0);
            let k = if now.down { mix(*fill, *ink, 0.2) } else { *fill };
            c.dot((s / 2.0, ft / 2.0), s / 2.0, k, 1.0);
            if *on {
                c.dot((s / 2.0, ft / 2.0), p(3.0), WHITE, 1.0)
            }
            ring(&mut c, p(5.0));
            blit(dc, r.left, r.top, &c);
            return words(dc, &text(h), f, dpi, faint(*ink, *back), (r.left + p(21.0) as i32, r.top, w - p(21.0) as i32, t), DT_LEFT);
        }
        Dress::Turn { on, fill, knob, back } => {
            let (long, high) = (p(36.0).min(fw), p(16.0).min(ft));
            let at = (fw - long, (ft - high) / 2.0);
            let k = if now.grey { mix(*back, *fill, 0.5) } else { *fill };
            c.block((at.0, at.1, long, high), high / 2.0, k, 1.0);
            let (kw, kh) = (p(21.0), high - p(3.0));
            let x = if *on { at.0 + long - kw - p(1.5) } else { at.0 + p(1.5) };
            c.block((x, at.1 + p(1.5), kw, kh), kh / 2.0, *knob, 1.0);
            ring(&mut c, p(9.0));
        }
    }
    blit(dc, r.left, r.top, &c);
}
/// One row of a list.
fn line(i: &DRAWITEMSTRUCT) {
    let Some((d, f)) = DRESSES.with_borrow(|l| l.get(&(i.hwndItem.0 as isize)).cloned()) else { return };
    let dpi = unsafe { GetDpiForWindow(i.hwndItem) };
    let p = |n: f32| (n * dpi as f32 / 96.0).round() as i32;
    let r = i.rcItem;
    let (w, t, on) = (r.right - r.left, r.bottom - r.top, i.itemState.0 & ODS_SELECTED.0 != 0);
    let mut c = blank(w, t, d.back());
    match &d {
        Dress::Rows { rows, tint, ink, quiet, back, over } => {
            let Some((n, title, note)) = rows.get(i.itemID as usize) else { return };
            if on && unsafe { GetFocus() } == i.hwndItem {
                c.block((0.0, 0.0, w as f32, t as f32), p(6.0) as f32, *over, 1.0)
            }
            blit(i.hDC, r.left, r.top, &c);
            let _ = back;
            let one = p(17.0);
            let top = r.top + if note.is_empty() { (t - one) / 2 } else { p(4.0) };
            words(i.hDC, &n.to_string(), face(110).mono(), dpi, *tint, (r.left, top, p(18.0), one), DT_RIGHT);
            words(i.hDC, title, f, dpi, *ink, (r.left + p(26.0), top, w - p(28.0), one), DT_LEFT | DT_END_ELLIPSIS);
            words(i.hDC, note, face(105), dpi, *quiet, (r.left + p(26.0), top + one, w - p(28.0), p(14.0)), DT_LEFT | DT_PATH_ELLIPSIS);
        }
        Dress::Side { rows, paint } => {
            let Some(g) = rows.get(i.itemID as usize) else { return };
            let ink = if !on { paint.ink } else if paint.chosen == paint.accent { rgb(COLORREF(unsafe { GetSysColor(COLOR_HIGHLIGHTTEXT) })) } else { paint.ink };
            if on {
                c.block((0.0, 0.0, w as f32, t as f32), p(8.0) as f32, paint.chosen, 1.0);
                if i.itemState.0 & ODS_FOCUS.0 != 0 && i.itemState.0 & ODS_NOFOCUSRECT.0 == 0 {
                    c.rounded((0, 0, w, t), p(8.0) as f32, None, Some((paint.accent, p(2.0) as f32)))
                }
            }
            c.sign(g.sign(), (p(10.0) as f32, (t - p(17.0)) as f32 / 2.0), p(17.0) as f32, 2.0, ink, 1.0);
            blit(i.hDC, r.left, r.top, &c);
            words(i.hDC, g.name(), f, dpi, ink, (r.left + p(36.0), r.top, w - p(40.0), t), DT_LEFT);
        }
        _ => {}
    }
}
/// What every window with such parts does with the messages about them. None: Windows is to do what it does.
pub(super) fn drawn(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    unsafe {
        match m {
            WM_ERASEBKGND => return Some(LRESULT(1)),
            WM_PAINT => {
                let s = SHEETS.with_borrow(|l| l.get(&(h.0 as isize)).cloned()).unwrap_or_default();
                lay(h, &s);
            }
            WM_DRAWITEM => {
                let i = &*(l.0 as *const DRAWITEMSTRUCT);
                if i.CtlType == ODT_LISTBOX {
                    if i.itemID != u32::MAX {
                        line(i)
                    }
                } else {
                    let s = i.itemState.0;
                    dress(i.hwndItem, i.hDC, i.rcItem, Now { grey: s & ODS_DISABLED.0 != 0, down: s & ODS_SELECTED.0 != 0, ring: s & ODS_FOCUS.0 != 0 && s & ODS_NOFOCUSRECT.0 == 0 });
                }
                return Some(LRESULT(1));
            }
            WM_NOTIFY => {
                let n = &*(l.0 as *const NMHDR);
                if n.code != NM_CUSTOMDRAW || !DRESSES.with_borrow(|l| matches!(l.get(&(n.hwndFrom.0 as isize)), Some((Dress::Turn { .. } | Dress::Radio { .. }, _)))) {
                    return None;
                }
                let d = &*(l.0 as *const NMCUSTOMDRAW);
                // The first word about it comes before the ground is painted, and what is answered then counts for all of it.
                if [CDDS_PREERASE, CDDS_PREPAINT].contains(&d.dwDrawStage) {
                    let s = d.uItemState.0;
                    let cues = send(n.hwndFrom, WM_QUERYUISTATE, 0, 0) & 1 == 0;
                    dress(n.hwndFrom, d.hdc, d.rc, Now { grey: s & CDIS_DISABLED.0 != 0, down: s & CDIS_SELECTED.0 != 0, ring: cues && s & CDIS_FOCUS.0 != 0 });
                }
                return Some(LRESULT(CDRF_SKIPDEFAULT as _));
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
                let d = DRESSES.with_borrow(|x| x.get(&l.0).map(|d| (d.0.back(), if let Dress::Words { ink, .. } = d.0 { ink } else { WHITE })))?;
                let dc = HDC(w.0 as _);
                SetTextColor(dc, cr(d.1));
                SetBkColor(dc, cr(d.0));
                return Some(LRESULT(brush(d.0).0 as _));
            }
            _ => return None,
        }
    }
    Some(LRESULT(0))
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Words,
    /// One line, with dots when it is too long.
    Line,
    Push,
    Turn,
    Radio,
    /// To type into: hidden like a password, and written from the right.
    Field { hidden: bool, right: bool },
    Rich,
    List,
}
/// What tells one part from another when the page changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Key {
    /// It stays the same window for good, with this number, and is only hidden while it isn't needed.
    Id(i32),
    Slot(Slot),
    /// Any of its kind will do.
    Any,
}
/// What happens when it is used.
#[derive(Clone, Debug, PartialEq, Default)]
pub(super) enum What {
    #[default]
    Nothing,
    Act(pages::Act),
    Menu(String, Vec<(String, Option<pages::Act>)>),
    Slot(Slot),
}
#[derive(Clone, PartialEq)]
pub(super) struct Bit {
    pub key: Key,
    pub kind: Kind,
    pub at: Spot,
    pub text: String,
    pub face: Face,
    pub dress: Dress,
    pub what: What,
    pub grey: bool,
    /// Enter presses it.
    pub main: bool,
    pub hint: String,
    /// Shown while the mouse rests on it.
    pub tip: String,
}
pub(super) fn bit(kind: Kind, at: Spot, text: &str, face: Face, dress: Dress) -> Bit {
    Bit { key: Key::Any, kind, at, text: text.into(), face, dress, what: What::Nothing, grey: false, main: false, hint: String::new(), tip: String::new() }
}
/// A list made elsewhere is drawn like this.
pub(super) fn own(h: HWND, d: Dress, f: Face, dpi: u32) {
    DRESSES.with_borrow_mut(|l| l.insert(h.0 as isize, (d, f)));
    send(h, WM_SETFONT, font(f, dpi).0 as _, 0);
}
/// Puts a picture with clear parts on the screen, in a window that is made for that.
pub(super) fn float(h: HWND, at: (i32, i32), c: &Canvas) {
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let head = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as _, biWidth: c.w as _, biHeight: -(c.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        if let Ok(b) = CreateDIBSection(Some(dc), &head, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, b.into());
            std::slice::from_raw_parts_mut(bits as *mut u32, c.w * c.h).copy_from_slice(&c.px);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as _, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as _, ..Default::default() };
            let _ = UpdateLayeredWindow(h, Some(screen), Some(&POINT { x: at.0, y: at.1 }), Some(&SIZE { cx: c.w as _, cy: c.h as _ }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            SelectObject(dc, old);
            let _ = DeleteObject(b.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
    }
}
/// The parts in one window. What stays the same stays as it is, so nothing flickers and nobody loses the place they type at.
pub(super) struct Board {
    pub h: HWND,
    pub bits: Vec<(Bit, HWND)>,
    /// Those with a number that aren't needed now.
    spare: Vec<(Bit, HWND)>,
    /// A drawn part that tells something while the mouse rests on it.
    pub over: Option<(Spot, String)>,
    /// All that is told that way, and the window that does it.
    tips: Vec<(isize, Spot, String)>,
    teller: HWND,
}
impl Drop for Board {
    fn drop(&mut self) {
        for (_, h) in self.bits.drain(..).chain(self.spare.drain(..)) {
            DRESSES.with_borrow_mut(|l| l.remove(&(h.0 as isize)));
        }
        SHEETS.with_borrow_mut(|l| l.remove(&(self.h.0 as isize)));
    }
}
impl Board {
    pub fn new(h: HWND) -> Board {
        Board { h, bits: vec![], spare: vec![], over: None, tips: vec![], teller: HWND::default() }
    }
    pub fn dpi(&self) -> u32 {
        unsafe { GetDpiForWindow(self.h) }.max(96)
    }
    pub fn sheet<R>(&self, f: impl FnOnce(&mut Sheet) -> R) -> R {
        SHEETS.with_borrow_mut(|l| f(l.entry(self.h.0 as isize).or_default()))
    }
    fn make(&self, b: &Bit) -> Res<HWND> {
        let id = if let Key::Id(i) = b.key { i } else { HERE };
        let tab = WS_TABSTOP.0;
        let (class, style) = match b.kind {
            Kind::Words => (w!("STATIC"), PLAIN | BREAKS | if id == HERE { 0 } else { CLICKS }),
            Kind::Line => (w!("STATIC"), PLAIN | DOTS | ONE_LINE),
            Kind::Push => (w!("BUTTON"), tab | BS_OWNERDRAW as u32),
            Kind::Turn => (w!("BUTTON"), tab | BS_CHECKBOX as u32),
            Kind::Radio => (w!("BUTTON"), tab | BS_RADIOBUTTON as u32),
            Kind::Field { hidden, right } => (w!("EDIT"), tab | ES_AUTOHSCROLL as u32 | if hidden { ES_PASSWORD as u32 } else { 0 } | if right { ES_RIGHT as u32 } else { 0 }),
            Kind::Rich => (w!("RICHEDIT50W"), tab | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL) as u32),
            Kind::List => (w!("LISTBOX"), tab | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32),
        };
        let h = child(self.h, id, class, "", style)?;
        if b.kind == Kind::Rich {
            send(h, EM_SETLIMITTEXT, 0x7ffffffe, 0);
        }
        Ok(h)
    }
    /// Shows these parts, moved up by `top`. The first may take the keyboard first.
    pub fn show(&mut self, new: Vec<Bit>, sheet: Sheet) -> Res<()> {
        let top = sheet.top;
        let dpi = self.dpi();
        let mut old: Vec<Option<(Bit, HWND)>> = self.bits.drain(..).chain(self.spare.drain(..)).map(Some).collect();
        let was: Vec<isize> = old.iter().flatten().map(|o| o.1 .0 as isize).collect();
        let moved = self.sheet(|s| {
            let same = s.shapes == sheet.shapes && s.back == sheet.back && s.top == sheet.top && s.thumb == sheet.thumb;
            *s = Sheet { look: s.look, ..sheet };
            !same
        });
        let mut stirred = moved;
        for b in new {
            let fits = |o: &Option<(Bit, HWND)>| o.as_ref().is_some_and(|(o, _)| o.key == b.key && o.kind == b.kind);
            // One that already says the same is taken first, so what comes in between does not shift them all.
            let i = old.iter().position(|o| fits(o) && (b.key != Key::Any || o.as_ref().is_some_and(|o| o.0.text == b.text && o.0.what == b.what))).or_else(|| old.iter().position(fits));
            let (had, h) = match i.and_then(|i| old[i].take()) {
                Some((o, h)) => (Some(o), h),
                None => (None, self.make(&b)?),
            };
            let before = had.as_ref();
            DRESSES.with_borrow_mut(|l| l.insert(h.0 as isize, (b.dress.clone(), b.face)));
            let mut again = before.is_none_or(|o| o.dress != b.dress);
            if again || before.is_none_or(|o| o.face != b.face) {
                // A box with marked letters brings its own, and would lose their colours.
                if b.kind != Kind::Rich {
                    send(h, WM_SETFONT, font(b.face, dpi).0 as _, 0);
                }
                again = true;
            }
            if !matches!(b.kind, Kind::Rich | Kind::List) && before.is_none_or(|o| o.text != b.text) && text(h) != b.text {
                set(h, &b.text.replace('\n', "\r\n"));
                again = true;
            }
            if before.is_none_or(|o| o.hint != b.hint) && !b.hint.is_empty() {
                let s = HSTRING::from(&b.hint);
                send(h, EM_SETCUEBANNER, 1, s.as_ptr() as _);
            }
            if let Dress::Turn { on, .. } | Dress::Radio { on, .. } = b.dress {
                send(h, BM_SETCHECK, on as _, 0);
            }
            unsafe {
                if IsWindowEnabled(h).as_bool() == b.grey {
                    // The keyboard must not stay on something that can't be used.
                    let _ = EnableWindow(h, !b.grey);
                }
                let r = b.at;
                // Its old picture is not carried along: it would show for a moment in the new place.
                let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOREDRAW;
                if before.is_none_or(|o| o.at != r) || moved || !IsWindowVisible(h).as_bool() {
                    let _ = SetWindowPos(h, None, r.0, r.1 - top, r.2, r.3, how);
                    stirred = true;
                }
                if again {
                    let _ = InvalidateRect(Some(h), None, true);
                }
            }
            self.bits.push((b, h));
        }
        for (b, h) in old.into_iter().flatten() {
            if matches!(b.key, Key::Id(_)) {
                show(h, false);
                self.spare.push((b, h));
            } else {
                DRESSES.with_borrow_mut(|l| l.remove(&(h.0 as isize)));
                unsafe {
                    let _ = DestroyWindow(h);
                }
            }
        }
        if self.bits.iter().map(|b| b.1 .0 as isize).ne(was) {
            for (_, h) in &self.bits {
                unsafe {
                    let _ = SetWindowPos(*h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        if stirred {
            unsafe {
                let _ = RedrawWindow(Some(self.h), None, None, RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
            }
        }
        self.told(top);
        Ok(())
    }
    /// The small words that come up while the mouse rests on something.
    fn told(&mut self, top: i32) {
        // One that can't be pressed gets no mouse, but what it lies on does.
        let mut l: Vec<_> = self.bits.iter().filter(|b| !b.0.tip.is_empty()).map(|(b, h)| (if b.grey { 0 } else { h.0 as isize }, (b.at.0, b.at.1 - top, b.at.2, b.at.3), b.tip.clone())).collect();
        l.extend(self.over.iter().map(|o| (0, o.0, o.1.clone())));
        if l == self.tips {
            return;
        }
        unsafe {
            if !self.teller.is_invalid() {
                let _ = DestroyWindow(self.teller);
            }
            self.teller = if l.is_empty() { HWND::default() } else { CreateWindowExW(WS_EX_TOPMOST, w!("tooltips_class32"), None, WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX), 0, 0, 0, 0, Some(self.h), None, None, None).unwrap_or_default() };
        }
        for (n, (h, r, t)) in l.iter().enumerate().filter(|_| !self.teller.is_invalid()) {
            let mut s: Vec<u16> = t.encode_utf16().chain([0]).collect();
            let i = TTTOOLINFOW {
                cbSize: size_of::<TTTOOLINFOW>() as _,
                uFlags: if *h == 0 { TTF_SUBCLASS } else { TTF_SUBCLASS | TTF_IDISHWND },
                hwnd: self.h,
                uId: if *h == 0 { n } else { *h as _ },
                rect: RECT { left: r.0, top: r.1, right: r.0 + r.2, bottom: r.1 + r.3 },
                lpszText: windows::core::PWSTR(s.as_mut_ptr()),
                ..Default::default()
            };
            send(self.teller, TTM_ADDTOOLW, 0, &i as *const _ as _);
        }
        self.tips = l;
    }
    /// The part with this number, made if it isn't there yet.
    pub fn fixed(&mut self, id: i32, kind: Kind) -> HWND {
        if let Some(b) = self.bits.iter().chain(&self.spare).find(|b| b.0.key == Key::Id(id)) {
            return b.1;
        }
        let b = Bit { key: Key::Id(id), ..bit(kind, (0, 0, 0, 0), "", face(130), Dress::Words { ink: WHITE, back: (0, 0, 0) }) };
        let Ok(h) = self.make(&b) else { return HWND::default() };
        self.spare.push((b, h));
        h
    }
    /// It was moved by hand, so it is put in its place again.
    pub fn loose(&mut self, id: i32) {
        if let Some(b) = self.bits.iter_mut().chain(&mut self.spare).find(|b| b.0.key == Key::Id(id)) {
            b.0.at = (0, 0, 0, 0)
        }
    }
    pub fn at(&self, id: i32) -> HWND {
        self.bits.iter().chain(&self.spare).find(|b| b.0.key == Key::Id(id)).map_or(HWND::default(), |b| b.1)
    }
    pub fn of(&self, h: HWND) -> Option<&Bit> {
        self.bits.iter().find(|b| b.1 == h).map(|b| &b.0)
    }
    /// Only the face, which moves.
    pub fn look(&self, l: Look) {
        let at = self.sheet(|s| {
            s.look = l;
            s.shapes.iter().find_map(|x| if let Shape::Face(r) = x { Some(*r) } else { None })
        });
        if let Some(r) = at {
            unsafe {
                let _ = InvalidateRect(Some(self.h), Some(&RECT { left: r.0, top: r.1, right: r.0 + r.2, bottom: r.1 + r.3 }), false);
            }
        }
    }
}
/// A menu at this part, or at the mouse. Gives back the number of what was chosen. Lines without an answer are grey, those without words part the others.
pub(super) fn choose(owner: HWND, at: Option<HWND>, l: &[(String, bool)], ticked: &dyn Fn(usize) -> bool) -> Option<usize> {
    unsafe {
        let m = CreatePopupMenu().ok()?;
        let mut into = m;
        for (i, (t, ok)) in l.iter().enumerate() {
            // "Voice >" opens what stands behind it, up to a line that says "<".
            if let Some(t) = t.strip_suffix(" >") {
                into = CreatePopupMenu().ok()?;
                let _ = AppendMenuW(m, MF_POPUP, into.0 as usize, &HSTRING::from(t));
                continue;
            } else if t == "<" {
                into = m;
                continue;
            }
            let how = if t.is_empty() { MF_SEPARATOR } else { MF_STRING | if *ok { MF_ENABLED } else { MF_GRAYED } | if ticked(i) { MF_CHECKED } else { MF_UNCHECKED } };
            let _ = AppendMenuW(into, how, i + 1, &HSTRING::from(t.replace('&', "&&")));
        }
        let mut p = POINT::default();
        match at {
            Some(c) => {
                let mut r = RECT::default();
                let _ = GetWindowRect(c, &mut r);
                p = POINT { x: r.left, y: r.bottom };
            }
            None => {
                let _ = GetCursorPos(&mut p);
                // Without this a menu at the icon stays when you click somewhere else.
                let _ = SetForegroundWindow(owner);
            }
        }
        let n = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, owner, None).0;
        let _ = DestroyMenu(m);
        (n as usize).checked_sub(1)
    }
}
