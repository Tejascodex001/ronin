//! Ronin's face, his round icon and the small signs in the panel and the settings, the same as on the Mac. Only the shapes, so they can be looked at on any computer.
//! The line icons are from Lucide, see NOTICES.md. Apple's own may only be used on Apple's computers.
use crate::glass::Canvas;

pub type Color = (u8, u8, u8);
type Spot = (f32, f32);
type Lines = Vec<Vec<Spot>>;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Mood {
    #[default]
    Idle,
    /// The microphone is on and he waits for you.
    Listening,
    Thinking,
    Working,
    Speaking,
    Asking,
}
pub const GREEN: Color = (92, 230, 140);
pub const TINT: Color = (115, 184, 255);
const STRAW: Color = (233, 227, 218);
impl Mood {
    pub fn color(self) -> Color {
        match self {
            Mood::Idle => (255, 255, 255),
            Mood::Listening => GREEN,
            Mood::Thinking => (189, 158, 255),
            Mood::Working => TINT,
            Mood::Speaking => (89, 230, 235),
            Mood::Asking => (255, 194, 77),
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Mood::Idle => "resting",
            Mood::Listening => "listening",
            Mood::Thinking => "thinking",
            Mood::Working => "working",
            Mood::Speaking => "speaking",
            Mood::Asking => "waiting for your answer",
        }
    }
}
/// How he looks at one moment.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Look {
    pub mood: Mood,
    /// A job was just finished: he looks pleased for a moment.
    pub glad: bool,
    /// How loud you or he is, up to 1.
    pub level: f32,
    /// Seconds, for what moves.
    pub t: f32,
    /// You asked Windows for no movement.
    pub still: bool,
}
macro_rules! signs {
    ($($name:ident = $path:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub enum Sign { $($name,)* }
        impl Sign {
            #[cfg(test)]
            const ALL: &'static [Sign] = &[$(Sign::$name,)*];
            fn path(self) -> &'static str { match self { $(Sign::$name => $path,)* } }
        }
    };
}
signs! {
    Sparkles = "M 9.94 15.5 C 9.76 14.8 9.2 14.24 8.5 14.06 L 2.37 12.48 C 2.15 12.42 2 12.22 2 12 C 2 11.78 2.15 11.58 2.36 11.52 L 8.5 9.94 C 9.2 9.75 9.75 9.2 9.94 8.5 L 11.52 2.37 C 11.58 2.15 11.78 2 12 2 C 12.22 2 12.42 2.15 12.48 2.37 L 14.06 8.5 C 14.24 9.2 14.8 9.76 15.5 9.94 L 21.63 11.52 C 21.85 11.58 22 11.78 22 12 C 22 12.22 21.85 12.42 21.63 12.48 L 15.5 14.06 C 14.8 14.24 14.24 14.8 14.06 15.5 L 12.48 21.63 C 12.42 21.85 12.22 22 12 22 C 11.78 22 11.58 21.85 11.52 21.63 L 9.94 15.5 M 20 3 L 20 7 M 22 5 L 18 5 M 4 17 L 4 19 M 5 18 L 3 18",
    Gear = "M 12.22 2 L 11.78 2 C 10.68 2 9.78 2.9 9.78 4 L 9.78 4.18 C 9.78 4.89 9.4 5.55 8.78 5.91 L 8.35 6.16 C 7.73 6.52 6.97 6.52 6.35 6.16 L 6.2 6.08 C 5.24 5.53 4.02 5.86 3.47 6.81 L 3.25 7.19 C 2.7 8.15 3.03 9.37 3.98 9.92 L 4.13 10.02 C 4.75 10.38 5.13 11.03 5.13 11.74 L 5.13 12.25 C 5.13 12.97 4.75 13.63 4.13 13.99 L 3.98 14.08 C 3.03 14.63 2.7 15.85 3.25 16.81 L 3.47 17.19 C 4.02 18.14 5.24 18.47 6.2 17.92 L 6.35 17.84 C 6.97 17.48 7.73 17.48 8.35 17.84 L 8.78 18.09 C 9.4 18.45 9.78 19.11 9.78 19.82 L 9.78 20 C 9.78 21.1 10.68 22 11.78 22 L 12.22 22 C 13.32 22 14.22 21.1 14.22 20 L 14.22 19.82 C 14.22 19.11 14.6 18.45 15.22 18.09 L 15.65 17.84 C 16.27 17.48 17.03 17.48 17.65 17.84 L 17.8 17.92 C 18.76 18.47 19.98 18.14 20.53 17.19 L 20.75 16.8 C 21.3 15.84 20.97 14.62 20.02 14.07 L 19.87 13.99 C 19.25 13.63 18.87 12.97 18.87 12.25 L 18.87 11.75 C 18.87 11.03 19.25 10.37 19.87 10.01 L 20.02 9.92 C 20.97 9.37 21.3 8.15 20.75 7.19 L 20.53 6.81 C 19.98 5.86 18.76 5.53 17.8 6.08 L 17.65 6.16 C 17.03 6.52 16.27 6.52 15.65 6.16 L 15.22 5.91 C 14.6 5.55 14.22 4.89 14.22 4.18 L 14.22 4 C 14.22 2.9 13.32 2 12.22 2 L 12.22 2 M 9 12 C 9 13.66 10.34 15 12 15 C 13.66 15 15 13.66 15 12 C 15 10.34 13.66 9 12 9 C 10.34 9 9 10.34 9 12",
    Brain = "M 12 5 C 12 3.91 11.42 2.91 10.47 2.37 C 9.52 1.84 8.35 1.87 7.43 2.44 C 6.5 3.01 5.95 4.04 6 5.12 C 4.81 5.43 3.83 6.27 3.33 7.39 C 2.84 8.52 2.89 9.81 3.48 10.89 C 2.45 11.73 1.9 13.02 2.01 14.34 C 2.12 15.65 2.88 16.83 4.03 17.48 C 3.84 18.96 4.49 20.42 5.71 21.28 C 6.93 22.13 8.53 22.23 9.85 21.54 C 11.17 20.86 12 19.49 12 18 L 12 5 M 12 5 C 12 3.91 12.58 2.91 13.53 2.37 C 14.48 1.84 15.65 1.87 16.57 2.44 C 17.5 3.01 18.05 4.04 18 5.12 C 19.19 5.43 20.17 6.27 20.67 7.39 C 21.16 8.52 21.11 9.81 20.52 10.9 C 21.55 11.73 22.1 13.02 21.99 14.34 C 21.88 15.65 21.12 16.83 19.97 17.48 C 20.16 18.96 19.51 20.42 18.29 21.28 C 17.07 22.13 15.47 22.23 14.15 21.54 C 12.83 20.86 12 19.49 12 18 L 12 5 M 15 13 C 13.28 12.4 12.1 10.82 12 9 C 11.9 10.82 10.72 12.4 9 13 M 17.6 6.5 C 17.84 6.08 17.98 5.61 18 5.12 M 6 5.12 C 6.02 5.61 6.16 6.08 6.4 6.5 M 3.48 10.9 C 3.66 10.75 3.86 10.61 4.06 10.5 M 19.94 10.5 C 20.14 10.61 20.34 10.75 20.52 10.9 M 6 18 C 5.31 18 4.63 17.82 4.03 17.48 M 19.97 17.48 C 19.37 17.82 18.69 18 18 18",
    Phone = "M 7 2 L 17 2 C 18.1 2 19 2.9 19 4 L 19 20 C 19 21.1 18.1 22 17 22 L 7 22 C 5.9 22 5 21.1 5 20 L 5 4 C 5 2.9 5.9 2 7 2 M 12 18 L 12.01 18",
    Hand = "M 18 11 L 18 6 C 18 4.9 17.1 4 16 4 C 14.9 4 14 4.9 14 6 M 14 10 L 14 4 C 14 2.9 13.1 2 12 2 C 10.9 2 10 2.9 10 4 L 10 6 M 10 10.5 L 10 6 C 10 4.9 9.1 4 8 4 C 6.9 4 6 4.9 6 6 L 6 14 M 18 8 C 18 6.9 18.9 6 20 6 C 21.1 6 22 6.9 22 8 L 22 14 C 22 18.42 18.42 22 14 22 L 12 22 C 9.2 22 7.5 21.14 6.01 19.66 L 2.41 16.06 C 1.7 15.27 1.73 14.06 2.48 13.3 C 3.24 12.55 4.45 12.52 5.24 13.24 L 7 15",
    Wave = "M 2 10 L 2 13 M 6 6 L 6 17 M 10 3 L 10 21 M 14 8 L 14 15 M 18 5 L 18 18 M 22 10 L 22 13",
    Letters = "M 4 19.5 L 4 4.5 C 4 3.12 5.12 2 6.5 2 L 19 2 C 19.55 2 20 2.45 20 3 L 20 21 C 20 21.55 19.55 22 19 22 L 6.5 22 C 5.12 22 4 20.88 4 19.5 C 4 18.12 5.12 17 6.5 17 L 20 17 M 8 13 L 12 6 L 16 13 M 9.1 11 L 14.8 11",
    Code = "M 18 16 L 22 12 L 18 8 M 6 8 L 2 12 L 6 16 M 14.5 4 L 9.5 20",
    Clock = "M 21 7.5 L 21 6 C 21 4.9 20.1 4 19 4 L 5 4 C 3.9 4 3 4.9 3 6 L 3 20 C 3 21.1 3.9 22 5 22 L 8.5 22 M 16 2 L 16 6 M 8 2 L 8 6 M 3 10 L 8 10 M 17.5 17.5 L 16 16.3 L 16 14 M 10 16 C 10 19.31 12.69 22 16 22 C 19.31 22 22 19.31 22 16 C 22 12.69 19.31 10 16 10 C 12.69 10 10 12.69 10 16",
    Link = "M 10 13 C 10.87 14.16 12.2 14.89 13.65 14.99 C 15.09 15.1 16.51 14.57 17.54 13.54 L 20.54 10.54 C 22.43 8.58 22.41 5.46 20.48 3.53 C 18.55 1.6 15.43 1.58 13.47 3.47 L 11.75 5.18 M 14 11 C 13.13 9.84 11.8 9.11 10.35 9.01 C 8.91 8.9 7.49 9.43 6.46 10.46 L 3.46 13.46 C 1.57 15.42 1.59 18.54 3.52 20.47 C 5.45 22.4 8.57 22.42 10.53 20.53 L 12.24 18.82",
    Book = "M 4 19.5 L 4 4.5 C 4 3.12 5.12 2 6.5 2 L 19 2 C 19.55 2 20 2.45 20 3 L 20 21 C 20 21.55 19.55 22 19 22 L 6.5 22 C 5.12 22 4 20.88 4 19.5 C 4 18.12 5.12 17 6.5 17 L 20 17",
    Mic = "M 12 2 C 10.34 2 9 3.34 9 5 L 9 12 C 9 13.66 10.34 15 12 15 C 13.66 15 15 13.66 15 12 L 15 5 C 15 3.34 13.66 2 12 2 L 12 2 M 19 10 L 19 12 C 19 15.87 15.87 19 12 19 C 8.13 19 5 15.87 5 12 L 5 10 M 12 19 L 12 22",
    MicOff = "M 2 2 L 22 22 M 18.89 13.23 C 18.96 12.82 19 12.41 19 12 L 19 10 M 5 10 L 5 12 C 4.96 14.86 6.66 17.46 9.31 18.56 C 11.95 19.66 15 19.05 17 17 M 15 9.34 L 15 5 C 14.99 3.61 14.03 2.41 12.68 2.1 C 11.33 1.78 9.94 2.43 9.32 3.67 M 9 9 L 9 12 C 9 13.21 9.73 14.31 10.85 14.77 C 11.97 15.23 13.26 14.98 14.12 14.12 M 12 19 L 12 22",
    Close = "M 18 6 L 6 18 M 6 6 L 18 18",
    Bin = "M 3 6 L 21 6 M 19 6 L 19 20 C 19 21 18 22 17 22 L 7 22 C 6 22 5 21 5 20 L 5 6 M 8 6 L 8 4 C 8 3 9 2 10 2 L 14 2 C 15 2 16 3 16 4 L 16 6 M 10 11 L 10 17 M 14 11 L 14 17",
    Dots = "M 2 12 C 2 17.52 6.48 22 12 22 C 17.52 22 22 17.52 22 12 C 22 6.48 17.52 2 12 2 C 6.48 2 2 6.48 2 12 M 7.6 12 L 7.61 12 M 12 12 L 12.01 12 M 16.4 12 L 16.41 12",
    Pause = "M 8 5 L 8 19 M 16 5 L 16 19",
    Stop = "M 6 6 L 18 6 L 18 18 L 6 18 L 6 6 L 6 6",
    Ring = "M 2 12 C 2 17.52 6.48 22 12 22 C 17.52 22 22 17.52 22 12 C 22 6.48 17.52 2 12 2 C 6.48 2 2 6.48 2 12",
    Play = "M 6 3 L 20 12 L 6 21 L 6 3 L 6 3",
    Right = "M 9 18 L 15 12 L 9 6",
    Left = "M 15 18 L 9 12 L 15 6",
    Down = "M 6 9 L 12 15 L 18 9",
    Pick = "M 7 15 L 12 20 L 17 15 M 7 9 L 12 4 L 17 9",
    Again = "M 21 12 C 21 16.97 16.97 21 12 21 C 7.03 21 3 16.97 3 12 C 3 7.03 7.03 3 12 3 C 14.52 3 16.93 4 18.74 5.74 L 21 8 M 21 3 L 21 8 L 16 8",
    Wait = "M 2 12 C 2 17.52 6.48 22 12 22 C 17.52 22 22 17.52 22 12 C 22 6.48 17.52 2 12 2 C 6.48 2 2 6.48 2 12 M 12 6 L 12 12 L 16 14",
    Up = "M 5 12 L 12 5 L 19 12 M 12 19 L 12 5",
    Bolt = "M 13 2 L 3 14 L 12 14 L 11 22 L 21 10 L 12 10 L 13 2",
    Info = "M 2 12 C 2 17.52 6.48 22 12 22 C 17.52 22 22 17.52 22 12 C 22 6.48 17.52 2 12 2 C 6.48 2 2 6.48 2 12 M 12 16 L 12 12 M 12 8 L 12.01 8",
    Tick = "M 20 6 L 9 17 L 4 12",
    Warn = "M 21.73 18 L 13.73 4 C 13.37 3.37 12.71 2.99 11.99 2.99 C 11.27 2.99 10.61 3.37 10.25 4 L 2.25 18 C 1.89 18.62 1.89 19.39 2.25 20.01 C 2.62 20.63 3.28 21.01 4 21 L 20 21 C 20.71 21 21.37 20.62 21.73 20 C 22.09 19.38 22.09 18.62 21.73 18 M 12 9 L 12 13 M 12 17 L 12.01 17",
}

/// M, L and C with their numbers, on a square of 24 by 24 or 100 by 100.
fn lines(path: &str, at: impl Fn(Spot) -> Spot) -> Lines {
    let (mut l, mut word, mut now) = (Lines::new(), ' ', (0.0, 0.0));
    let mut t = path.split(' ').peekable();
    while let Some(p) = t.peek() {
        if let Some(c) = p.chars().next().filter(char::is_ascii_alphabetic) {
            word = c;
            t.next();
        }
        let mut spot = || -> Spot {
            let mut n = || t.next().and_then(|n| n.parse().ok()).unwrap_or(0.0);
            (n(), n())
        };
        match word {
            'M' => {
                now = spot();
                l.push(vec![at(now)]);
            }
            'L' => {
                now = spot();
                l.last_mut().unwrap().push(at(now));
            }
            _ => {
                let (a, b, c) = (spot(), spot(), spot());
                for i in 1..=12 {
                    let (u, v) = (i as f32 / 12.0, 1.0 - i as f32 / 12.0);
                    let one = |p: f32, a: f32, b: f32, c: f32| v * v * v * p + 3.0 * v * v * u * a + 3.0 * v * u * u * b + u * u * u * c;
                    l.last_mut().unwrap().push(at((one(now.0, a.0, b.0, c.0), one(now.1, a.1, b.1, c.1))));
                }
                now = c;
            }
        }
    }
    l
}
fn oval((x, y): Spot, w: f32, h: f32, at: impl Fn(Spot) -> Spot) -> Vec<Spot> {
    (0..40).map(|i| (i as f32 * std::f32::consts::TAU / 40.0).sin_cos()).map(|(s, c)| at((x + w * c, y + h * s))).collect()
}
impl Canvas {
    fn cover(&mut self, cover: &[f32], c: Color, a: f32) {
        for (i, v) in cover.iter().enumerate().filter(|(_, v)| **v > 0.0) {
            self.put(i % self.w, i / self.w, c, v.min(1.0) * a);
        }
    }
    /// The inside of these, each one closed. They must not lie over each other.
    fn fill(&mut self, l: &[Vec<Spot>], c: Color, a: f32) {
        let (w, h) = (self.w, self.h);
        // How much each edge covers of the spots right of it; the sum along a row is how much of a spot is inside.
        // Two more in each row, for what lies beyond its end.
        let mut acc = vec![0f32; (w + 2) * h];
        for p in l {
            for i in 0..p.len() {
                let (mut a, mut b) = (p[i], p[(i + 1) % p.len()]);
                if a.1 == b.1 {
                    continue;
                }
                let dir = if a.1 < b.1 { 1.0 } else { -1.0 };
                if dir < 0.0 {
                    std::mem::swap(&mut a, &mut b);
                }
                let slope = (b.0 - a.0) / (b.1 - a.1);
                for y in (a.1.max(0.0) as usize)..(b.1.ceil().max(0.0) as usize).min(h) {
                    let (top, end) = (a.1.max(y as f32), b.1.min(y as f32 + 1.0));
                    if end <= top {
                        continue;
                    }
                    let lim = |x: f32| x.clamp(0.0, w as f32);
                    let (p, q) = (lim(a.0 + (top - a.1) * slope), lim(a.0 + (end - a.1) * slope));
                    let (x0, x1, d) = (p.min(q), p.max(q), dir * (end - top));
                    let (first, last) = (x0 as usize, x1 as usize);
                    let row = y * (w + 2);
                    if first == last {
                        let mid = (x0 + x1) / 2.0 - first as f32;
                        acc[row + first] += d * (1.0 - mid);
                        acc[row + first + 1] += d * mid;
                    } else {
                        let per = d / (x1 - x0);
                        // What lies left of a line through a column, column by column.
                        let mut had = 0.0;
                        for x in first..=last {
                            let (l, r) = (x0.max(x as f32), x1.min(x as f32 + 1.0));
                            let full = per * (l - x0) + per * (r - l) * (x as f32 + 1.0 - (l + r) / 2.0);
                            acc[row + x] += full - had;
                            had = full;
                        }
                        acc[row + last + 1] += d - had;
                    }
                }
            }
        }
        let mut cover = vec![0f32; w * h];
        for y in 0..h {
            let mut s = 0.0f32;
            for x in 0..w {
                s += acc[y * (w + 2) + x];
                cover[y * w + x] = if s.abs() < 0.004 { 0.0 } else { s.abs() };
            }
        }
        self.cover(&cover, c, a);
    }
    /// Lines with round ends.
    fn stroke(&mut self, l: &[Vec<Spot>], wide: f32, c: Color, a: f32) {
        let mut cover = vec![0f32; self.w * self.h];
        let r = wide / 2.0;
        for p in l {
            for e in p.windows(2) {
                let (p, q) = (e[0], e[1]);
                let span = |a: f32, b: f32, max: usize| ((a.min(b) - r - 1.0).max(0.0) as usize, ((a.max(b) + r + 2.0).max(0.0) as usize).min(max));
                let ((x0, x1), (y0, y1)) = (span(p.0, q.0, self.w), span(p.1, q.1, self.h));
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let long = (dx * dx + dy * dy).max(1e-9);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (sx, sy) = (x as f32 + 0.5 - p.0, y as f32 + 0.5 - p.1);
                        let t = ((sx * dx + sy * dy) / long).clamp(0.0, 1.0);
                        let v = (r + 0.5 - (sx - dx * t).hypot(sy - dy * t)).clamp(0.0, 1.0).min(wide);
                        let old = &mut cover[y * self.w + x];
                        *old = old.max(v);
                    }
                }
            }
        }
        self.cover(&cover, c, a);
    }
    /// One of the signs in a square with this corner and side.
    pub fn sign(&mut self, s: Sign, (x, y): Spot, side: f32, wide: f32, c: Color, a: f32) {
        let k = side / 24.0;
        self.stroke(&lines(s.path(), |p| (x + p.0 * k, y + p.1 * k)), wide * k, c, a);
    }
    pub fn dot(&mut self, at: Spot, r: f32, c: Color, a: f32) {
        self.fill(&[oval(at, r, r, |p| p)], c, a);
    }
    pub fn block(&mut self, (l, t, w, h): (f32, f32, f32, f32), round: f32, c: Color, a: f32) {
        let q = std::f32::consts::FRAC_PI_2;
        let p = [(l + w - round, t + h - round), (l + round, t + h - round), (l + round, t + round), (l + w - round, t + round)];
        let edge = p.iter().enumerate().flat_map(|(i, m)| (0..=6).map(move |n| (q * (i as f32 + n as f32 / 6.0)).sin_cos()).map(move |(s, c)| (m.0 + round * c, m.1 + round * s))).collect();
        self.fill(&[edge], c, a);
    }
    /// A disc with a tick or an exclamation mark cut out of it: what lies behind shows through as `behind`.
    pub fn done(&mut self, (x, y): Spot, side: f32, c: Color, behind: Color) {
        self.dot((x + side / 2.0, y + side / 2.0), side / 2.0, c, 1.0);
        let k = side / 24.0;
        self.stroke(&lines("M 7 12.6 L 10.6 16.2 L 17 8.6", |p| (x + p.0 * k, y + p.1 * k)), 2.3 * k, behind, 1.0);
    }
    pub fn warn(&mut self, (x, y): Spot, side: f32, c: Color, behind: Color) {
        let k = side / 24.0;
        let at = |p: Spot| (x + p.0 * k, y + p.1 * k);
        let edge = lines("M 12 3.4 L 22 20.4 L 2 20.4 L 12 3.4", at);
        self.fill(&edge, c, 1.0);
        self.stroke(&edge, 2.6 * k, c, 1.0);
        self.stroke(&lines("M 12 9 L 12 14 M 12 17.6 L 12.01 17.6", at), 2.4 * k, behind, 1.0);
    }
    pub fn dotted(&mut self, (x, y): Spot, side: f32, c: Color) {
        for i in 0..8 {
            let (s, n) = (i as f32 * std::f32::consts::TAU / 8.0).sin_cos();
            self.dot((x + side / 2.0 + n * side * 0.41, y + side / 2.0 + s * side * 0.41), side * 0.085, c, 1.0);
        }
    }
    /// A soft dark edge around a rounded block, a little further below it than above.
    pub fn shadow(&mut self, (l, t, w, h): (f32, f32, f32, f32), round: f32, soft: f32, dark: f32) {
        let (cx, cy) = (l + w / 2.0, t + h / 2.0 + soft * 0.35);
        for y in 0..self.h {
            for x in 0..self.w {
                let (a, b) = ((x as f32 + 0.5 - cx).abs() - w / 2.0 + round, (y as f32 + 0.5 - cy).abs() - h / 2.0 + round);
                let d = a.max(0.0).hypot(b.max(0.0)) + a.max(b).min(0.0) - round;
                let v = 1.0 - ((d + soft * 0.4) / (soft * 1.4)).clamp(0.0, 1.0);
                self.put(x, y, (0, 0, 0), dark * v * v * (3.0 - 2.0 * v));
            }
        }
    }
    /// The straw hat with two eyes under it. His mood is in the eyes.
    pub fn face(&mut self, (x, y): Spot, side: f32, l: &Look) {
        let k = side / 100.0;
        let (t, loud, happy) = (l.t, l.level.clamp(0.0, 1.0), l.glad && l.mood != Mood::Asking);
        // Every few seconds they shut for a moment.
        let b = t % 4.3;
        let blink = if !l.still && b < 0.16 { (b - 0.08).abs() / 0.08 } else { 1.0 };
        let (mut tilt, mut lift) = (0f32, 0f32);
        match l.mood {
            _ if happy => {}
            Mood::Listening => lift = -4.0 * loud,
            Mood::Asking => tilt = -9.0,
            Mood::Speaking => lift = -7.0 * loud,
            Mood::Working if !l.still => tilt = 2.0 * (t * 3.4).sin(),
            _ => {}
        }
        let (s, c) = tilt.to_radians().sin_cos();
        // It turns around the middle of the brim.
        let turn = |p: Spot| {
            let (a, b) = (p.0 - 50.0, p.1 - 58.0);
            (x + k * (50.0 + a * c - b * s), y + k * (58.0 + a * s + b * c))
        };
        let color = if happy { GREEN } else { l.mood.color() };
        let strong = if l.mood == Mood::Idle && !happy { 0.62 } else { 1.0 };
        for (mid, d) in [(36.0, 1.0), (64.0, -1.0f32)] {
            let round = |c: &mut Canvas, open: f32, aside: f32, up: f32, wide: f32| {
                let r = 8.0 * wide;
                c.fill(&[oval((mid + aside, 75.0 + up), r, (r * open).max(1.8), turn)], color, strong);
            };
            match l.mood {
                _ if happy => self.stroke(&lines("M -8 79 C -2.667 70.33 2.667 70.33 8 79", |p| turn((mid + p.0, p.1))), 5.5 * k, color, strong),
                Mood::Idle => self.stroke(&[vec![turn((mid - 8.0, 75.0)), turn((mid + 8.0, 75.0))]], 5.0 * k, color, strong),
                Mood::Listening => round(self, blink, 0.0, 0.0, 0.95 + 0.35 * loud),
                Mood::Asking => round(self, blink, 0.0, 0.0, 1.0),
                // Looks up and around, as people do when they think.
                Mood::Thinking if l.still => round(self, 1.0, 3.0, -2.0, 0.72),
                Mood::Thinking => round(self, blink, 6.0 * (t * 1.5).sin(), -2.0 - 1.5 * (t * 3.0).cos(), 0.72),
                // Like the bars of a sound meter.
                Mood::Speaking => {
                    let h = 4.0 + 8.0 * (l.level * 1.4).min(1.0);
                    let p = turn((mid - 4.5, 75.0 - h));
                    self.block((p.0, p.1, 9.0 * k, 2.0 * h * k), 4.5f32.min(h) * k, color, strong)
                }
                // Slants down towards the nose.
                Mood::Working => {
                    let aside = if l.still { 0.0 } else { 6.0 * (1.6 * (t * 3.4).sin()).clamp(-1.0, 1.0) };
                    let e = lines("M 10 69 L -9 74 C -6 83 7 83 10 69", |p| turn((mid - p.0 * d + aside, 75.0 + (p.1 - 75.0) * blink.max(0.2))));
                    self.fill(&e, color, strong)
                }
            }
        }
        self.fill(&lines("M 8 55 C 28 47 41 31 50 21 C 59 31 72 47 92 55 C 76 63 24 63 8 55", |p| turn((p.0, p.1 + lift))), STRAW, 1.0);
    }
    /// The round icon. A light runs around the edge while he thinks, and the edge glows with his voice while he speaks.
    pub fn round(&mut self, (x, y): Spot, d: f32, l: &Look) {
        let happy = l.glad && l.mood != Mood::Asking;
        let (c, loud) = (if happy { GREEN } else { l.mood.color() }, (l.level * 1.4).clamp(0.0, 1.0));
        let (r, line, mx, my) = (d / 2.0, (d * 0.035).max(1.2), x + d / 2.0, y + d / 2.0);
        let turn = (l.t * 300.0).to_radians();
        for py in y.max(0.0) as usize..((y + d + 1.0) as usize).min(self.h) {
            for px in x.max(0.0) as usize..((x + d + 1.0) as usize).min(self.w) {
                let (sx, sy) = (px as f32 + 0.5 - mx, py as f32 + 0.5 - my);
                let far = sx.hypot(sy);
                let inside = (r + 0.5 - far).clamp(0.0, 1.0);
                if inside == 0.0 {
                    continue;
                }
                let down = ((sy + r) / d).clamp(0.0, 1.0);
                let mix = |a: f32, b: f32| (a + (b - a) * down).round() as u8;
                self.put(px, py, (mix(35.7, 14.0), mix(19.1, 6.9), mix(24.0, 8.9)), inside);
                // A line along the edge, all of it inside.
                let ring = |wide: f32| inside.min((far - (r - wide) + 0.5).clamp(0.0, 1.0));
                if l.mood == Mood::Thinking && !happy {
                    self.put(px, py, c, 0.2 * ring(line));
                    let angle = (sy.atan2(sx) - turn).rem_euclid(std::f32::consts::TAU).to_degrees();
                    let mid = r - line / 2.0;
                    let half = line * 0.65;
                    if angle <= 108.0 {
                        self.put(px, py, c, (half + 0.5 - (far - mid).abs()).clamp(0.0, 1.0) * angle / 108.0);
                    } else {
                        let (s, n) = (turn + 108f32.to_radians()).sin_cos();
                        self.put(px, py, c, (half + 0.5 - (sx - mid * n).hypot(sy - mid * s)).clamp(0.0, 1.0) * inside);
                    }
                } else if l.mood == Mood::Speaking && !happy {
                    self.put(px, py, c, inside * (0.25 + 0.6 * loud) * ((far / d - 0.3) / 0.2).clamp(0.0, 1.0));
                    self.put(px, py, c, (0.6 + 0.4 * loud) * ring(line * (1.0 + loud)));
                } else {
                    self.put(px, py, c, ring(line) * if l.mood == Mood::Idle && !happy { 0.22 } else { 0.85 });
                }
            }
        }
        let side = d * 0.77;
        self.face((mx - side / 2.0, my - side / 2.0 - d * 0.02), side, l);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// As a picture file every viewer knows, on this background.
    fn save(c: &Canvas, back: Color, file: &str) {
        let Some(d) = std::env::var_os("RONIN_ART") else { return };
        let mut b = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
        for p in &c.px {
            let clear = 1.0 - (p >> 24) as f32 / 255.0;
            b.extend([(16, back.0), (8, back.1), (0, back.2)].map(|(s, v)| ((p >> s & 255) as f32 + v as f32 * clear).round() as u8));
        }
        std::fs::write(std::path::Path::new(&d).join(file), b).unwrap();
    }
    #[test]
    fn his_face_in_every_mood() {
        let moods = [Mood::Idle, Mood::Listening, Mood::Thinking, Mood::Working, Mood::Speaking, Mood::Asking, Mood::Idle];
        let mut c = Canvas::new(1780, 480);
        for (row, (d, gap)) in [(80.0, 116.0), (36.0, 72.0), (212.0, 248.0)].into_iter().enumerate() {
            for (i, mood) in moods.into_iter().enumerate() {
                let l = Look { mood, glad: i == 6, level: 0.5, t: 1.0, still: false };
                let left = [506.0, 660.0, 44.0][row];
                c.round((left + gap * i as f32, [44.0, 160.0, 232.0][row]), d, &l);
            }
        }
        save(&c, (255, 255, 255), "moods.ppm");
        assert!(c.px.iter().all(|p| (0..3).all(|i| p >> (8 * i) & 255 <= p >> 24)));
        // The middle of the hat of the largest one is straw, and beside the disc there is nothing.
        assert_eq!(c.px[325 * c.w + 150], 0xffe9e3da);
        assert_eq!(c.px[236 * c.w + 46], 0);
    }
    #[test]
    fn the_signs() {
        let mut c = Canvas::new(40 * (Sign::ALL.len() + 3) as i32, 40);
        for (i, s) in Sign::ALL.iter().enumerate() {
            let was = c.px.iter().filter(|p| **p != 0).count();
            c.sign(*s, (40.0 * i as f32 + 4.0, 4.0), 32.0, 1.6, (230, 230, 230), 1.0);
            assert!(c.px.iter().filter(|p| **p != 0).count() > was + 40, "{s:?}");
        }
        let n = 40.0 * Sign::ALL.len() as f32;
        c.done((n + 4.0, 4.0), 32.0, GREEN, (37, 37, 37));
        c.warn((n + 44.0, 4.0), 32.0, (255, 159, 10), (37, 37, 37));
        c.dotted((n + 84.0, 4.0), 32.0, TINT);
        save(&c, (37, 37, 37), "signs.ppm");
    }
    #[test]
    fn a_filled_shape_covers_what_it_should() {
        let mut c = Canvas::new(20, 20);
        c.fill(&[vec![(2.5, 2.0), (12.0, 2.0), (12.0, 10.0), (2.5, 10.0)]], (255, 255, 255), 1.0);
        let at = |x: usize, y: usize| c.px[y * 20 + x] >> 24;
        assert_eq!((at(5, 5), at(1, 5), at(12, 5), at(5, 10), at(5, 1)), (255, 0, 0, 0, 0));
        assert!((120..=136).contains(&at(2, 5)));
        let mut c = Canvas::new(20, 20);
        // Out over the edges.
        c.fill(&[vec![(-5.0, -5.0), (30.0, -5.0), (30.0, 30.0), (-5.0, 30.0)]], (255, 255, 255), 1.0);
        assert!(c.px.iter().all(|p| p >> 24 == 255), "{:?}", c.px.iter().map(|p| p >> 24).collect::<Vec<_>>());
    }
}
