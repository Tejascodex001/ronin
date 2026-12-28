//! The card by the icon: your words, his steps, his answer, the jobs beside it, Yes and No, a list to pick from, and the field to type in. The same as on the Mac, from the top to the bottom.
use super::kit::*;
use super::*;
use crate::art::{Color, Mood, Sign, GREEN, TINT};
use crate::glass::Canvas;
use std::rc::Rc;
use windows::Win32::UI::Controls::EM_POSFROMCHAR;

pub(super) const WIDE: i32 = 330;
/// The window with the words stands this far inside of the rounded shape.
const IN: i32 = 6;
const EDGE: i32 = 24;
const BASE: Color = (19, 20, 23);

/// His colours. Who chose Windows' colours for easy reading gets those.
#[derive(Clone, Copy)]
struct Skin {
    base: Color,
    ink: Color,
    tint: Color,
    green: Color,
    plain: bool,
}
impl Skin {
    fn now() -> Skin {
        if contrast() {
            let p = Paint::plain();
            Skin { base: p.page, ink: p.ink, tint: p.accent, green: p.ink, plain: true }
        } else {
            Skin { base: BASE, ink: WHITE, tint: TINT, green: GREEN, plain: false }
        }
    }
    /// White that lets this much of what is behind it through.
    fn ink(&self, k: f32, back: Color) -> Color {
        if self.plain { self.ink } else { mix(back, self.ink, k) }
    }
    /// A little lighter than the card.
    fn over(&self, k: f32) -> Color {
        if self.plain { self.base } else { mix(self.base, self.ink, k) }
    }
}
/// The rounded shape with its shadow behind the card. Clicks go through it.
pub(super) unsafe fn backdrop() -> Res<HWND> {
    unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, w, l)
    }
    let i = GetModuleHandleW(None).map_err(|_| "Cannot open the panel.")?.into();
    RegisterClassW(&WNDCLASSW { hInstance: i, lpszClassName: w!("RoninShade"), lpfnWndProc: Some(plain), ..Default::default() });
    CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("RoninShade"), None, WS_POPUP, 0, 0, 1, 1, None, None, Some(i), None).map_err(|_| "Cannot open the panel.".into())
}
/// Puts the parts one under the other.
struct Pile {
    dpi: u32,
    skin: Skin,
    y: i32,
    bits: Vec<Bit>,
    shapes: Vec<Shape>,
}
impl Pile {
    fn p(&self, n: i32) -> i32 {
        n * self.dpi as i32 / 96
    }
    fn put(&mut self, id: i32, b: Bit) {
        self.bits.push(Bit { key: Key::Id(id), ..b })
    }
    /// Words in at most so many lines. Gives back how high they are.
    fn say(&mut self, id: i32, t: &str, f: Face, ink: Color, back: Color, (x, y, wide): (i32, i32, i32), lines: i32, head: bool) -> i32 {
        let (t, h) = if lines == 1 { (t.split_whitespace().collect::<Vec<_>>().join(" "), measure("A", f, self.dpi, 9999).1) } else { cut(t, f, self.dpi, wide, lines, head) };
        self.put(id, bit(if lines == 1 { Kind::Line } else { Kind::Words }, (x, y, wide, h), &t, f, Dress::Words { ink, back }));
        h
    }
    fn block(&mut self, at: Spot, round: i32, c: Color) {
        let round = self.p(round);
        if self.skin.plain {
            // Where all is black or white, a line shows what belongs together.
            self.shapes.push(Shape::Block(at, round, self.skin.ink));
            let n = self.p(1).max(1);
            self.shapes.push(Shape::Block((at.0 + n, at.1 + n, at.2 - 2 * n, at.3 - 2 * n), round - n, c));
        } else {
            self.shapes.push(Shape::Block(at, round, c))
        }
    }
}
/// Without the marks for bold and code, which are only drawn in his answer.
fn bare(t: &str) -> String {
    t.replace("**", "").replace('`', "")
}
impl Panel {
    pub(super) fn status(&self) -> String {
        let s = match self.mood() {
            Mood::Listening if self.ears.live => "Listening, hands-free",
            Mood::Listening => "Listening",
            Mood::Thinking => "Thinking",
            Mood::Working => "Working",
            Mood::Speaking => "Speaking",
            Mood::Asking if self.picks() => "Pick one",
            Mood::Asking => "Needs your OK",
            Mood::Idle => "Ronin",
        };
        if self.by.is_empty() || self.by == "Ronin" { s.into() } else { format!("{s} · {}", self.by) }
    }
    /// Fills a box with letters that can be marked, and tells how high they are.
    fn rich(&mut self, id: i32, name: &str, t: &str, wide: i32, back: Color, plain: bool, skin: Skin) -> i32 {
        let h = self.board.fixed(id, Kind::Rich);
        let dpi = self.board.dpi();
        let new = (t.to_string(), wide, dpi, back);
        if self.rich.get(&id).is_none_or(|o| o.0 != new) {
            let first = !self.rich.contains_key(&id);
            if first {
                label(h, name);
            }
            unsafe {
                // A hidden one doesn't take its new width, so it is shown where nobody sees it.
                let _ = if IsWindowVisible(h).as_bool() {
                    SetWindowPos(h, None, 0, 0, wide, 4000, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW)
                } else {
                    SetWindowPos(h, None, -2 * wide, 0, wide, 4000, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW)
                };
            }
            self.board.loose(id);
            let link = if skin.plain { unsafe { GetSysColor(COLOR_HOTLIGHT) } } else { cr(TINT).0 };
            let ink = if plain { skin.ink(0.85, back) } else { skin.ink };
            let things = words::Things { names: &self.things, there: &on_disk };
            let (bytes, spots, n) = words::render(t, cr(ink).0, link, plain, &things);
            if !plain {
                self.spots.replace(spots);
            }
            // While more of it comes in, you keep the place where you read.
            let mut top = POINT::default();
            let grows = self.rich.get(&id).is_some_and(|o| !o.0 .0.is_empty() && t.starts_with(&o.0 .0));
            send(h, EM_GETSCROLLPOS, 0, &mut top as *mut _ as _);
            send(h, EM_SETBKGNDCOLOR, 0, cr(back).0 as _);
            send(h, EM_SETTEXTEX, &SETTEXTEX { flags: 0, codepage: 0 } as *const _ as _, bytes.as_ptr() as _);
            let mut zero = POINT::default();
            send(h, EM_SETSCROLLPOS, 0, &mut zero as *mut _ as _);
            let mut at = POINTL::default();
            send(h, EM_POSFROMCHAR, &mut at as *mut _ as _, n.saturating_sub(1) as _);
            let line = measure("A", if plain { face(120).mono() } else { face(153).bold() }, dpi, 9999).1;
            if grows {
                send(h, EM_SETSCROLLPOS, 0, &mut top as *mut _ as _);
            }
            // One that was never shown still has its lines as in its old width. So they are also counted for the width it gets.
            let page = RECT { left: 0, top: 0, right: wide * 1440 / dpi as i32, bottom: 4000 * 1440 / dpi as i32 };
            let dc = unsafe { GetDC(None) };
            let mut all = FORMATRANGE { hdc: dc, hdcTarget: dc, rc: page, rcPage: page, chrg: CHARRANGE { cpMin: 0, cpMax: -1 } };
            send(h, EM_FORMATRANGE, 0, &mut all as *mut _ as _);
            send(h, EM_FORMATRANGE, 0, 0);
            unsafe { ReleaseDC(None, dc) };
            let high = (at.y + line).min(all.rc.bottom * dpi as i32 / 1440);
            self.rich.insert(id, (new, high.max(line) + 2));
        }
        self.rich[&id].1
    }
    /// A box with letters that is at most this high, and beside it where one is in it when it is longer.
    fn boxed(&mut self, a: &mut Pile, id: i32, (x, y, wide): (i32, i32, i32), tall: i32, most: i32) -> i32 {
        let h = tall.min(most);
        a.put(id, bit(Kind::Rich, (x, y, wide, h), "", face(153), Dress::Words { ink: a.skin.ink, back: a.skin.base }));
        if tall > most {
            let mut top = POINT::default();
            send(self.board.at(id), EM_GETSCROLLPOS, 0, &mut top as *mut _ as _);
            let long = (most * most / tall).max(a.p(20));
            let far = (top.y * (most - long) / (tall - most)).clamp(0, most - long);
            a.shapes.push(Shape::Block((x + wide + a.p(1), y + far, a.p(4), long), a.p(2), a.skin.ink(0.35, a.skin.base)));
        }
        h
    }
    /// Those that fit what was typed to narrow the list down, with their numbers.
    fn matching(&self) -> Vec<(usize, String, String)> {
        let want = self.filter.trim().to_lowercase();
        let Some(q) = &self.question else { return vec![] };
        let line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        q.options.iter().enumerate().filter(|(_, o)| want.is_empty() || format!("{} {}", o.0, o.1).to_lowercase().contains(&want)).map(|(i, o)| (i + 1, line(&o.0), line(&o.1))).collect()
    }
    /// The number of the row the list stands on, or else of its first one.
    pub(super) fn chosen(&self) -> Option<usize> {
        let n = send(self.board.at(PICKS), LB_GETCURSEL, 0, 0).max(0) as usize;
        self.matching().get(n).map(|o| o.0)
    }
    /// The row under the mouse.
    pub(super) fn pointed(&self, at: LPARAM) -> Option<usize> {
        let n = send(self.board.at(PICKS), LB_ITEMFROMPOINT, 0, at.0);
        if n >> 16 != 0 { None } else { self.matching().get(n as usize).map(|o| o.0) }
    }
    /// All of the card as it is now, from the top to the bottom.
    pub(super) fn draw(&mut self) {
        if !self.open {
            return;
        }
        let skin = Skin::now();
        let base = skin.base;
        let dpi = self.board.dpi();
        let mut a = Pile { dpi, skin, y: 0, bits: vec![], shapes: vec![] };
        let p = |n: i32| n * dpi as i32 / 96;
        let (left, wide) = (p(14 - IN), p(WIDE - 28));
        let right = left + wide;
        let gap = p(10);
        a.y = p(14 - IN);
        // The first line: his face, how he is, and what can be clicked.
        let high = p(22);
        a.shapes.push(Shape::Face((left, a.y + p(1), p(20), p(20))));
        let mut end = right;
        let faint = skin.ink(0.5, base);
        end -= p(22);
        let close = Bit { key: Key::Id(CLOSE), ..bit(Kind::Push, (end, a.y, p(22), high), "Close", face(110), Dress::Icon { sign: Sign::Close, ink: faint, back: base, side: 14 }) };
        end -= p(7) + p(24);
        let live = self.ears.live;
        let mic = Bit { key: Key::Id(MIC), ..bit(Kind::Push, (end, a.y, p(24), high), if live { "Turn the microphone off" } else { "Turn the microphone on" }, face(110), Dress::Icon { sign: if live { Sign::Mic } else { Sign::MicOff }, ink: if live { skin.green } else { faint }, back: base, side: 15 }) };
        let stop = self.working.then(|| {
            let w = measure("Stop", face(110).bold(), dpi, 9999).0 + p(32);
            end -= p(7) + w;
            Bit { key: Key::Id(STOP), ..bit(Kind::Push, (end, a.y, w, high), "Stop", face(110).bold(), Dress::Push { fill: skin.over(0.14), ink: skin.ink, back: base, round: p(11), sign: Some(Sign::Stop), menu: false }) }
        });
        self.board.over = None;
        if self.pages.config.overdrive {
            // Black on orange, as a warning. While he works only the flash, to leave room.
            let orange = if skin.plain { skin.ink } else { (255, 159, 10) };
            let (f, black) = (face(100).bold(), if skin.plain { skin.base } else { (0, 0, 0) });
            let (tw, th) = measure("Overdrive", f, dpi, 9999);
            let w = if self.working { p(23) } else { tw + p(12) };
            end -= p(7) + w;
            let h = th + p(4);
            let y = a.y + (high - h) / 2;
            self.board.over = Some(((end, y, w, h), "He asks nothing before he acts. Settings, Safety turns it off.".into()));
            a.shapes.push(Shape::Block((end, y, w, h), h / 2, orange));
            if self.working {
                a.shapes.push(Shape::Sign(Sign::Bolt, (end + (w - p(11)) / 2, y + (h - p(11)) / 2, p(11), p(11)), black));
            } else {
                a.say(FREE, "Overdrive", f, black, orange, (end + p(6), y + p(2), tw + p(2)), 1, false);
            }
        }
        let from = left + p(27);
        let line = measure("A", face(110).bold(), dpi, 9999).1;
        a.say(HEAD, &self.status(), face(110).bold(), skin.ink(0.6, base), base, (from, a.y + (high - line) / 2, end - p(7) - from), 1, false);
        a.bits.extend(stop);
        a.bits.extend([mic, close]);
        a.y += high;
        let place = |a: &Pile| (left, a.y + gap, wide);
        if self.heard.is_empty() && !self.hint.0.is_empty() {
            a.y += gap + a.say(HINT, &self.hint.0, face(120), skin.ink(0.55, base), base, place(&a), 12, false);
        }
        if !self.heard.is_empty() {
            a.y += gap + a.say(HEARD, &self.heard, face(140).bold(), skin.green, base, place(&a), 5, true);
        }
        if !self.you.is_empty() {
            a.y += gap + a.say(YOU, &self.you, face(130), skin.ink(0.6, base), base, place(&a), 4, false);
        }
        if self.pages.config.steps {
            let n = self.steps.len();
            for (i, s) in self.steps[n.saturating_sub(4)..].iter().enumerate() {
                let c = skin.ink(1.0, base);
                let c = if skin.plain { c } else { mix(base, skin.tint, 0.9) };
                let (x, y, w) = place(&a);
                let h = a.say(STEP + i as i32, s, face(110).mono(), c, base, (x + p(16), y, w - p(16)), 1, false);
                a.shapes.push(Shape::Sign(Sign::Right, (x - p(2), y + (h - p(12)) / 2, p(12), p(12)), c));
                a.y += gap + h;
            }
        }
        if !self.answer.trim().is_empty() {
            let t = self.answer.trim().to_string();
            let tall = self.rich(ANSWER, "Answer", &t, wide, base, false, skin);
            let at = place(&a);
            a.y += gap + self.boxed(&mut a, ANSWER, at, tall, p(170));
        }
        // What he found, each to be clicked. Not beside a list to pick from.
        if !self.picks() {
            let high = p(4) * 2 + p(1) + measure("A", face(120).bold(), dpi, 9999).1 + measure("A", face(105), dpi, 9999).1;
            for (i, h) in self.hits.iter().take(HITS).enumerate() {
                let y = a.y + if i == 0 { gap } else { p(2) };
                let note = if h.link.starts_with("http") { crate::address::host(&h.link) } else { h.note.clone() };
                let d = Dress::Hit { title: h.title.clone(), note: note.clone(), ink: skin.ink, quiet: skin.ink(0.5, base), back: base };
                a.put(HIT + i as i32, bit(Kind::Push, (left, y, wide, high), &format!("{}, {note}", h.title), face(120).bold(), d));
                a.y = y + high;
            }
        }
        self.beside_him(&mut a, left, wide);
        let tinted = if skin.plain { base } else { mix(base, skin.tint, 0.14) };
        if self.question.as_ref().is_some_and(|q| q.options.is_empty()) {
            self.asks(&mut a, left, wide, tinted);
        } else if self.question.is_some() {
            self.lets_pick(&mut a, left, wide, tinted);
        }
        if self.typing && !self.picks() {
            let h = p(35);
            let y = a.y + gap;
            let fill = skin.over(0.1);
            a.block((left, y, wide, h), 8, fill);
            a.put(ASK, Bit { hint: self.cue(), ..bit(Kind::Field { hidden: false, right: false }, (left + p(10), y + p(8), wide - p(20), p(19)), &self.draft, face(140), Dress::Words { ink: skin.ink, back: fill }) });
            a.y += gap + h;
        }
        let tall = a.y + p(14 - IN);
        let look = self.look;
        if let Err(e) = self.board.show(a.bits, Sheet { back: base, shapes: a.shapes, look, ..Default::default() }) {
            eprintln!("{e}")
        }
        self.place(tall);
        // Painted at once, so nobody sees it half old and half new.
        unsafe {
            let _ = RedrawWindow(Some(self.h), None, None, RDW_UPDATENOW | RDW_ALLCHILDREN);
        }
    }
    fn beside_him(&mut self, a: &mut Pile, left: i32, wide: i32) {
        let dpi = a.dpi as i32;
        let p = |n: i32| n * dpi / 96;
        let skin = a.skin;
        let back = skin.over(0.07);
        let n = self.sides.len().saturating_sub(SIDES);
        for (i, s) in self.sides[n..].iter().enumerate() {
            let y = a.y + p(if i == 0 { 10 } else { 6 });
            let id = SIDE + 4 * i as i32;
            let tx = left + p(8 + 18);
            let w = wide - p(16 + 18) - if s.on() { p(29) } else { 0 };
            let at = a.shapes.len();
            let mut ty = y + p(8);
            let line = measure("A", face(120).bold(), a.dpi, 9999).1;
            let (sx, sy, one) = (left + p(8), ty + (line - p(12)) / 2, p(12));
            let sign = match s.state {
                State::Waiting => Shape::Sign(Sign::Clock, (sx, sy, one, one), skin.ink(0.5, back)),
                State::Working => Shape::Dotted((sx, sy, one, one), skin.tint),
                State::Done => Shape::Done((sx, sy, one, one), skin.green, back),
                State::Failed => Shape::Warn((sx, sy, one, one), (255, 159, 10), back),
                State::Stopped => Shape::Sign(Sign::Stop, (sx, sy, one, one), skin.ink(0.5, back)),
            };
            ty += a.say(id, &bare(&s.title), face(120).bold(), skin.ink, back, (tx, ty, w), 2, false);
            if s.on() {
                let t = if s.state == State::Waiting { "Waits for its turn" } else if s.text.trim().is_empty() || !self.pages.config.steps { "Thinking" } else { &s.text };
                ty += p(2) + a.say(id + 1, t, face(110), skin.ink(0.55, back), back, (tx, ty + p(2), w), 1, false);
            } else if !s.text.trim().is_empty() {
                // A click shows all of it.
                ty += p(2) + a.say(id + 2, &bare(s.text.trim()), face(125), skin.ink(0.9, back), back, (tx, ty + p(2), w), if s.whole { 30 } else { 3 }, false);
            }
            let h = ty + p(8) - y;
            if s.on() {
                a.put(id + 3, bit(Kind::Push, (left + wide - p(30), y + p(8) + (line - p(20)) / 2, p(22), p(20)), &format!("Stop {}", bare(&s.title)), face(110), Dress::Icon { sign: Sign::Stop, ink: skin.ink(0.7, back), back, side: 12 }));
            }
            a.block((left, y, wide, h), 8, back);
            // The block lies under the sign.
            a.shapes.insert(a.shapes.len(), sign);
            debug_assert!(at < a.shapes.len());
            a.y = y + h;
        }
    }
    fn asks(&mut self, a: &mut Pile, left: i32, wide: i32, back: Color) {
        let dpi = a.dpi as i32;
        let p = |n: i32| n * dpi / 96;
        let skin = a.skin;
        let Some((title, detail)) = self.question.as_ref().map(|q| (q.title.clone(), q.detail.trim().to_string())) else { return };
        let (top, x, w) = (a.y + p(10), left + p(10), wide - p(20));
        let (at, mut y) = (a.shapes.len(), top + p(10));
        y += a.say(TITLE, &title, face(140).bold(), skin.ink, back, (x, y, w), 8, false);
        if !detail.is_empty() {
            let tall = self.rich(DETAIL, "Details", &detail, w, back, true, skin);
            y += p(8) + self.boxed(a, DETAIL, (x, y + p(8), w), tall, p(120));
        }
        y += p(8);
        let h = p(24);
        let mut bx = x;
        for (id, t, fill, ink) in [(YES, "Yes", skin.tint, if skin.plain { rgb(COLORREF(unsafe { GetSysColor(COLOR_HIGHLIGHTTEXT) })) } else { WHITE }), (NO, "No", if skin.plain { Paint::plain().push } else { mix(back, WHITE, 0.18) }, skin.ink)] {
            let bw = measure(t, face(130), a.dpi, 9999).0 + p(24);
            a.put(id, bit(Kind::Push, (bx, y, bw, h), t, face(130), Dress::Push { fill, ink, back, round: p(6), sign: None, menu: false }));
            bx += bw + p(8);
        }
        a.y = y + h + p(10);
        self.under(a, at, (left, top, wide, a.y - top), back);
    }
    fn lets_pick(&mut self, a: &mut Pile, left: i32, wide: i32, back: Color) {
        let dpi = a.dpi as i32;
        let p = |n: i32| n * dpi / 96;
        let skin = a.skin;
        let Some((title, detail, many)) = self.question.as_ref().map(|q| (q.title.clone(), q.detail.trim().to_string(), q.options.len() > 6)) else { return };
        let (top, x, w) = (a.y + p(10), left + p(10), wide - p(20));
        let (at, mut y) = (a.shapes.len(), top + p(10));
        y += a.say(TITLE, &title, face(140).bold(), skin.ink, back, (x, y, w), 8, false) + p(8);
        if !detail.is_empty() {
            y += a.say(MORE, &detail, face(120), skin.ink(0.7, back), back, (x, y, w), 5, false) + p(8);
        }
        if many {
            let (h, fill) = (p(30), if skin.plain { back } else { mix(back, WHITE, 0.1) });
            a.block((x, y, w, h), 7, fill);
            a.put(FILTER, Bit { hint: "Type to narrow down".into(), ..bit(Kind::Field { hidden: false, right: false }, (x + p(9), y + p(6), w - p(18), p(18)), &self.filter, face(130), Dress::Words { ink: skin.ink, back: fill }) });
            y += h + p(8);
        }
        let rows = Rc::new(self.matching());
        let one = p(39);
        let h = (one * rows.len().max(1) as i32).min(p(230));
        let list = self.board.fixed(PICKS, Kind::List);
        a.put(PICKS, bit(Kind::List, (x, y, w, h), "", face(125).bold(), Dress::Rows { rows: rows.clone(), tint: skin.tint, ink: skin.ink, quiet: skin.ink(0.5, back), back, over: mix(back, skin.ink, 0.12) }));
        if self.rows != *rows {
            if self.rows.is_empty() {
                label(list, "List");
            }
            own(list, a.bits.last().unwrap().dress.clone(), face(125).bold(), a.dpi);
            send(list, LB_RESETCONTENT, 0, 0);
            for (n, t, note) in rows.iter() {
                let s = HSTRING::from(format!("{n}   {t}{}{note}", if note.is_empty() { "" } else { "  ·  " }));
                send(list, LB_ADDSTRING, 0, s.as_ptr() as _);
            }
            send(list, LB_SETITEMHEIGHT, 0, one as _);
            send(list, LB_SETCURSEL, 0, 0);
            self.rows = rows.to_vec();
        }
        y += h + p(8);
        y += a.say(TIP, "Click one, or say its name or number.", face(105), skin.ink(0.5, back), back, (x, y, w), 1, false);
        a.y = y + p(10);
        self.under(a, at, (left, top, wide, a.y - top), back);
    }
    /// Lays a block behind what was drawn since then.
    fn under(&self, a: &mut Pile, since: usize, at: Spot, c: Color) {
        let later = a.shapes.split_off(since);
        a.block(at, 10, c);
        a.shapes.extend(later);
    }
    /// The card goes beside the icon, towards the side with more room, and always onto the screen.
    pub(super) fn place(&mut self, tall: i32) {
        let (i, area, d) = self.icon.at();
        let p = |n: i32| n * d / 96;
        // What was measured for a screen with other letters is measured again there.
        let scale = |n: i32| n * d / self.board.dpi() as i32;
        let (w, h) = (p(WIDE), scale(tall) + 2 * p(IN));
        let (mx, my) = ((i.left + i.right) / 2, (i.top + i.bottom) / 2);
        let x = if mx > (area.left + area.right) / 2 { i.right - w } else { i.left };
        let y = if my > (area.top + area.bottom) / 2 { i.top - p(8) - h } else { i.bottom + p(8) };
        let e = p(8);
        let x = x.min(area.right - w - e).max(area.left + e);
        let y = y.min(area.bottom - h - e).max(area.top + e);
        let new = (x, y, w, h);
        if self.at == new && unsafe { IsWindowVisible(self.h) }.as_bool() {
            return;
        }
        let sized = (self.at.2, self.at.3) != (w, h) || !unsafe { IsWindowVisible(self.back) }.as_bool();
        self.at = new;
        unsafe {
            let m = p(EDGE);
            if sized {
                let skin = Skin::now();
                let mut c = Canvas::new(w + 2 * m, h + 2 * m);
                let (mf, wf, hf, r, n) = (m as f32, w as f32, h as f32, p(16) as f32, (d as f32 / 96.0).round().max(1.0));
                c.shadow((mf, mf, wf, hf), r, mf * 0.8, 0.4);
                c.block((mf, mf, wf, hf), r, if skin.plain { skin.ink } else { skin.over(0.1) }, 1.0);
                c.block((mf + n, mf + n, wf - 2.0 * n, hf - 2.0 * n), r - n, skin.base, 1.0);
                float(self.back, (x - m, y - m), &c);
            } else {
                let _ = SetWindowPos(self.back, None, x - m, y - m, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            let _ = SetWindowPos(self.h, None, x + p(IN), y + p(IN), w - 2 * p(IN), h - 2 * p(IN), SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}
