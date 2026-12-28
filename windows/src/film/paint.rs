//! Paints one picture of the new film after the other: the same places, colours and letters as on the Mac.
//! Everything is mixed as light, not as numbers in a file, because that is how the Mac does it.
use super::{Label, Picture, Plan, Size};
use crate::desk::Res;
use std::{collections::HashMap, sync::LazyLock, thread};

/// Blue first, as Windows has it.
pub type Frame = image::RgbaImage;
type Light = [f32; 3];
/// Letters as Windows draws them: how much of each spot they cover.
pub struct Ink {
    pub size: Size,
    pub cover: Vec<u8>,
}
/// The words, how high the letters are, how bold (400 to 900) and how wide the room is. Each line stands in the middle.
pub type Type<'a> = &'a dyn Fn(&str, f64, i32, u32) -> Res<Ink>;
/// Where the pictures come from: a piece of the plan and the time in its file.
pub trait Reel {
    fn at(&mut self, piece: usize, t: f64) -> Res<&Frame>;
}

static LIGHT: LazyLock<Vec<f32>> = LazyLock::new(|| (0..=255 * 16).map(|i| (i as f32 / 4080.).powf(2.4)).collect());
static BACK: LazyLock<Vec<u8>> = LazyLock::new(|| (0..=4096).map(|i| ((i as f32 / 4096.).powf(2. / 2.4) * 255.).round() as u8).collect());
fn light(v: f32) -> f32 {
    LIGHT[(v * 16. + 0.5) as usize]
}
fn back(v: f32) -> u8 {
    BACK[(v.clamp(0., 1.).sqrt() * 4096. + 0.5) as usize]
}
/// Every row, shared out among the processor's cores.
fn rows<T: Send>(all: &mut [T], wide: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let n = thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    let part = (all.len() / wide).div_ceil(n).max(1);
    thread::scope(|s| {
        for (i, rows) in all.chunks_mut(part * wide).enumerate() {
            let f = &f;
            s.spawn(move || rows.chunks_mut(wide).enumerate().for_each(|(y, row)| f(i * part + y, row)));
        }
    })
}
fn between(a: Light, b: Light, k: f32) -> Light {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k)
}
/// A picture, how much bigger it is drawn, and where its left upper corner comes.
struct Layer<'a> {
    pic: &'a Frame,
    k: f64,
    at: (f64, f64),
}
impl<'a> Layer<'a> {
    fn middle(pic: &'a Frame, k: f64, (w, h): (f64, f64)) -> Self {
        Layer { pic, k, at: ((w - pic.width() as f64 * k) / 2., (h - pic.height() as f64 * k) / 2.) }
    }
    fn spot(&self, x: usize, y: usize) -> Option<Light> {
        let (w, h) = (self.pic.width() as usize, self.pic.height() as usize);
        let (x, y) = ((x as f64 + 0.5 - self.at.0) / self.k, (y as f64 + 0.5 - self.at.1) / self.k);
        if x < 0. || y < 0. || x > w as f64 || y > h as f64 {
            return None;
        }
        let (x, y) = ((x - 0.5).clamp(0., w as f64 - 1.), (y - 0.5).clamp(0., h as f64 - 1.));
        let (a, b) = (x as usize, y as usize);
        let (fx, fy) = (x.fract() as f32, y.fract() as f32);
        let (c, d) = ((a + 1).min(w - 1), (b + 1).min(h - 1));
        let px = self.pic.as_raw();
        let p = |x: usize, y: usize, i: usize| px[(y * w + x) * 4 + i] as f32;
        Some(std::array::from_fn(|i| {
            let (top, low) = (p(a, b, i) * (1. - fx) + p(c, b, i) * fx, p(a, d, i) * (1. - fx) + p(c, d, i) * fx);
            light(top * (1. - fy) + low * fy)
        }))
    }
}
/// Much smaller than it was: every spot counts, or thin lines would flicker.
fn shrunk(pic: &Frame, k: f64) -> Option<Frame> {
    (k < 0.6).then(|| image::imageops::thumbnail(pic, ((pic.width() as f64 * k).round() as u32).max(1), ((pic.height() as f64 * k).round() as u32).max(1)))
}
/// The blurred background. It is worked out very small: nobody can see that in a blur.
struct Soft {
    w: usize,
    h: usize,
    k: f32,
    px: Vec<Light>,
}
impl Soft {
    fn new(pic: &Frame, fill: f64, (w, h): (f64, f64)) -> Self {
        let k = 64. / w;
        let (sw, sh) = (64, (h * k).ceil().max(1.) as usize);
        let small = shrunk(pic, fill * k);
        let from = small.as_ref().unwrap_or(pic);
        let layer = Layer::middle(from, fill * k * pic.width() as f64 / from.width() as f64, (64., h * k));
        let px: Vec<Light> = (0..sw * sh).map(|i| {
            let (x, y) = (i % sw, i / sw);
            layer.spot(x, y).or_else(|| layer.spot(x.clamp(1, sw - 2), y.min(sh.saturating_sub(2)))).unwrap_or_default()
        }).collect();
        // A 28th of the width, as on the Mac.
        let wave: Vec<f32> = (-7..=7).map(|i| (-(i as f32).powi(2) / (2. * (64_f32 / 28.).powi(2))).exp()).collect();
        let sum: f32 = wave.iter().sum();
        let pass = |px: &[Light], step: &dyn Fn(usize, i32) -> usize| -> Vec<Light> {
            (0..px.len()).map(|i| {
                let mut out = [0.; 3];
                for (n, v) in wave.iter().enumerate() {
                    let p = px[step(i, n as i32 - 7)];
                    (0..3).for_each(|c| out[c] += p[c] * v / sum);
                }
                out
            }).collect()
        };
        let px = pass(&px, &|i, d| i / sw * sw + ((i % sw) as i32 + d).clamp(0, sw as i32 - 1) as usize);
        let px = pass(&px, &|i, d| ((i / sw) as i32 + d).clamp(0, sh as i32 - 1) as usize * sw + i % sw);
        Soft { w: sw, h: sh, k: k as f32, px: px.into_iter().map(|p| p.map(|v| (v - 0.12).max(0.))).collect() }
    }
    fn spot(&self, x: usize, y: usize) -> Light {
        let x = ((x as f32 + 0.5) * self.k - 0.5).clamp(0., self.w as f32 - 1.);
        let y = ((y as f32 + 0.5) * self.k - 0.5).clamp(0., self.h as f32 - 1.);
        let (a, b) = (x as usize, y as usize);
        let (c, d) = ((a + 1).min(self.w - 1), (b + 1).min(self.h - 1));
        let p = |x: usize, y: usize| self.px[y * self.w + x];
        between(between(p(a, b), p(c, b), x.fract()), between(p(a, d), p(c, d), x.fract()), y.fract())
    }
}
/// White letters with a dark edge, readable on anything.
struct Words {
    top: i64,
    left: usize,
    size: (usize, usize),
    /// How dark and how white.
    px: Vec<[f32; 2]>,
}
impl Words {
    fn new(l: &Label, (w, h): (f64, f64), draw: Type) -> Res<Self> {
        let tall = w.min(h) * if l.big { 0.105 } else { 0.058 };
        let ink = draw(&l.text, tall, if l.big { 900 } else { 700 }, (w * 0.86) as u32)?;
        let edge = tall * 0.07;
        let r = edge.ceil() as i64;
        let (iw, ih) = (ink.size.0 as i64, ink.size.1 as i64);
        let near: Vec<(i64, i64, f32)> = (-r..=r).flat_map(|y| (-r..=r).map(move |x| (x, y, (edge + 0.5 - ((x * x + y * y) as f64).sqrt()).clamp(0., 1.) as f32))).filter(|n| n.2 > 0.).collect();
        let (pw, ph) = (iw + 2 * r, ih + 2 * r);
        let cover = |x: i64, y: i64| if (0..iw).contains(&x) && (0..ih).contains(&y) { ink.cover[(y * iw + x) as usize] as f32 / 255. } else { 0. };
        let mut px = vec![[0_f32; 2]; (pw * ph) as usize];
        rows(&mut px, pw as usize, |y, row| {
            for (x, p) in row.iter_mut().enumerate() {
                let (x, y) = (x as i64 - r, y as i64 - r);
                let dark = near.iter().fold(0_f32, |a, n| a.max(cover(x + n.0, y + n.1) * n.2));
                *p = [dark * 0.85, cover(x, y)];
            }
        });
        // With a little room above and below, counted from the lower edge like on the Mac.
        let room = ih as f64 + tall * 0.6;
        let up = if l.place.starts_with('t') { h * 0.92 - room } else if l.place.starts_with('m') || l.place.is_empty() && l.big { (h - room) / 2. } else { h * if h > w { 0.16 } else { 0.06 } };
        Ok(Words { top: (h - up - room + tall * 0.3) as i64 - r, left: ((w - pw as f64) / 2.).max(0.) as usize, size: (pw as usize, ph as usize), px })
    }
    fn draw(&self, y: usize, row: &mut [Light]) {
        let line = y as i64 - self.top;
        if line < 0 || line >= self.size.1 as i64 {
            return;
        }
        let from = line as usize * self.size.0;
        for (p, [dark, white]) in row[self.left..].iter_mut().zip(&self.px[from..from + self.size.0]) {
            if *dark > 0. {
                *p = between(between(*p, [0.; 3], *dark), [1.; 3], *white)
            }
        }
    }
}
/// What `warmth` does to blue, green and red: measured on the Mac at its two ends.
fn warm(w: f32) -> [Light; 3] {
    // For red, green and blue light: how much of it goes into red, green and blue.
    const A: [Light; 3] = [[0.0598, -0.0059, -0.0073], [0.0792, -0.0219, -0.0239], [0.0189, 0.0150, -0.2925]];
    const B: [Light; 3] = [[-0.0163, 0.0019, 0.0029], [-0.0263, 0.0107, 0.0097], [-0.0072, -0.0062, 0.1218]];
    std::array::from_fn(|out| std::array::from_fn(|from| {
        let (o, f) = (2 - out, 2 - from);
        (o == f) as u8 as f32 + A[f][o] * w + B[f][o] * w * w
    }))
}
pub struct Painter<'a> {
    plan: &'a Plan,
    draw: Type<'a>,
    light: Vec<Light>,
    /// For pictures that stand still, once: made smaller, and their background.
    stills: HashMap<usize, (Option<Frame>, Option<Soft>)>,
    drawn: HashMap<usize, Words>,
}
impl<'a> Painter<'a> {
    pub fn new(plan: &'a Plan, draw: Type<'a>) -> Self {
        Painter { plan, draw, light: vec![[0.; 3]; (plan.size.0 * plan.size.1) as usize], stills: HashMap::new(), drawn: HashMap::new() }
    }
    pub fn picture(&mut self, t: f64, reel: &mut dyn Reel) -> Res<Frame> {
        let p = self.plan;
        let wide = p.size.0 as usize;
        let size = (p.size.0 as f64, p.size.1 as f64);
        let on: Vec<usize> = (0..p.pieces.len()).filter(|&i| t >= p.pieces[i].at - 0.0005 && t < p.pieces[i].end() + 0.0005).collect();
        self.drawn.retain(|i, _| t < p.labels[*i].to);
        for (i, l) in p.labels.iter().enumerate().filter(|(_, l)| t >= l.from && t < l.to && !l.text.trim().is_empty()) {
            if !self.drawn.contains_key(&i) {
                self.drawn.insert(i, Words::new(l, size, self.draw)?);
            }
        }
        let fade = if p.fade > 0. { (t / p.fade).min((p.long - t) / p.fade).clamp(0., 1.) as f32 } else { 1. };
        let [bright, contrast, colour, warmth] = p.colour.map(|v| v as f32);
        let plain = self.drawn.is_empty() && fade == 1. && p.colour == [0., 1., 1., 0.];
        self.light.fill([0.; 3]);
        for (n, &i) in on.iter().enumerate() {
            let x = &p.pieces[i];
            let still = p.files[x.file].seconds == 0.;
            let frame = reel.at(i, x.from + (t - x.at).clamp(0., x.long()) * x.speed)?;
            let e = (frame.width() as f64, frame.height() as f64);
            let (fill, fits) = ((size.0 / e.0).max(size.1 / e.1), (size.0 / e.0).min(size.1 / e.1));
            let whole = p.fit.is_empty() && still && fill > fits * 1.25;
            let soft = p.fit.starts_with("bl") || whole;
            let near = if p.drift && still { 1. + 0.08 * ((t - x.at) / x.long()).clamp(0., 1.) } else { 1. };
            let k = if soft || p.fit.starts_with("ba") { fits } else { fill } * near;
            let a = if x.melt > 0. && n > 0 { ((t - x.at) / x.melt).clamp(0., 1.) as f32 } else { 1. };
            if plain && on.len() == 1 && frame.dimensions() == p.size && k == 1. {
                return Ok(frame.clone());
            }
            let behind = soft && fill > fits * 1.01;
            let made;
            let (small, blur) = if still {
                let kept = self.stills.entry(x.file).or_insert_with(|| (shrunk(frame, if p.drift { k / near * 1.08 } else { k }), behind.then(|| Soft::new(frame, fill, size))));
                (kept.0.as_ref(), kept.1.as_ref())
            } else {
                made = (shrunk(frame, k), behind.then(|| Soft::new(frame, fill, size)));
                (made.0.as_ref(), made.1.as_ref())
            };
            let from = small.unwrap_or(frame);
            let layer = Layer::middle(from, k * e.0 / from.width() as f64, size);
            rows(&mut self.light, wide, |y, row| {
                for (x, p) in row.iter_mut().enumerate() {
                    if let Some(v) = layer.spot(x, y).or_else(|| blur.map(|b| b.spot(x, y))) {
                        *p = if a < 1. { between(*p, v, a) } else { v }
                    }
                }
            });
        }
        let heat = (warmth != 0.).then(|| warm(warmth));
        let (light, drawn) = (&self.light, &self.drawn);
        let mut out = vec![0; self.light.len() * 4];
        rows(&mut out, wide * 4, |y, line| {
            let mut row = light[y * wide..(y + 1) * wide].to_vec();
            if colour != 1. || contrast != 1. || bright != 0. {
                for p in &mut row {
                    let grey = p[0] * 0.0722 + p[1] * 0.7152 + p[2] * 0.2126;
                    *p = p.map(|v| (grey + (v - grey) * colour - 0.5) * contrast + 0.5 + bright);
                }
            }
            if let Some(m) = &heat {
                row.iter_mut().for_each(|p| *p = m.map(|m| m[0] * p[0] + m[1] * p[1] + m[2] * p[2]))
            }
            drawn.values().for_each(|w| w.draw(y, &mut row));
            for (p, v) in line.chunks_exact_mut(4).zip(&row) {
                p.copy_from_slice(&[back(v[0] * fade), back(v[1] * fade), back(v[2] * fade), 255])
            }
        });
        Frame::from_raw(p.size.0, p.size.1, out).ok_or("I couldn't paint that picture.".into())
    }
}
/// As video files keep pictures: how bright each spot is, then the colour of every four together.
pub fn packed(f: &Frame) -> Vec<u8> {
    let (w, h) = (f.width() as usize & !1, f.height() as usize & !1);
    let (px, row) = (f.as_raw(), f.width() as usize * 4);
    let mut out = vec![0; w * h * 3 / 2];
    let (bright, colour) = out.split_at_mut(w * h);
    rows(bright, w, |y, line| {
        for (v, p) in line.iter_mut().zip(px[y * row..].chunks_exact(4)) {
            *v = ((p[2] as i32 * 11966 + p[1] as i32 * 40254 + p[0] as i32 * 4064 + (16 << 16) + 32768) >> 16) as u8
        }
    });
    rows(colour, w, |y, line| {
        for (x, v) in line.chunks_exact_mut(2).enumerate() {
            let at = y * 2 * row + x * 8;
            let [b, g, r]: [i32; 3] = std::array::from_fn(|c| [at, at + 4, at + row, at + row + 4].iter().map(|i| px[i + c] as i32).sum());
            v[0] = ((-6596 * r - 22188 * g + 28784 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
            v[1] = ((28784 * r - 26145 * g - 2639 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
        }
    });
    out
}
/// How a film wrote its colours down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    /// The parts red and blue have in the brightness.
    pub red: f32,
    pub blue: f32,
    /// From 0 to 255 instead of 16 to 235.
    pub full: bool,
}
/// The other way round: a picture out of NV12, `wide` bytes from line to line and `tall` lines until the colours begin.
pub fn unpacked(b: &[u8], wide: usize, tall: usize, (w, h): Size, c: Paper) -> Option<Frame> {
    let row = w as usize * 4;
    if w == 0 || h == 0 || w as usize > wide || h as usize > tall || b.len() < wide * (tall + tall / 2) {
        return None;
    }
    let one = |v: f32| (v * 65536.).round() as i32;
    let (k, low, k2) = if c.full { (1., 0, 1.) } else { (255. / 219., 16, 255. / 224.) };
    let green = 1. - c.red - c.blue;
    let bright = one(k);
    let (rv, bu) = (one(2. * (1. - c.red) * k2), one(2. * (1. - c.blue) * k2));
    let (gv, gu) = (one(-2. * (1. - c.red) * c.red / green * k2), one(-2. * (1. - c.blue) * c.blue / green * k2));
    let colours = &b[wide * tall..];
    let mut out = vec![255; row * h as usize];
    rows(&mut out, row, |y, line| {
        let light = &b[y * wide..];
        let tint = &colours[(y / 2).min((tall / 2).saturating_sub(1)) * wide..];
        for (x, p) in line.chunks_exact_mut(4).enumerate() {
            let (i, l) = (x & !1, (light[x] as i32 - low) * bright + 32768);
            // Between two spots of colour lies the middle of both.
            let next = if x & 1 == 1 && x + 1 < w as usize { i + 2 } else { i };
            let at = |n: usize| (tint[i + n] as i32 + tint[next + n] as i32 - 256) / 2;
            let (u, v) = (at(0), at(1));
            p[0] = ((l + bu * u) >> 16).clamp(0, 255) as u8;
            p[1] = ((l + gu * u + gv * v) >> 16).clamp(0, 255) as u8;
            p[2] = ((l + rv * v) >> 16).clamp(0, 255) as u8;
        }
    });
    Frame::from_raw(w, h, out)
}
/// All moments on one page, four side by side, with their times.
pub fn sheet(l: &[Picture], draw: Type) -> Res<Frame> {
    const WIDE: usize = 280;
    let h = l.iter().map(|p| p.size.1 as usize * 272 / p.size.0.max(1) as usize).max().unwrap_or(160) + 30;
    let w = WIDE * 4;
    let mut px = [26, 26, 26, 255].repeat(w * h * l.len().div_ceil(4));
    for (i, p) in l.iter().enumerate() {
        let (left, top) = (i % 4 * WIDE + 4, i / 4 * h);
        let words = draw(&p.name, 16., 600, 0)?;
        for y in 0..(words.size.1 as usize).min(26) {
            for x in 0..(words.size.0 as usize).min(272) {
                let (at, a) = (((top + 2 + y) * w + left + x) * 4, words.cover[y * words.size.0 as usize + x] as u32);
                px[at..at + 3].iter_mut().for_each(|v| *v = ((*v as u32 * (255 - a) + 255 * a) / 255) as u8);
            }
        }
        for y in 0..(p.size.1 as usize).min(h - 30) {
            let n = p.size.0.min(272) as usize * 4;
            let (at, from) = (((top + 26 + y) * w + left) * 4, y * p.size.0 as usize * 4);
            px[at..at + n].copy_from_slice(&p.pixels[from..from + n]);
        }
    }
    Frame::from_raw(w as _, (px.len() / w / 4) as _, px).ok_or("I can't show the pictures here.".into())
}
