//! "Only my voice". The recording goes away. Only a row of numbers stays, on this PC.
use crate::{desk::Res, ear::RATE, wire::Stop};
use std::{path::PathBuf, sync::{atomic::Ordering::SeqCst, mpsc::Receiver}, time::{Duration, Instant}};

pub const READ: &str = include_str!("mac/owner.txt");
pub const SHORT: &str = "That was too short or too noisy. Try again in a quiet place, and read the whole text.";
pub fn hint(waiting: bool) -> &'static str {
    if waiting { "That didn't sound like you. Click Yes or No, or say it once more." }
    else { "I only listen to you. If that was you, say it once more, a bit longer." }
}
pub fn file() -> PathBuf {
    crate::voice::folder().with_file_name("voice.json")
}
pub fn known() -> bool { mine().is_some() }
pub fn mine() -> Option<Vec<f32>> {
    let f = file();
    if f.metadata().ok()?.len() > 64 * 1024 { return None }
    even(serde_json::from_slice(&std::fs::read(f).ok()?).ok()?)
}

/// Twenty milliseconds at a time. Keep the soft ends within three frames of a loud one.
pub fn voiced(x: &[i16]) -> Vec<f32> {
    const N: usize = RATE / 50;
    let loud: Vec<f32> = x.chunks_exact(N).map(|b| (b.iter().map(|v| (*v as f32 / 32768.0).powi(2)).sum::<f32>() / N as f32).sqrt()).collect();
    if loud.is_empty() { return vec![] }
    let mut sorted = loud.clone();
    sorted.sort_unstable_by(f32::total_cmp);
    let least = (sorted[(sorted.len()-1) * 95 / 100] * 0.1).max(0.0015);
    let mut out = Vec::with_capacity(x.len());
    for (i, b) in x.chunks_exact(N).enumerate() {
        if loud[i.saturating_sub(3)..(i + 4).min(loud.len())].iter().any(|v| *v >= least) {
            out.extend(b.iter().map(|v| *v as f32 / 32768.0))
        }
    }
    out
}

/// Twelve seconds of speech, at most forty seconds in all.
pub fn listen(rx: &Receiver<Vec<i16>>, stop: &Stop, tell: &mut dyn FnMut(f32)) -> Res<Vec<f32>> {
    let mut sound = vec![];
    let start = Instant::now();
    let mut last = 0;
    tell(0.0);
    while start.elapsed().as_secs() < 40 && sound.len() < RATE * 40 {
        if stop.load(SeqCst) { return Err("Stopped.".into()) }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(b) => sound.extend(b),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break,
        }
        if sound.len() >= last + RATE / 5 {
            last = sound.len();
            let v = voiced(&sound);
            tell((v.len() as f32 / (12 * RATE) as f32).min(1.0));
            if v.len() >= 12 * RATE { return Ok(v) }
        }
    }
    Ok(voiced(&sound))
}

fn even(mut v: Vec<f32>) -> Option<Vec<f32>> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !n.is_finite() || n <= 0.0 { return None }
    for x in &mut v { *x /= n }
    Some(v)
}
fn alike(a: &[f32], b: &[f32]) -> f32 {
    if a.len() == b.len() { a.iter().zip(b).map(|(x, y)| x * y).sum() } else { 0.0 }
}

/// Each part has to fit the average, or there may have been two people talking.
pub fn learn(sound: &[f32], mut of: impl FnMut(&[f32]) -> Res<Vec<f32>>) -> Res<Vec<f32>> {
    if sound.len() < RATE * 9 { return Err(SHORT.into()) }
    let mut parts = vec![];
    for x in sound.chunks_exact(RATE * 3) {
        if let Some(v) = even(of(x)?) { parts.push(v) }
    }
    if parts.len() < 3 { return Err(SHORT.into()) }
    let mut sum = vec![0.0; parts[0].len()];
    for p in &parts { for (a, b) in sum.iter_mut().zip(p) { *a += b } }
    let m = even(sum).ok_or(SHORT)?;
    if !parts.iter().all(|v| alike(v, &m) > 0.55) { return Err(SHORT.into()) }
    Ok(m)
}

/// Whether it is the same voice, and how alike. From 1.5 seconds on, 0.4 lets in about 1 stranger's sentence in 100 and sends the right person away less than 1 time in 100. A lone "yes" says little about a voice, so there it has to be lower. None when there is nothing to compare.
pub fn same(mine: &[f32], sound: &[f32], of: impl FnOnce(&[f32]) -> Res<Vec<f32>>) -> Option<(bool, f32)> {
    let n = sound.len();
    if n < RATE / 5 { return None }
    let how = alike(mine, &even(of(sound).ok()?)?);
    Some((how >= if n >= RATE * 12 / 10 { 0.4 } else if n >= RATE * 7 / 10 { 0.36 } else { 0.3 }, how))
}
/// Keeps your voice as a row of numbers.
pub fn keep(v: &[f32]) -> Res<()> {
    let f = file();
    let _ = f.parent().map(std::fs::create_dir_all);
    std::fs::write(f, serde_json::to_vec(v).unwrap_or_default()).map_err(|_| "It could not be saved.".into())
}
pub fn forget() {
    let _ = std::fs::remove_file(file());
}

#[test]
fn the_same_reading() {
    if let Ok(s) = std::fs::read_to_string("../app/Sources/Owner.swift") {
        assert_eq!(s.split("static let toRead = \"").nth(1).unwrap().split('"').next().unwrap(), READ);
    }
}
#[test]
fn the_soft_ends_stay() {
    let mut x = vec![0; RATE];
    assert!(voiced(&x).is_empty());
    x[RATE/5..RATE/2].fill(9000);
    assert_eq!(voiced(&x).len(), RATE * 21 / 50);
}
#[test]
fn several_parts_must_agree() {
    let mut x = vec![1.0; 12 * RATE];
    let of = |x: &[f32]| Ok(if x[0] == 1.0 { vec![3.0, 0.0] } else { vec![0.0, 1.0] });
    assert_eq!(learn(&x, of).unwrap(), [1.0, 0.0]);
    x[0] = 0.0;
    assert!(learn(&x, of).is_err() && learn(&x[..9*RATE-1], of).is_err());
    assert!(learn(&x, |_| Ok(vec![0.0])).is_err());
    assert!(even(vec![f32::NAN]).is_none());
    for (ms, score, yes) in [(180, 1.0f32, None), (200, 0.31, Some(true)), (700, 0.31, Some(false)), (1180, 0.37, Some(true)), (1200, 0.37, Some(false)), (1200, 0.41, Some(true))] {
        assert_eq!(same(&[1.0, 0.0], &x[..ms*16], |_| Ok(vec![score, (1.0-score*score).sqrt()])).map(|s| s.0), yes);
    }
    assert!(same(&[1.0], &x, |_| Err(String::new())).is_none());
}
