//! The loud parts, the spaces between them and where the words go after cutting.
use super::*;
use crate::ear;
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Label {
    pub text: String,
    pub from: f64,
    pub to: f64,
    pub place: String,
    pub big: bool,
}
impl Label {
    fn filler(&self) -> bool {
        has(&self.text, r#"^["'(]*(u+[hm]+|e+r+m*|a+h+m*|h+m+|mm+)[,.!?…"')]*$"#)
    }
    fn bare(&self) -> String {
        self.text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
    }
}
#[derive(Default)]
pub struct Sound {
    pub rate: u32,
    pub samples: Vec<[i16; 2]>,
    pub words: Vec<Label>,
    pub note: String,
    pub loud: f64,
    pub peak: f64,
    level: Vec<f64>,
}
impl Sound {
    pub fn new(rate: u32, samples: Vec<[i16; 2]>) -> Self {
        let level: Vec<_> = samples.chunks_exact((rate / 50).max(1) as usize).map(|part| {
            let sum: f64 = part.iter().map(|[a,b]| (f64::from(*a).powi(2) + f64::from(*b).powi(2)) / 2.).sum();
            (sum / part.len() as f64).sqrt() / 32768.
        }).collect();
        let peak = samples.iter().flatten().map(|x| x.unsigned_abs()).max().unwrap_or(0) as f64 / 32768.;
        let top = level.iter().copied().fold(0., f64::max);
        let said = level.iter().filter(|&&v| v > top * 0.1);
        let n = said.clone().count();
        let loud = if n == 0 { -90. } else { 10. * (said.map(|v| v*v).sum::<f64>() / n as f64).log10() };
        Sound { rate, samples, level, loud, peak, ..Default::default() }
    }
    pub fn listen(&mut self, stop: &Stop) -> Res<()> {
        if self.peak <= 0.005 || !self.words.is_empty() { return Ok(()) }
        if !ear::here() {
            return Err("I can't tell what was said. My hearing isn't set up on this PC.".into());
        }
        // Short requests so the microphone can have a turn too. Break in a quiet place.
        let mut at = 0;
        while at < self.level.len() {
            stopped(stop)?;
            let mut end = (at + 1400).min(self.level.len());
            if end < self.level.len() {
                end = (end-250..end).min_by(|&a, &b| self.level[a].total_cmp(&self.level[b])).unwrap();
            }
            if self.level[at..end].iter().any(|&v| v > 0.004) {
                let mono: Vec<_> = (at*320..end*320).map(|i| {
                    let [l,r] = self.samples[i * self.rate as usize / ear::RATE];
                    ((l as i32 + r as i32) / 2) as i16
                }).collect();
                let result = ear::timed(&mono, stop)?;
                let near = marked(&result, at as f64 / 50., &self.stretches(at, end));
                self.words.extend(if near.is_empty() { timed(&result, at as f64 / 50., end as f64 / 50.)? } else { near });
            }
            at = end;
        }
        Ok(())
    }
    /// Faster or slower, but as high as before: short bits are laid over one another where they fit best.
    pub fn stretched(&self, from: f64, to: f64, speed: f64) -> Sound {
        let at = |t: f64| ((t * self.rate as f64) as usize).min(self.samples.len());
        let x = &self.samples[at(from)..at(to)];
        let step = self.rate as usize / 50;
        let (reach, need) = (step as i64 / 2, (x.len() as f64 / speed) as usize);
        let mut out = vec![[0_f32; 2]; need + 2 * step];
        let get = |i: i64| usize::try_from(i).ok().and_then(|i| x.get(i)).map_or([0.; 2], |s| s.map(f32::from));
        let mono = |i: i64| get(i).iter().sum::<f32>();
        let mut last = 0_i64;
        for n in 0..need.div_ceil(step) {
            let ideal = (n as f64 * step as f64 * speed) as i64;
            // What would have come next. The new bit starts where it sounds most like that.
            let next = last + step as i64;
            let fits = |d: i64| (0..step as i64).step_by(4).map(|i| mono(ideal + d + i) * mono(next + i)).sum::<f32>();
            let best = if n == 0 { 0 } else { (-reach..=reach).step_by(4).map(|d| (d, fits(d))).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.abs().cmp(&a.0.abs()))).map_or(0, |b| b.0) };
            last = ideal + best;
            for i in 0..2 * step {
                // The first bit has nothing before it, so it starts at full strength.
                let rise = if n == 0 && i < step { 1. } else { 0.5 - 0.5 * (std::f32::consts::PI * i as f32 / step as f32).cos() };
                let s = get(last + i as i64);
                (0..2).for_each(|c| out[n * step + i][c] += s[c] * rise);
            }
        }
        out.truncate(need);
        Sound { rate: self.rate, samples: out.into_iter().map(|s| s.map(|v| v as i16)).collect(), ..Default::default() }
    }
    /// Where there is sound, with a quiet spot before and after.
    pub fn stretches(&self, from: usize, to: usize) -> Vec<(f64, f64)> {
        let least = (self.level.iter().copied().fold(0., f64::max) * 0.06).max(0.004);
        let mut out: Vec<(usize, usize)> = vec![];
        for i in (from..to).filter(|&i| self.level[i] >= least) {
            match out.last_mut() {
                Some(l) if i - l.1 <= 3 => l.1 = i + 1,
                _ => out.push((i, i + 1)),
            }
        }
        out.into_iter().filter(|l| l.1 - l.0 > 2).map(|l| (l.0 as f64 / 50., l.1 as f64 / 50.)).collect()
    }
    fn gaps(&self, from: f64, to: f64) -> Vec<(f64, f64)> {
        let least = self.level.iter().copied().fold(0., f64::max) * 0.06;
        let mut out = vec![];
        let mut start = None;
        for (i, v) in self.level.iter().enumerate().take((to * 50.) as usize).skip((from * 50.) as usize) {
            let t = i as f64 / 50.;
            if *v < least.max(0.004) {
                start.get_or_insert(t);
            } else if let Some(a) = start.take() {
                if t - a > 0.6 { out.push((a, t)) }
            }
        }
        if let Some(a) = start.filter(|a| to - a > 0.6) { out.push((a, to)) }
        out
    }
    pub fn tell(&self, from: f64, to: f64) -> String {
        let mut t = if self.peak < 0.003 { ", the sound track is silent".into() } else {
            format!(", {} about {:.0} dB loud{}", if self.words.is_empty() { "sound" } else { "speech" }, self.loud,
                if self.peak > 0.998 { ", so loud that it cracks" } else if self.loud < -26. { ", which is quiet" } else { "" })
        };
        if !self.note.is_empty() { t += &format!("\n{}", self.note) }
        let words: Vec<_> = self.words.iter().filter(|w| w.to > from && w.from < to).collect();
        let (mut line, mut began, mut said) = (String::new(), 0., String::new());
        for (i,w) in words.iter().enumerate() {
            if line.is_empty() { began = w.from } else { line.push(' ') }
            line += &w.text;
            if line.len() > 110 || words.get(i+1).is_none_or(|next| next.from - w.to > 0.6) {
                said += &format!("\n[{}-{}] {line}", clock(began), clock(w.to));
                line.clear();
                if said.len() > 9000 { break }
            }
        }
        if !said.is_empty() { t += &format!("\nSaid:{}", first(&said, 9000)) }
        let gaps = self.gaps(from, to);
        if !gaps.is_empty() { t += &format!("\nPauses: {}", gaps.iter().take(40).map(|&(a,b)| format!("{}-{}",clock(a),clock(b))).collect::<Vec<_>>().join(", ")) }
        t
    }
    pub fn keep(&self, p: &Piece, speech: bool) -> Vec<Piece> {
        let words: Vec<_> = self.words.iter().filter(|w| w.to > p.from && w.from < p.to).collect();
        let mut stay = vec![];
        if speech && !words.is_empty() {
            for (i,w) in words.iter().enumerate() {
                if w.filler() || words.get(i+1).is_some_and(|n| n.from - w.to < 0.8 && !w.bare().is_empty() && n.bare() == w.bare()) { continue }
                stay.push((w.from,w.to));
            }
        } else {
            let mut at = p.from;
            for (a,b) in self.gaps(p.from,p.to) {
                stay.push((at,a));
                at = b;
            }
            stay.push((at,p.to));
        }
        let mut out: Vec<Piece> = vec![];
        for (a,b) in stay {
            if b-a <= 0.04 { continue }
            let (from,to) = ((a-0.12).max(p.from),(b+0.16).min(p.to));
            if let Some(last) = out.last_mut().filter(|l| from-l.to < 0.1) {
                last.to = last.to.max(to);
            } else {
                out.push(Piece { from, to, ..p.clone() });
            }
        }
        if out.is_empty() { out.push(p.clone()) }
        out
    }
}
/// The times of this hearing run from word to word, with the pauses in them. But it also marks a spot near the end of each word, and that lies in the right stretch of sound, so the word gets what is loud there. Nothing if it gave no marks.
pub fn marked(v: &Value, at: f64, loud: &[(f64, f64)]) -> Vec<Label> {
    let mut l: Vec<(String, f64)> = vec![];
    for t in v["segments"].as_array().into_iter().flatten().flat_map(|s| s["words"].as_array()).flatten() {
        let (text, mark) = (t["word"].as_str().unwrap_or_default(), t["t_dtw"].as_f64().unwrap_or(-1.));
        if mark < 0. { return vec![] }
        // A new word has a space before it. The mark of a comma is already in the pause.
        if l.is_empty() || text.starts_with(' ') { l.push((String::new(), at + mark / 100.)) }
        let w = l.last_mut().unwrap();
        w.0 += text.trim();
        if text.chars().any(char::is_alphanumeric) { w.1 = at + mark / 100. }
    }
    l.retain(|w| w.0.chars().any(char::is_alphanumeric) && !w.0.starts_with(['[','(','*']));
    if loud.is_empty() { return vec![] }
    let far = |s: &(f64, f64), t: f64| (s.0 - t).max(t - s.1).max(0.);
    let own: Vec<usize> = l.iter().map(|w| (0..loud.len()).min_by(|&a, &b| far(&loud[a], w.1).total_cmp(&far(&loud[b], w.1))).unwrap()).collect();
    let mut out: Vec<Label> = vec![];
    for (i, (text, mark)) in l.iter().enumerate() {
        let (mut a, mut b) = loud[own[i]];
        // Words said in one breath meet at the mark.
        if i > 0 && own[i-1] >= own[i] { a = out[i-1].to }
        if own.get(i+1).is_some_and(|&n| n <= own[i]) { b = mark.clamp(a, b) }
        out.push(Label { text: text.clone(), from: a, to: b.max(a), ..Default::default() });
    }
    // A long word can have a short silence in it. What nobody claims beside it is its first half, or else the end of the one before; never of an "um".
    for i in 0..out.len() {
        for n in (if i == 0 { 0 } else { own[i-1] + 1 }..own[i]).rev() {
            if !out[i].filler() && out[i].from - loud[n].1 < 0.3 { out[i].from = loud[n].0 }
            else if i > 0 && !out[i-1].filler() && loud[n].0 - out[i-1].to < 0.3 { out[i-1].to = loud[n].1 }
        }
    }
    out
}
/// Some hearing engines give whole phrases. Share their time among the words.
fn timed(v: &Value, at: f64, end: f64) -> Res<Vec<Label>> {
    let mut out = vec![];
    let list = v["words"].as_array().or_else(|| v["segments"].as_array());
    for part in list.into_iter().flatten() {
        let Some((a,b)) = part["start"].as_f64().zip(part["end"].as_f64()) else { continue };
        let text = part["word"].as_str().or_else(|| part["text"].as_str()).unwrap_or_default();
        let words: Vec<_> = text.split_whitespace().collect();
        let at_word = |i: usize| (at + a + (b-a) * i as f64 / words.len() as f64).clamp(at,end);
        for (i,w) in words.iter().enumerate() {
            // Of music and noise it writes "..." or "[MUSIC]". Those are no words.
            if at_word(i+1) > at_word(i) && w.chars().any(char::is_alphanumeric) && !w.starts_with(['[','(','*']) {
                out.push(Label { text: w.to_string(), from: at_word(i), to: at_word(i+1), ..Default::default() })
            }
        }
    }
    if out.is_empty() && list.is_none_or(|l| l.is_empty()) && v["text"].as_str().is_some_and(|s| !s.trim().is_empty()) { return Err("I heard speech but couldn't tell when the words were said.".into()) }
    Ok(out)
}
pub fn captions(pieces: &[Piece], files: &[Facts]) -> Vec<Label> {
    let mut all = vec![];
    for p in pieces.iter().filter(|p| p.volume > 0.) {
        let Some(s) = &files[p.file].sound else { continue };
        let time = |t: f64| p.at + (t.clamp(p.from,p.to)-p.from)/p.speed;
        for w in &s.words {
            if (p.from..p.to).contains(&((w.from+w.to)/2.)) && !w.filler() {
                all.push(Label { text: w.text.clone(), from: time(w.from), to: time(w.to), ..Default::default() })
            }
        }
    }
    all.sort_by(|a,b| a.from.total_cmp(&b.from));
    let mut labels = vec![];
    let mut i = 0;
    while i < all.len() {
        let start = i;
        let from = all[i].from;
        i += 1;
        while i < all.len() && i-start < 6 && all[i].from-all[i-1].to <= 0.5 && all[i].to-from <= 2.8 && !all[i-1].text.ends_with(['.', '!', '?']) { i += 1 }
        let to = (all[i-1].to + 0.15).max(from+0.5).min(all.get(i).map_or(f64::INFINITY, |w| w.from));
        let text = all[start..i].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        labels.push(Label { text, from, to, place: "bottom".into(), big: false })
    }
    labels
}
pub fn srt(labels: &[Label]) -> String {
    let time = |s: f64| {
        let n = (s*1000.).round() as u64;
        format!("{:02}:{:02}:{:02},{:03}", n/3600000, n/60000%60, n/1000%60, n%1000)
    };
    labels.iter().enumerate().map(|(i,l)| format!("{}\n{} --> {}\n{}\n", i+1, time(l.from), time(l.to), l.text)).collect::<Vec<_>>().join("\n")
}
