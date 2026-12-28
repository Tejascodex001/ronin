//! What is drawn over the screen: badges with numbers, rings, and his own pointer. Only the shapes; a window to put them on is up to Windows.
use crate::desk::Rect;

pub const BLUE: (u8, u8, u8) = (13, 92, 219);
pub const WHITE: (u8, u8, u8) = (255, 255, 255);
/// A picture with clear parts, each colour already dimmed by how clear it is, as Windows wants it.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}
type Spot = (f32, f32);
impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        let (w, h) = (w.max(1) as usize, h.max(1) as usize);
        Canvas { w, h, px: vec![0; w * h] }
    }
    pub fn put(&mut self, x: usize, y: usize, c: (u8, u8, u8), a: f32) {
        if a <= 0.003 {
            return;
        }
        let old = self.px[y * self.w + x];
        let mix = |shift: u32, new: f32| ((new * a + (old >> shift & 255) as f32 * (1.0 - a)).round().min(255.0) as u32) << shift;
        self.px[y * self.w + x] = mix(24, 255.0) | mix(16, c.0 as f32) | mix(8, c.1 as f32) | mix(0, c.2 as f32);
    }
    /// `far` tells how far a spot is from the edge of the shape, less than nothing inside of it. So every edge is smooth.
    fn shape(&mut self, (l, t, r, b): (f32, f32, f32, f32), far: impl Fn(Spot) -> f32, fill: Option<((u8, u8, u8), f32)>, line: Option<((u8, u8, u8), f32)>) {
        let (x0, x1) = ((l - 3.0).max(0.0) as usize, ((r + 3.0).max(0.0) as usize).min(self.w));
        for y in (t - 3.0).max(0.0) as usize..((b + 3.0).max(0.0) as usize).min(self.h) {
            for x in x0..x1 {
                let d = far((x as f32 + 0.5, y as f32 + 0.5));
                if let Some((c, a)) = fill {
                    self.put(x, y, c, (0.5 - d).clamp(0.0, 1.0) * a);
                }
                if let Some((c, wide)) = line {
                    self.put(x, y, c, (0.5 - ((d + wide / 2.0).abs() - wide / 2.0)).clamp(0.0, 1.0));
                }
            }
        }
    }
    pub fn rounded(&mut self, r: Rect, round: f32, fill: Option<((u8, u8, u8), f32)>, line: Option<((u8, u8, u8), f32)>) {
        let (l, t, w, h) = (r.0 as f32, r.1 as f32, r.2 as f32, r.3 as f32);
        let (cx, cy, round) = (l + w / 2.0, t + h / 2.0, round.min(w / 2.0).min(h / 2.0));
        let far = |(x, y): Spot| {
            let (a, b) = ((x - cx).abs() - w / 2.0 + round, (y - cy).abs() - h / 2.0 + round);
            a.max(0.0).hypot(b.max(0.0)) + a.max(b).min(0.0) - round
        };
        self.shape((l, t, l + w, t + h), far, fill, line);
    }
    /// An arrow whose tip is exactly at this spot.
    pub fn arrow(&mut self, tip: (i32, i32), k: f32) {
        let p: Vec<Spot> = [(0.0, 0.0), (0.0, 19.5), (4.6, 15.4), (7.9, 22.6), (11.4, 21.0), (8.2, 14.0), (14.2, 13.6)].iter().map(|(x, y)| (tip.0 as f32 + x * k, tip.1 as f32 + y * k)).collect();
        let far = |s: Spot| around(&p, s);
        let b = (tip.0 as f32, tip.1 as f32, tip.0 as f32 + 15.0 * k, tip.1 as f32 + 24.0 * k);
        // White around it, so it shows on anything.
        self.shape((b.0 - 2.0 * k, b.1 - 2.0 * k, b.2 + 2.0 * k, b.3 + 2.0 * k), |s| far(s) - 1.6 * k, Some((WHITE, 1.0)), None);
        self.shape(b, far, Some((BLUE, 1.0)), None);
    }
}
fn around(p: &[Spot], s: Spot) -> f32 {
    let (mut best, mut inside) = (f32::MAX, false);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (ex, ey, wx, wy) = (b.0 - a.0, b.1 - a.1, s.0 - a.0, s.1 - a.1);
        let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        best = best.min((wx - ex * t).hypot(wy - ey * t));
        if (a.1 > s.1) != (b.1 > s.1) && s.0 < ex * (s.1 - a.1) / ey + a.0 {
            inside = !inside;
        }
    }
    if inside { -best } else { best }
}
static PACE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);
/// Twice as long with 2, half as long with 0.5.
pub fn pace(k: f32) {
    PACE.store((k * 100.0) as u32, std::sync::atomic::Ordering::Relaxed)
}
pub fn paced() -> f32 {
    PACE.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.0
}
/// How long the pointer takes, in seconds: a near or a big thing is reached sooner than a far or a small one.
pub fn time(far: f32, wide: f32) -> f32 {
    if far < 2.0 { 0.0 } else { (0.04 + 0.042 * (1.0 + far / wide.clamp(12.0, 120.0)).log2()).clamp(0.08, 0.28) }
}
/// Where it is after a part of its way: it starts gently, lands softly, and bows a little as a hand does. It ends exactly on the spot.
pub fn way(a: (i32, i32), b: (i32, i32), t: f32) -> (i32, i32) {
    if t >= 1.0 {
        return b;
    }
    let x = t.max(0.0).powf(0.86);
    let e = x * x * x * (10.0 - 15.0 * x + 6.0 * x * x);
    let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let d = dx.hypot(dy).max(1.0);
    let bow = (e * std::f32::consts::PI).sin() * (d * 0.09).min(46.0) * dx.signum();
    ((a.0 as f32 + dx * e + dy / d * bow) as i32, (a.1 as f32 + dy * e - dx / d * bow) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shapes_are_where_they_should_be() {
        let mut c = Canvas::new(60, 40);
        c.rounded((10, 10, 30, 16), 5.0, Some((BLUE, 1.0)), Some((WHITE, 1.0)));
        let at = |c: &Canvas, x: usize, y: usize| c.px[y * c.w + x];
        assert_eq!(at(&c, 25, 18), 0xff0d5cdb);
        assert_eq!((at(&c, 5, 5), at(&c, 10, 10), at(&c, 45, 18)), (0, 0, 0));
        assert_eq!(at(&c, 25, 10) >> 24, 255);
        // A colour is never brighter than how much of it there is, or Windows shows a glow around it.
        assert!(c.px.iter().all(|p| (0..3).all(|i| p >> (8 * i) & 255 <= p >> 24)));
        let mut c = Canvas::new(40, 40);
        c.arrow((8, 8), 1.0);
        assert_eq!(at(&c, 10, 14), 0xff0d5cdb);
        assert!(at(&c, 7, 20) >> 24 > 0 && at(&c, 30, 9) == 0);
        c.rounded((30, 30, 200, 200), 5.0, Some((BLUE, 0.5)), None);
    }
    #[test]
    fn the_way_of_the_pointer() {
        for (a, b) in [((1700, 1000), (100, 80)), ((300, 300), (340, 300)), ((5, 5), (5, 5))] {
            assert_eq!(way(a, b, 1.0), b);
            assert!((way(a, b, 0.0).0 - a.0).abs() < 2);
        }
        assert!(time(1.0, 20.0) == 0.0 && time(40.0, 20.0) < time(1500.0, 20.0) && time(9000.0, 1.0) <= 0.28);
    }
}
