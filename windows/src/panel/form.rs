//! The settings window: the list of the pages at the left, and the page itself in rounded groups, as on the Mac. What stands on a page comes from pages.rs.
use super::*;
use super::kit::*;
use crate::art::{Color, Sign};
use crate::pages::{Group, Mark, Page, Pages, Part, Row, Tone};
use std::rc::Rc;
use windows::Win32::UI::Controls::EM_SETSEL;

/// Messages for the loop in `run`. They come with the part they are about.
pub(super) const CLICK: u32 = WM_APP + 11;
pub(super) const TYPED: u32 = WM_APP + 12;
pub(super) const TURN: u32 = WM_APP + 13;
pub(super) const SHUT: u32 = WM_APP + 14;
/// The thumb at the right was taken (1) or moved, to this height.
pub(super) const DRAG: u32 = WM_APP + 15;
const SIDE: i32 = 2;
const VIEW: i32 = 3;
const PAD: i32 = 20;

struct Lay<'a> {
    dpi: u32,
    paint: &'a Paint,
    left: i32,
    right: i32,
    y: i32,
    back: Color,
    bits: Vec<Bit>,
    shapes: Vec<Shape>,
}
impl Lay<'_> {
    fn p(&self, n: i32) -> i32 {
        n * self.dpi as i32 / 96
    }
    fn tone(&self, t: Tone) -> Color {
        match t {
            Tone::Plain => self.paint.ink,
            Tone::Quiet => self.paint.quiet,
            Tone::Red => self.paint.red,
            Tone::Green => self.paint.green,
            Tone::Orange => self.paint.orange,
        }
    }
    fn say(&mut self, t: &str, f: Face, c: Color, x: i32, y: i32, wide: i32) -> i32 {
        let h = measure(t, f, self.dpi, wide).1;
        self.bits.push(bit(Kind::Words, (x, y, wide, h), t, f, Dress::Words { ink: c, back: self.back }));
        h
    }
    fn wide(&self, t: &str, f: Face) -> i32 {
        measure(t, f, self.dpi, 9999).0
    }
    fn mark(&mut self, m: Mark, tone: Tone, x: i32, mid: i32) {
        let s = self.p(16);
        let at = (x, mid - s / 2, s, s);
        let back = self.back;
        match m {
            Mark::None => {}
            Mark::Dot(t) => {
                let d = self.p(8);
                let c = if t == Tone::Quiet { self.paint.grey } else { self.tone(t) };
                self.shapes.push(Shape::Dot((x, mid - d / 2, d, d), c))
            }
            Mark::Done => self.shapes.push(Shape::Done(at, self.tone(tone), back)),
            Mark::Warn => self.shapes.push(Shape::Warn(at, self.paint.orange, back)),
            Mark::Sign(Sign::Wait) => self.shapes.push(Shape::Dotted(at, self.paint.quiet)),
            Mark::Sign(s) => self.shapes.push(Shape::Sign(s, at, self.paint.quiet)),
        }
    }
    fn room(&self, m: Mark) -> i32 {
        match m {
            Mark::None => 0,
            Mark::Dot(_) => self.p(16),
            _ => self.p(26),
        }
    }
    /// How wide and high a part is. None: as wide as there is room.
    fn size(&self, x: &Part) -> (Option<i32>, i32) {
        let f = face(130);
        match x {
            Part::Switch(..) => (Some(self.p(36)), self.p(18)),
            Part::Radio(_, t, _) => (Some(self.wide(t, f) + self.p(26)), self.p(15)),
            Part::Bar(_) => (Some(self.p(120)), self.p(6)),
            Part::Pick(v, _) => (Some((self.wide(v, f) + self.p(28)).min(self.p(230))), self.p(24)),
            Part::Menu(t, _) => (Some(self.wide(t, f) + self.p(40)), self.p(24)),
            Part::More(..) | Part::Icon(..) => (Some(self.p(24)), self.p(24)),
            Part::Field(..) => (None, self.p(18)),
            Part::Button(t, _) | Part::Main(t, _) => (Some(self.wide(t, f) + self.p(if t == "Back" { 40 } else { 24 })), self.p(24)),
            Part::Link(t, _) => (Some(self.wide(t, f) + self.p(4)), self.p(18)),
            Part::Say(m, t, _) => (Some(self.wide(t, f) + 2 + if *m == Mark::None { 0 } else { self.p(20) }), self.p(18)),
        }
    }
    fn part(&mut self, x: &Part, title: &str, left: bool, at: i32, wide: i32, mid: i32) {
        let f = face(130);
        let back = self.back;
        let p = *self.paint;
        let h = self.size(x).1;
        let r = (at, mid - h / 2, wide, h);
        let push = |t: &str, fill: Color, ink: Color, menu: bool| bit(Kind::Push, r, t, f, Dress::Push { fill, ink, back, round: self.p(6), sign: (t == "Back").then_some(Sign::Left), menu });
        let act = |a: &Option<crate::pages::Act>| a.clone().map_or(What::Nothing, What::Act);
        let b = match x {
            Part::Switch(on, a) => Bit { what: What::Act(a.clone()), ..bit(Kind::Turn, r, title, f, Dress::Turn { on: *on, fill: if !*on { p.off } else if matches!(a, crate::pages::Act::Overdrive(_)) { p.orange } else { p.accent }, knob: p.knob, back }) },
            Part::Radio(on, t, a) => {
                let h = self.p(20);
                Bit { what: What::Act(a.clone()), ..bit(Kind::Radio, (at, mid - h / 2, wide, h), t, f, Dress::Radio { on: *on, fill: if *on { p.accent } else { p.off }, ink: p.ink, back }) }
            }
            Part::Bar(x) => {
                self.shapes.push(Shape::Block(r, h / 2, p.off));
                let n = (wide as f64 * x.clamp(0.0, 1.0)) as i32;
                if n >= h {
                    self.shapes.push(Shape::Block((at, r.1, n, h), h / 2, p.accent))
                }
                return;
            }
            Part::Pick(v, l) => Bit { what: What::Menu(v.clone(), l.clone()), grey: l.is_empty(), ..bit(Kind::Push, r, &if title.is_empty() { v.clone() } else { format!("{title}: {v}") }, f, Dress::Pick { value: v.clone(), ink: p.ink, back, circle: p.push }) },
            Part::Menu(t, l) => Bit { what: What::Menu(String::new(), l.clone()), grey: l.is_empty(), ..push(t, p.push, p.ink, true) },
            Part::More(t, l) => Bit { what: What::Menu(String::new(), l.clone()), ..bit(Kind::Push, r, t, f, Dress::Icon { sign: Sign::Dots, ink: p.quiet, back, side: 17 }) },
            Part::Icon(s, t, a) => Bit { what: act(a), grey: a.is_none(), tip: about(*s, t).into(), ..bit(Kind::Push, r, t, f, Dress::Icon { sign: *s, ink: p.quiet, back, side: 16 }) },
            Part::Button(t, a) => Bit { what: act(a), grey: a.is_none(), tip: if let Some(crate::pages::Act::SignIn(w)) = a { w.opens().into() } else { String::new() }, ..push(t, p.push, p.ink, false) },
            Part::Main(t, a) => Bit { what: act(a), grey: a.is_none(), main: true, ..push(t, p.accent, WHITE, false) },
            Part::Link(t, a) => Bit { what: What::Act(a.clone()), ..bit(Kind::Push, r, t, f, Dress::Link { ink: p.link, back }) },
            Part::Field(s, v, hint) => Bit { key: Key::Slot(*s), what: What::Slot(*s), hint: hint.clone(), ..bit(Kind::Field { hidden: s.hidden(), right: !left }, r, v, f, Dress::Words { ink: p.ink, back }) },
            Part::Say(m, t, c) => {
                let g = if *m == Mark::None { 0 } else { self.p(20) };
                self.mark(*m, Tone::Green, at, mid);
                let c = self.tone(*c);
                self.say(t, f, c, at + g, mid - h / 2, wide - g);
                return;
            }
        };
        self.bits.push(b)
    }
    /// The words of a row: its title, a note and one more line. Only measured without a place. Gives back how high they are.
    fn block(&mut self, r: &Row, x: i32, under: i32, y: i32, wide: i32, put: bool) -> i32 {
        let mut at = y;
        let title = if r.bold { face(130).bold() } else { face(130) };
        let note = face(if r.wide { 120 } else { 110 });
        // A switch says its title itself, so a screen reader reads it once; the letters are still written here.
        for (t, f, c) in [(&r.title, title, self.tone(r.tone)), (&r.note, note, self.paint.quiet), (&r.more, note, self.tone(r.how))] {
            if t.is_empty() {
                continue;
            }
            if at > y {
                at += self.p(2)
            }
            // Under the sign in front of the title, as on the Mac.
            let (x, wide) = if at > y { (under, wide + x - under) } else { (x, wide) };
            at += if put { self.say(t, f, c, x, at, wide) } else { measure(t, f, self.dpi, wide).1 };
        }
        at - y
    }
    fn code(&mut self, r: &Row, code: &(String, String)) {
        let Ok(q) = qrcodegen::QrCode::encode_text(&code.0, qrcodegen::QrCodeEcc::Medium) else { return };
        let side = self.p(150);
        let (x, y) = (self.left, self.y + self.p(10));
        self.shapes.push(Shape::Code((x, y, side, side), Rc::new(q)));
        let (tx, w) = (x + side + self.p(14), self.right - x - side - self.p(14));
        let (ink, quiet) = (self.paint.ink, self.paint.quiet);
        let mut at = y;
        at += self.say(&r.title, face(130), ink, tx, at, w) + self.p(6);
        at += self.say(&r.note, face(120), quiet, tx, at, w) + self.p(4);
        at += self.say(&code.1, face(220).mono(), ink, tx, at, w) + self.p(4);
        at += self.say(&r.more, face(110), quiet, tx, at, w) + self.p(8);
        let mut bx = tx;
        for x in &r.right {
            let (w, h) = self.size(x);
            let w = w.unwrap_or(0);
            self.part(x, "", true, bx, w, at + h / 2);
            bx += w + self.p(8);
            at = at.max(at + h);
        }
        self.y = (y + side).max(at) + self.p(10);
    }
    fn row(&mut self, r: &Row) {
        if let Some(c) = &r.code {
            return self.code(r, c);
        }
        let gap = self.p(8);
        let (mut x, mut end) = (self.left, self.right);
        let top = if r.joined { self.y - self.p(2) } else { self.y + self.p(10) };
        let sizes: Vec<_> = r.right.iter().map(|x| self.size(x)).collect();
        let lefts: Vec<_> = r.left.iter().map(|x| self.size(x)).collect();
        let fixed = |l: &[(Option<i32>, i32)]| l.iter().map(|s| s.0.unwrap_or(0) + gap).sum::<i32>();
        let open = sizes.iter().any(|s| s.0.is_none());
        let fold = if r.fold.is_some() { self.p(16) } else { 0 };
        let from = fold + self.room(r.mark);
        let free = end - x - from - fixed(&sizes) - fixed(&lefts);
        // A field takes what the title leaves, and the title what a button leaves.
        let named = !r.title.is_empty() || !r.note.is_empty() || !r.more.is_empty();
        let words = if !named { 0 } else if open { self.wide(&r.title, face(130)).min(free / 2) + 2 } else { free - self.p(4) };
        let field = (free - words - self.p(4)).max(self.p(60));
        let under = if r.wide { from } else { fold };
        let text = if named { self.block(r, from, under, 0, words.max(self.p(40)), false) } else { 0 };
        let parts = sizes.iter().chain(&lefts).map(|s| s.1).max().unwrap_or(0);
        let high = if r.joined { text.max(parts) } else { text.max(parts - self.p(3)) };
        let mid = top + high / 2;
        // What stands at the right is level with the title, not with all that is under it.
        let line = if !r.level && (r.wide || r.joined || r.title.is_empty() || (r.note.is_empty() && r.more.is_empty())) { mid } else { mid - text / 2 + measure("A", face(130), self.dpi, 9999).1 / 2 };
        if let Some((on, a)) = &r.fold {
            // The whole title opens it, so the button lies over the row up to what stands at the right.
            let s = self.p(12);
            let what = What::Act(a.clone());
            let d = Dress::Icon { sign: if *on { Sign::Down } else { Sign::Right }, ink: self.paint.quiet, back: self.back, side: 12 };
            self.bits.push(Bit { what, ..bit(Kind::Push, (x - self.p(2), mid - s, s + self.p(4), s * 2), &format!("{}{}", if *on { "Close " } else { "Open " }, r.title), face(130), d) });
        }
        self.mark(r.mark, r.tone, x + fold, line);
        let under = x + under;
        x += from;
        if named {
            self.block(r, x, under, mid - text / 2, words.max(self.p(40)), true);
        }
        for (i, part) in r.left.iter().enumerate() {
            let w = lefts[i].0.unwrap_or(field);
            self.part(part, &r.title, true, x, w, line);
            x += w + gap;
        }
        // They stand at the right end, and the keyboard goes through them from the left.
        let wides: Vec<i32> = sizes.iter().map(|s| s.0.unwrap_or(field)).collect();
        end -= wides.iter().map(|w| w + gap).sum::<i32>() - if wides.is_empty() { 0 } else { gap };
        for (part, w) in r.right.iter().zip(wides) {
            self.part(part, &r.title, false, end, w, line);
            end += w + gap;
        }
        self.y = top + high + self.p(10) + if r.joined { 0 } else { self.p(1) };
    }
}
/// What a sign tells while the mouse rests on it: the same ones as on the Mac.
fn about(s: Sign, name: &str) -> &'static str {
    match s {
        Sign::Up => "Ask this one earlier",
        Sign::Stop => "Stop",
        Sign::Play => "Run now",
        Sign::Again => "Resume",
        Sign::Pause => "Pause",
        Sign::Bin if name.starts_with("Delete ") => "Delete",
        _ => "",
    }
}
/// The whole page at this width: its parts, what is drawn behind them, and how high it is.
fn lay(l: &[Group], wide: i32, dpi: u32, paint: &Paint) -> (Vec<Bit>, Vec<Shape>, i32) {
    let p = |n: i32| n * dpi as i32 / 96;
    let (gl, gr) = (p(PAD), wide - p(PAD));
    let mut a = Lay { dpi, paint, left: gl + p(10), right: gr - p(10), y: p(PAD), back: paint.page, bits: vec![], shapes: vec![] };
    for (i, g) in l.iter().enumerate() {
        if i > 0 {
            a.y += p(if g.head.is_empty() { 20 } else { 28 })
        }
        a.back = paint.page;
        if !g.head.is_empty() {
            a.y += a.say(&g.head, face(130).bold(), paint.head, a.left, a.y, a.right - a.left) + p(8);
        }
        if !g.rows.is_empty() {
            let (top, n) = (a.y, a.shapes.len());
            a.back = paint.group;
            for (j, r) in g.rows.iter().enumerate() {
                if j > 0 && !r.joined {
                    a.shapes.push(Shape::Block((a.left, a.y, a.right - a.left, p(1).max(1)), 0, paint.rule));
                }
                a.row(r);
            }
            a.shapes.insert(n, Shape::Block((gl, top, gr - gl, a.y - top), p(12), paint.group));
            a.y += p(if g.foot.is_empty() { 0 } else { 10 });
        }
        if !g.foot.is_empty() {
            a.back = paint.page;
            a.y += a.say(&g.foot, face(120), paint.quiet, a.left, a.y, a.right - a.left);
        }
    }
    let y = a.y + p(PAD);
    (a.bits, a.shapes, y)
}
thread_local!(static MAIN: Cell<isize> = const { Cell::new(0) });
fn tell(m: u32, w: usize, l: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(MAIN.get() as _)), m, WPARAM(w), LPARAM(l));
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND if l.0 != 0 => match (GetDlgCtrlID(HWND(l.0 as _)), (w.0 >> 16) as u32) {
            (SIDE, LBN_SELCHANGE) => tell(TURN, 0, 0),
            (_, EN_CHANGE) => tell(TYPED, l.0 as _, 0),
            (HERE, 0) => tell(CLICK, l.0 as _, 0),
            _ => {}
        },
        WM_CLOSE => tell(SHUT, 0, 0),
        WM_DPICHANGED => {
            fit(h, *(l.0 as *const RECT));
            tell(THEME, 0, 0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => tell(THEME, 0, 0),
        WM_LBUTTONDOWN if GetDlgCtrlID(h) == VIEW => {
            let mut r = RECT::default();
            let _ = GetClientRect(h, &mut r);
            if (l.0 as i16 as i32) > r.right - 14 * GetDpiForWindow(h) as i32 / 96 {
                SetCapture(h);
                tell(DRAG, 1, l.0 >> 16)
            }
        }
        WM_MOUSEMOVE if GetCapture() == h => tell(DRAG, 0, (l.0 >> 16) as i16 as isize),
        WM_LBUTTONUP if GetCapture() == h => {
            let _ = ReleaseCapture();
        }
        _ => return drawn(h, m, w, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
    }
    LRESULT(0)
}
pub(super) struct Book {
    pub h: HWND,
    side: HWND,
    frame: Board,
    board: Board,
    shown: Vec<Group>,
    list: Rc<Vec<Page>>,
    page: Option<Page>,
    paint: Paint,
    dpi: u32,
    top: i32,
    /// Where the thumb was taken, and how far the page was scrolled then.
    held: (i32, i32),
}
impl Drop for Book {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.h);
        }
    }
}
impl Book {
    pub fn open(main: HWND) -> Res<Book> {
        MAIN.set(main.0 as _);
        unsafe {
            let i = GetModuleHandleW(None).map_err(|_| "Cannot open the settings.")?.into();
            // The second time it is there already.
            for class in [w!("RoninSettings"), w!("RoninPage")] {
                RegisterClassW(&WNDCLASSW { hInstance: i, lpszClassName: class, lpfnWndProc: Some(proc), hIcon: LoadIconW(Some(i), PCWSTR(1 as _)).unwrap_or_default(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() });
            }
            let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let h = CreateWindowExW(Default::default(), w!("RoninSettings"), w!("Ronin Settings"), style, CW_USEDEFAULT, 0, 100, 100, None, None, Some(i), None).map_err(|_| "Cannot open the settings.")?;
            let d = GetDpiForWindow(h);
            let px = |n: i32| n * d as i32 / 96;
            let mut r = RECT { right: px(680), bottom: px(500), ..Default::default() };
            let _ = AdjustWindowRectExForDpi(&mut r, style, false, Default::default(), d);
            let (w, t) = (r.right - r.left, r.bottom - r.top);
            let a = work_area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)).unwrap_or(RECT { right: w, bottom: t, ..Default::default() });
            let (x, y) = ((a.left + a.right - w) / 2, (a.top + a.bottom - t) / 2);
            fit(h, RECT { left: x, top: y, right: x + w, bottom: y + t });
            let side = child(h, SIDE, w!("LISTBOX"), "Pages", (WS_TABSTOP | WS_VISIBLE).0 | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32)?;
            let view = CreateWindowExW(WS_EX_CONTROLPARENT, w!("RoninPage"), None, WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, 1, 1, Some(h), Some(HMENU(VIEW as _)), Some(i), None).map_err(|_| "Cannot open the settings.")?;
            Ok(Book { h, side, frame: Board::new(h), board: Board::new(view), shown: vec![], list: Rc::default(), page: None, paint: Paint::now(), dpi: 0, top: 0, held: (0, 0) })
        }
    }
    fn p(&self, n: i32) -> i32 {
        n * self.dpi as i32 / 96
    }
    fn size(&self) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.h, &mut r);
        }
        (r.right, r.bottom)
    }
    /// Shows the page as it is now. `again`: also when nothing on it changed.
    pub fn show(&mut self, p: &Pages, again: bool) -> Res<()> {
        let dpi = unsafe { GetDpiForWindow(self.h) }.max(96);
        let paint = Paint::now();
        let list = p.list();
        let new = again || self.dpi != dpi || self.paint != paint;
        if new || *self.list != list {
            (self.dpi, self.paint, self.list) = (dpi, paint, Rc::new(list));
            self.dress();
        }
        let at = self.list.iter().position(|x| *x == p.page).unwrap_or(0);
        if send(self.side, LB_GETCURSEL, 0, 0) != at as isize {
            send(self.side, LB_SETCURSEL, at, 0);
        }
        if self.page != Some(p.page) {
            (self.page, self.top) = (Some(p.page), 0);
            self.shown.clear();
        }
        let view = p.view();
        if !new && self.shown == view {
            return Ok(());
        }
        self.shown = view;
        self.draw()
    }
    /// The frame: the title bar, the list and the line beside it.
    fn dress(&mut self) {
        let (w, h) = self.size();
        let (p, side) = (self.paint, self.side);
        unsafe {
            let dark = (p.page.0 < 128) as i32;
            let _ = DwmSetWindowAttribute(self.h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
            let _ = MoveWindow(side, self.p(10), self.p(10), self.p(150), self.p(32 * self.list.len() as i32), true);
            let _ = MoveWindow(self.board.h, self.p(171), 0, w - self.p(171), h, true);
        }
        self.frame.sheet(|s| {
            s.back = p.bar;
        });
        let edge = Shape::Block((self.p(170), 0, self.p(1).max(1), h), 0, p.edge);
        self.frame.sheet(|s| s.shapes = vec![edge]);
        own(side, Dress::Side { rows: self.list.clone(), paint: Box::new(p) }, face(130), self.dpi);
        send(side, LB_RESETCONTENT, 0, 0);
        for g in self.list.iter() {
            let s = HSTRING::from(g.name());
            send(side, LB_ADDSTRING, 0, s.as_ptr() as _);
        }
        send(side, LB_SETITEMHEIGHT, 0, self.p(32) as _);
        unsafe {
            let _ = InvalidateRect(Some(self.h), None, true);
        }
    }
    fn draw(&mut self) -> Res<()> {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.board.h, &mut r);
        }
        let (bits, shapes, tall) = lay(&self.shown, r.right, self.dpi, &self.paint);
        self.top = self.top.clamp(0, (tall - r.bottom).max(0));
        let thumb = self.thumb(r.right, r.bottom, tall);
        self.board.show(bits, Sheet { back: self.paint.page, shapes, top: self.top, tall, high: r.bottom, thumb, look: Default::default() })
    }
    fn thumb(&self, w: i32, h: i32, tall: i32) -> Option<(Spot, Color)> {
        let long = (h * h / tall.max(1)).max(self.p(30));
        let edge = self.p(4);
        (tall > h).then(|| ((w - self.p(10), edge + (h - long - 2 * edge) * self.top / (tall - h), self.p(6), long), mix(self.paint.page, self.paint.ink, 0.35)))
    }
    fn to(&mut self, top: i32) {
        let (tall, high) = self.board.sheet(|s| (s.tall, s.high));
        let top = top.clamp(0, (tall - high).max(0));
        let by = self.top - top;
        if by == 0 {
            return;
        }
        self.top = top;
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.board.h, &mut r);
        }
        let thumb = self.thumb(r.right, high, tall);
        self.board.sheet(|s| (s.top, s.thumb) = (top, thumb));
        let strip = RECT { left: r.right - self.p(12), ..r };
        unsafe {
            // With a part given, Windows leaves every line outside of it where it was, and those never come into view.
            ScrollWindowEx(self.board.h, 0, by, None, None, None, None, SW_SCROLLCHILDREN | SW_INVALIDATE | SW_ERASE);
            let _ = InvalidateRect(Some(self.board.h), Some(&strip), false);
            let _ = UpdateWindow(self.board.h);
        }
    }
    /// The wheel was turned by this much.
    pub fn roll(&mut self, by: i32) {
        self.to(self.top - by * self.p(60) / 120)
    }
    pub fn drag(&mut self, taken: bool, y: i32) {
        if taken {
            self.held = (y, self.top)
        }
        let (tall, high) = self.board.sheet(|s| (s.tall, s.high));
        self.to(self.held.1 + (y - self.held.0) * tall / high.max(1))
    }
    /// What has the keyboard comes into view.
    pub fn follow(&mut self) {
        let f = unsafe { GetFocus() };
        if let Some(r) = self.board.of(f).map(|b| b.at) {
            let high = self.board.sheet(|s| s.high);
            let gap = self.p(14);
            if r.1 - gap < self.top {
                self.to(r.1 - gap)
            } else if r.1 + r.3 + gap > self.top + high {
                self.to(r.1 + r.3 + gap - high)
            }
        }
    }
    pub fn owns(&self, h: HWND) -> bool {
        h == self.h || unsafe { IsChild(self.h, h) }.as_bool()
    }
    /// The page that was picked at the left.
    pub fn picked(&self) -> Option<Page> {
        self.list.get(send(self.side, LB_GETCURSEL, 0, 0) as usize).copied()
    }
    pub fn part(&self, h: HWND) -> Option<Bit> {
        self.board.of(h).cloned()
    }
    /// What Enter does, from where the keyboard is.
    pub fn enter(&self) -> Option<HWND> {
        let f = unsafe { GetFocus() };
        match self.board.of(f).map(|b| b.kind) {
            Some(Kind::Push | Kind::Turn | Kind::Radio) => Some(f),
            _ => {
                let mains = || self.board.bits.iter().filter(|b| b.0.main && !b.0.grey);
                // With two of them the one below the field belongs to it.
                let y = self.board.of(f).map_or(0, |b| b.at.1);
                mains().find(|b| b.0.at.1 >= y).or(mains().next()).map(|b| b.1)
            }
        }
    }
    pub fn front(&self) {
        unsafe {
            let _ = ShowWindow(self.h, if IsIconic(self.h).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(self.h);
        }
        if !self.owns(unsafe { GetFocus() }) {
            focus(self.side)
        }
    }
    /// The first field on the page, with what stands in it marked.
    pub fn first(&self) {
        if let Some(b) = self.board.bits.iter().find(|b| matches!(b.0.kind, Kind::Field { .. })) {
            focus(b.1);
            send(b.1, EM_SETSEL, 0, -1);
        }
    }
}
