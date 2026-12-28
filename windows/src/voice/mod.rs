//! What he says, and how he sounds. Only his own voice gets the deeper, metallic sound.
pub mod parts;
pub mod server;
pub use parts::{folder, Pack};
use crate::text::{re, swap};

pub const VOICES: [(i32, &str); 3] = [(6, "A: deepest"), (9, "B: deep"), (7, "C: higher, faster")];
pub const TRY: &str = "This is how I sound now.";

pub fn clean(s: &str) -> String {
    let s = swap(s, r"(?s)```.*?```", " ");
    let s = swap(&s, r"\[([^\]]+)\]\([^)]*\)", "$1");
    let s = swap(&s, r"https?://\S+", "");
    let s = swap(&s, r"(?m)^\s*(?:[-*•]|#{1,6})\s+", "");
    let s = swap(&s, r"[*_`#>|]", "");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

const END: &str = r#"[.!?…]["”']?\s+|\n+"#;
/// Where the first sentence ends, with the space behind it.
fn end(s: &str) -> Option<usize> {
    re(END).find(s).ok().flatten().map(|m| m.end())
}
/// What is worth saying out loud: the first two sentences of the last part, which is where the result stands.
pub fn gist(s: &str) -> String {
    let mut left = s.lines().map(str::trim).rfind(|l| l.chars().any(char::is_alphabetic)).unwrap_or("");
    let (mut out, mut n) = (String::new(), 0);
    while !left.is_empty() && n < 2 && out.chars().count() <= 200 {
        let at = end(left).unwrap_or(left.len());
        out += &left[..at];
        left = &left[at..];
        n += 1;
    }
    out.trim().into()
}
/// Speaks sentence by sentence, so he starts before the whole answer has arrived.
#[derive(Default)]
pub struct Aloud {
    /// Up to here it was said or left out.
    past: String,
    spoke: usize,
    came: bool,
}
impl Aloud {
    /// The answer so far. Gives back what is to be said now.
    pub fn words(&mut self, whole: &str, all: bool) -> Vec<String> {
        // "I'm looking it up now" and then the answer: the first was only about the way there.
        if !whole.starts_with(&self.past) {
            (self.past, self.spoke) = (String::new(), 0)
        }
        self.came |= !whole.trim().is_empty();
        let mut l = vec![];
        while let Some(end) = end(&whole[self.past.len()..]) {
            let s = &whole[self.past.len()..][..end];
            // The first sentence is said as soon as it is there, so nobody waits for the rest. Unless you want to hear everything, two of them are enough.
            let letters = s.chars().any(char::is_alphabetic);
            if all || self.spoke < 2 && letters {
                self.spoke += letters as usize;
                l.push(s.into());
            }
            self.past += s;
        }
        l
    }
    /// It is all there. An answer that didn't come bit by bit is said as it is.
    pub fn end(&mut self, whole: &str, all: bool) -> Vec<String> {
        let was = std::mem::take(self);
        if !was.came {
            return vec![whole.into()];
        }
        let rest = whole.strip_prefix(&*was.past).unwrap_or("");
        if !(all || was.spoke < 2) || !rest.chars().any(char::is_alphabetic) {
            return vec![];
        }
        vec![if all { rest.into() } else { gist(rest) }]
    }
}

/// The next sentence may come from another voice with another sample rate, while the player keeps the one it started with.
pub fn fit(s: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || s.len() < 2 { return s.to_vec() }
    let k = from as f64 / to as f64;
    (0..(s.len() as f64 / k) as usize).map(|n| {
        let p = n as f64 * k;
        let i = (p as usize).min(s.len() - 2);
        let f = (p - i as f64).min(1.0) as f32;
        s[i] * (1.0 - f) + s[i + 1] * f
    }).collect()
}
/// How far his mouth is open.
pub fn level(s: &[i16]) -> f32 {
    let t: f32 = s.iter().map(|v| (*v as f32 / 32768.0).powi(2)).sum();
    ((t / s.len().max(1) as f32).sqrt() * 4.5).min(1.0)
}

pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: u32,
}
impl Sound {
    pub fn wav(&self) -> Vec<u8> {
        let pcm: Vec<i16> = self.samples.iter().map(|s| (s * 32768.0) as i16).collect();
        crate::ear::wav_at(&pcm, self.rate)
    }
}

/// Linear interpolation, a 4 dB shelf below 120 Hz, two echoes, then compression and a steady speaking level.
pub fn treat(x: &[f32], rate: u32, pitch: f64, metallic: bool) -> Vec<f32> {
    let rate = rate as f64;
    let n = (x.len() as f64 / pitch) as usize;
    if n <= 2 { return x.to_vec() }
    let mut y = vec![0.0; n + (rate * 0.03) as usize];
    for (i, v) in y[..n].iter_mut().enumerate() {
        let p = i as f64 * pitch;
        let (k, f) = (p as usize, p.fract() as f32);
        if k + 1 < x.len() { *v = x[k] * (1.0 - f) + x[k + 1] * f }
    }
    let a = 10f64.powf(4.0 / 40.0);
    let w = std::f64::consts::TAU * 120.0 / rate;
    let (cs, sq) = (w.cos(), a.sqrt() * w.sin() * 2f64.sqrt());
    let (p, m) = (a + 1.0, a - 1.0);
    let a0 = p + m * cs + sq;
    let (b0, b1, b2) = (a * (p - m * cs + sq) / a0, 2.0 * a * (m - p * cs) / a0, a * (p - m * cs - sq) / a0);
    let (a1, a2) = (-2.0 * (m + p * cs) / a0, (p + m * cs - sq) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for v in &mut y {
        let o = b0 * *v as f64 + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        (x2, x1, y2, y1) = (x1, *v as f64, y1, o);
        *v = o as f32;
    }
    if metallic {
        let (d1, d2, dry) = ((rate * 0.011) as usize, (rate * 0.023) as usize, y.clone());
        let hp = (-std::f64::consts::TAU * 900.0 / rate).exp() as f32;
        let mut low = 0.0;
        for (i, v) in y.iter_mut().enumerate() {
            if i >= d1 { *v += dry[i - d1] * 0.38 }
            if i >= d2 {
                let s = dry[i - d2];
                low = s * (1.0 - hp) + low * hp;
                *v += (s - low) * 0.2
            }
        }
    }
    let (attack, release) = ((-1.0 / (rate * 0.005)).exp() as f32, (-1.0 / (rate * 0.08)).exp() as f32);
    let (mut env, mut sum, mut count) = (0.0, 0.0f32, 0usize);
    for v in &mut y {
        let k = if v.abs() > env { attack } else { release };
        env = k * env + (1.0 - k) * v.abs();
        if env > 0.126 { *v *= (env / 0.126).powf(-2.0 / 3.0) }
        if v.abs() > 0.01 { sum += *v * *v; count += 1 }
    }
    let gain = 0.16 / (sum / count.max(1) as f32).sqrt().max(0.02);
    for v in &mut y { *v = (*v * gain).tanh() * 0.92 }
    y
}

#[test]
fn spoken_words() {
    assert_eq!(clean("## **Hello** [there](https://example.org) `Ronin`\n```\nx\n```\n• last https://example.org"), "Hello there Ronin last");
    assert_eq!(gist("I looked. It is there.\n\nThe file is open. It has 3 pages! Shall I print it?\n---"), "The file is open. It has 3 pages!");
    assert_eq!(gist("Done"), "Done");
    assert_eq!(gist("..."), "");
}

#[test]
fn as_the_answer_arrives() {
    let mut a = Aloud::default();
    assert!(a.words("It is", false).is_empty());
    assert_eq!(a.words("It is nine. And", false), ["It is nine. "]);
    assert_eq!(a.words("It is nine. And it rains. So stay. In", false), ["And it rains. "]);
    assert!(a.end("It is nine. And it rains. So stay. In bed.", false).is_empty());
    // He said something, then worked, then answered.
    assert_eq!(a.words("I look it up.\n", false), ["I look it up.\n"]);
    assert!(a.words("The train", false).is_empty());
    assert_eq!(a.end("The train leaves at 9. Be there! It is full.", false), ["The train leaves at 9. Be there!"]);
    // Everything, or what came in one piece.
    assert_eq!(a.words("A. B. C. D", true), ["A. ", "B. ", "C. "]);
    assert_eq!(a.end("A. B. C. D", true), ["D"]);
    assert_eq!(a.end("Two are open. One. Three.", false), ["Two are open. One. Three."]);
    assert_eq!(fit(&[0.0, 1.0, 2.0, 3.0], 8000, 16000), [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.0]);
    assert!(level(&[0; 9]) == 0.0 && level(&[i16::MAX; 9]) == 1.0);
}

#[test]
fn deeper_and_with_two_echoes() {
    let mut x = vec![0.0; 24000];
    x[0] = 0.3;
    let y = treat(&x, 24000, 0.96, true);
    let dry = treat(&x, 24000, 0.96, false);
    assert_eq!(y.len(), 25000 + 720);
    for i in [264, 552] { assert!(y[i] > 0.04 && dry[i].abs() < 0.001) }
    assert!(y.iter().all(|v| v.abs() <= 0.92));
    assert_eq!(treat(&[0.0; 100], 16000, 1.0, true), vec![0.0; 580]);
}
