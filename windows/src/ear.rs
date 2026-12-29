//! Hearing, on this PC alone: Parakeet in the helper that also runs his voice, fetched once, started when you talk and ended when it has been quiet.
//! A PC with little memory gets a small Whisper model in a program of its own instead, and who had one before keeps it until Parakeet is here.
//! With Whisper, a second, tiny model tells speech from noise. Without it, silence turns into "Thanks for watching".
use crate::{config, desk::Res, fetch, local, served::Served, terms, voice::Pack, wire::{self, Stop}};
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{atomic::Ordering::SeqCst, Mutex};
use std::time::{Duration, Instant};

/// Samples in a second.
pub const RATE: usize = 16_000;
/// Quiet for so long, and its memory goes back to the rest of the computer.
const QUIET: Duration = Duration::from_secs(600);
const BUILD: &str = "b5907";
struct Kind {
    name: &'static str,
    file: fetch::File,
}
/// The better one first. It is no longer fetched: a PC that can run it can run Parakeet.
const KINDS: [Kind; 2] = [
    Kind {
        name: "small",
        file: fetch::File {
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
            size: 190_085_487,
            sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        },
    },
    Kind {
        name: "base",
        file: fetch::File {
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin",
            size: 59_707_625,
            sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        },
    },
];
const GATE: fetch::File = fetch::File {
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin",
    size: 885_098,
    sha256: "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987",
};
#[cfg(not(target_arch = "aarch64"))]
const ENGINE: fetch::File = fetch::File {
    url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",
    size: 9_168_428,
    sha256: "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",
};
#[cfg(target_arch = "aarch64")]
const ENGINE: fetch::File = fetch::File {
    url: "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-win-cpu-arm64.zip",
    size: 4_379_517,
    sha256: "4e522946827dcbc517d3cd7ee8d6cfe760e8143076924ac8513622694aa3ccfd",
};
pub fn dir() -> PathBuf {
    // A test that talks to him uses the real ones.
    if let Some(t) = config::trial().filter(|_| std::env::var_os("RONIN_MIC").is_none()) {
        return t.join("hearing");
    }
    match std::env::var_os("LOCALAPPDATA") {
        Some(a) if cfg!(windows) => PathBuf::from(a).join("Ronin").join("hearing"),
        _ => config::dir().join("hearing"),
    }
}
fn engine() -> PathBuf {
    dir().join(format!("engine-{BUILD}"))
}
fn server() -> PathBuf {
    engine().join(if cfg!(windows) { "whisper-server.exe" } else { "whisper-server" })
}
fn gate() -> PathBuf {
    dir().join("speech.bin")
}
fn whole(p: PathBuf, f: &fetch::File) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.len() == f.size)
}
impl Kind {
    fn path(&self) -> PathBuf {
        dir().join(format!("{}.bin", self.name))
    }
}
fn kind() -> &'static Kind {
    KINDS.iter().find(|k| whole(k.path(), &k.file)).unwrap_or(&KINDS[1])
}
/// Parakeet is here.
pub fn best() -> bool {
    Pack::Ears.here()
}
/// The tests try both, whatever PC they run on. 1: as on a small PC, 2: as on a strong one.
pub static AS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// This PC has the memory and the cores for Parakeet. With two cores it still takes half as long as Whisper.
pub fn strong() -> bool {
    match AS.load(SeqCst) {
        0 => {
            let p = crate::pc::now();
            cfg!(windows) && p.memory >= 7 << 30 && p.cores >= 2
        }
        n => n == 2,
    }
}
/// Which one he hears with, or would.
pub fn name() -> &'static str {
    if best() || !small() && strong() { "Parakeet Ultra" } else { "Whisper" }
}
/// He can hear on this PC.
pub fn here() -> bool {
    best() || small()
}
/// One of the Whisper models is here.
fn small() -> bool {
    server().is_file() && whole(gate(), &GATE) && KINDS.iter().any(|k| whole(k.path(), &k.file))
}
/// How much there is to fetch, in words.
pub fn size() -> String {
    if strong() {
        return Pack::Ears.size();
    }
    format!("{} MB", (kind().file.size + ENGINE.size + GATE.size) / 1_000_000)
}
/// The parts of the engine that he needs, and the folder they came in. Every file for a processor stays: it picks the one that suits this computer.
fn unpack(zip: &std::path::Path, new: &std::path::Path) -> Res<PathBuf> {
    fetch::unzip(zip, new, &|n| {
        let n = n.rsplit('/').next().unwrap_or("").to_lowercase();
        n == "whisper-server.exe" || n == "whisper.dll" || n.ends_with(".dll") && (n.starts_with("ggml") || n.starts_with("libomp"))
    })?;
    [new.join("Release"), new.to_path_buf()].into_iter().find(|d| d.join("whisper-server.exe").is_file()).ok_or("The engine for hearing is not in its package.".into())
}
/// Fetches what is missing and tries it once. What is here already is not fetched again.
pub fn get(stop: &Stop, tell: &mut dyn FnMut(String)) -> Res<()> {
    if strong() {
        return parakeet(stop, tell);
    }
    let (k, all) = (kind(), (kind().file.size + ENGINE.size + GATE.size) as f64);
    std::fs::create_dir_all(dir()).map_err(|e| format!("I can't make the folder for it: {e}"))?;
    let mut before = 0;
    let mut last = Instant::now() - Duration::from_secs(9);
    let mut far = |n: u64| {
        if last.elapsed().as_millis() > 400 {
            last = Instant::now();
            tell(format!("Getting his hearing: {} %", (n as f64 / all * 100.0) as u32));
        }
    };
    if !server().is_file() {
        let (zip, new) = (dir().join("engine.zip"), dir().join("engine.new"));
        fetch::get(&ENGINE, &zip, stop, &mut far)?;
        let _ = std::fs::remove_dir_all(&new);
        let from = unpack(&zip, &new)?;
        let _ = std::fs::remove_dir_all(engine());
        std::fs::rename(&from, engine()).map_err(|e| format!("I can't put it in its place: {e}"))?;
        let _ = std::fs::remove_dir_all(&new);
        let _ = std::fs::remove_file(&zip);
    }
    for (f, p) in [(&GATE, gate()), (&k.file, k.path())] {
        before += if p == gate() { ENGINE.size } else { GATE.size };
        fetch::get(f, &p, stop, &mut |n| far(before + n))?;
    }
    tell("Trying it out".into());
    // Started once, so a part that is missing on this computer is known now and not when you talk.
    hear(&vec![0; RATE], &[], stop).map(|_| ())
}
/// Fetches Parakeet and tries it once. Then the Whisper model that was here before has nothing left to do.
fn parakeet(stop: &Stop, tell: &mut dyn FnMut(String)) -> Res<()> {
    if !best() {
        Pack::Ears.get(stop, &mut |x| tell(if x < 1.0 { format!("Getting his hearing: {} %", (x * 100.0) as u32) } else { "Unpacking it".into() }))?;
    }
    tell("Trying it out".into());
    // Loud enough that it isn't skipped as silence.
    let r = pieces(&vec![30; RATE], stop);
    if r.is_err() {
        // He goes on with the one he had.
        let _ = std::fs::remove_dir_all(Pack::Ears.path());
        return r.map(|_| ());
    }
    end();
    for p in KINDS.iter().map(Kind::path).chain([gate()]) {
        let _ = std::fs::remove_file(p);
    }
    let _ = std::fs::remove_dir_all(engine());
    Ok(())
}
pub fn remove() -> Res<()> {
    end();
    match std::fs::remove_dir_all(dir()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("I can't remove all of it: {e}")),
        _ => Ok(()),
    }
}

struct Live {
    served: Served,
    url: String,
    /// It looks closer at when each word was said, which takes half as long again: for videos, not for talking.
    close: bool,
    used: Instant,
}
static LIVE: Mutex<Option<Live>> = Mutex::new(None);
pub fn end() {
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    #[cfg(windows)]
    crate::win::sherpa::deaf();
}
/// What Parakeet makes of at most forty seconds: the words, and when they were said.
fn pieces(_sound: &[i16], _stop: &Stop) -> Res<serde_json::Value> {
    #[cfg(windows)]
    return crate::win::sherpa::words(_sound, _stop);
    #[cfg(not(windows))]
    Err("Parakeet only runs on Windows.".into())
}
/// Long speech is cut in quiet places: half a minute at a time is what Parakeet is good at.
fn parts(x: &[i16]) -> Vec<&[i16]> {
    let (mut l, mut x) = (vec![], x);
    while x.len() > 25 * RATE {
        let loud = |a: usize| x[a..a + RATE / 10].iter().map(|v| (*v as i64).pow(2)).sum::<i64>();
        let at = (15 * RATE..25 * RATE - RATE / 10).step_by(RATE / 20).min_by_key(|a| loud(*a)).unwrap() + RATE / 20;
        l.push(&x[..at]);
        x = &x[at..];
    }
    l.push(x);
    l
}
/// Its pieces of words put together, in the form Whisper gives them for videos.
fn spelled(v: &serde_json::Value) -> serde_json::Value {
    let mut l: Vec<(String, f64, f64)> = vec![];
    let num = |k: &str, i: usize| v[k][i].as_f64().unwrap_or(0.0);
    for (i, p) in v["pieces"].as_array().into_iter().flatten().enumerate() {
        let (p, at) = (p.as_str().unwrap_or(""), num("at", i));
        if l.is_empty() || p.starts_with([' ', '\u{2581}']) {
            l.push((String::new(), at, at));
        }
        let w = l.last_mut().unwrap();
        w.0 += p.trim_start_matches([' ', '\u{2581}']);
        // The pause before a comma belongs to nobody.
        if p.chars().any(char::is_alphanumeric) {
            w.2 = at + num("long", i);
        }
    }
    let words: Vec<_> = l.iter().map(|w| serde_json::json!({"word": format!(" {}", w.0), "start": w.1, "end": w.2, "t_dtw": w.2 * 100.0})).collect();
    let (a, b) = (l.first().map_or(0.0, |w| w.1), l.last().map_or(0.0, |w| w.2));
    let text = v["text"].as_str().unwrap_or("").trim();
    serde_json::json!({"text": text, "segments": if l.is_empty() { vec![] } else { vec![serde_json::json!({"text": text, "start": a, "end": b, "words": words})] }})
}
/// Gets ready while you still take a breath.
pub fn warm() {
    let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(|| {
        if best() && pieces(&[9; RATE / 2], &Stop::default()).is_ok() {
            return;
        }
        let _ = awake(&mut LIVE.lock().unwrap_or_else(|e| e.into_inner()), false, &Stop::default());
    });
}
fn awake(g: &mut Option<Live>, close: bool, stop: &Stop) -> Res<()> {
    if let Some(l) = g.as_mut() {
        if l.served.alive() && l.close == close {
            l.used = Instant::now();
            return Ok(());
        }
    }
    *g = None;
    if !here() {
        return Err("I can't hear on this PC yet.".into());
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| format!("Hearing found no free port: {e}"))?.port();
    // It knows no key, so the way to it is one that nobody can guess.
    let way = format!("/{}", local::secret());
    let cores = crate::pc::now().cores.clamp(1, 6).to_string();
    let (port_text, model, gate) = (port.to_string(), kind().path().to_string_lossy().into_owned(), gate().to_string_lossy().into_owned());
    #[cfg(windows)]
    let english = crate::win::english();
    #[cfg(not(windows))]
    let english = true;
    let mut args: Vec<String> = ["-m", &model, "-vm", &gate, "--host", "127.0.0.1", "--port", &port_text, "--request-path", &way, "-t", &cores, "-ng", "-l", if english { "en" } else { "auto" }].map(String::from).into();
    if close {
        args.extend(["-nfa", "--dtw", kind().name].map(String::from));
    }
    let mut l = Live { served: Served::start(&server(), &args, &[("RONIN_WAY", &way)])?, url: format!("http://127.0.0.1:{port}{way}"), close, used: Instant::now() };
    let (a, t) = (wire::agent(stop, 0), Instant::now());
    loop {
        if stop.load(SeqCst) {
            return Err("Stopped.".into());
        }
        if a.get(format!("{}/health", l.url)).config().timeout_global(Some(Duration::from_secs(5))).build().call().is_ok_and(|r| r.status().is_success()) {
            if !l.served.listens(port) {
                return Err("Another program answered in place of the hearing. Try again.".into());
            }
            break;
        }
        if !l.served.alive() {
            return Err(format!("Hearing didn't start. {}", l.served.words()));
        }
        if t.elapsed().as_secs() > 60 {
            return Err("Hearing took too long to start.".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let url = l.url.clone();
    *g = Some(l);
    // One thread that sleeps, only while it runs.
    let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));
        let mut g = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref() {
            Some(l) if l.url == url && l.used.elapsed() < QUIET => {}
            Some(l) if l.url != url => return,
            _ => return *g = None,
        }
    });
    Ok(())
}
/// The sound as a file, and what to do with it.
fn form(sound: &[i16], parts: &[(&str, String)]) -> (String, Vec<u8>) {
    let mark = local::secret();
    let mut b = vec![];
    for (k, v) in parts {
        b.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes());
    }
    b.extend(format!("--{mark}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n").bytes());
    b.extend(wav(sound));
    b.extend(format!("\r\n--{mark}--\r\n").bytes());
    (format!("multipart/form-data; boundary={mark}"), b)
}
pub fn wav(sound: &[i16]) -> Vec<u8> {
    wav_at(sound, RATE as u32)
}
pub fn wav_at(sound: &[i16], rate: u32) -> Vec<u8> {
    let n = sound.len() as u32 * 2;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + n).to_le_bytes());
    b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(b"\x02\0\x10\0data");
    b.extend(n.to_le_bytes());
    sound.iter().for_each(|s| b.extend(s.to_le_bytes()));
    b
}
/// Three times as many samples, and the same on both sides: what a video wants.
pub fn wide(b: &[i16]) -> Vec<i16> {
    let next = |i: usize| b[(i + 1).min(b.len() - 1)] as i32;
    (0..b.len() * 3).flat_map(|i| [((b[i / 3] as i32 * (3 - i as i32 % 3) + next(i / 3) * (i as i32 % 3)) / 3) as i16; 2]).collect()
}
/// The sound in a file of 16 bits, 16,000 samples a second, one channel. For the tests.
pub fn unwav(b: &[u8]) -> Res<Vec<i16>> {
    if b.get(..4) != Some(b"RIFF") {
        return Err("This is no sound file.".into());
    }
    let word = |i: usize| b.get(i..i + 4).map_or(0, |w| u32::from_le_bytes(w.try_into().unwrap()) as usize);
    let mut i = 12;
    while i + 8 <= b.len() {
        let n = word(i + 4);
        if &b[i..i + 4] == b"fmt " && (word(i + 12) != RATE || word(i + 8) != 0x1_0001) {
            return Err("The sound must have one channel and 16,000 samples a second.".into());
        }
        if &b[i..i + 4] == b"data" {
            return Ok(b[i + 8..(i + 8 + n).min(b.len())].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect());
        }
        i += 8 + n + n % 2;
    }
    Err("There is no sound in it.".into())
}
/// Shown to it before the sound: the names it may hear, then commands as people say them. What stands last counts most.
fn hint(names: &[String]) -> String {
    let mut s = String::new();
    for n in names {
        if s.len() + n.len() > 420 {
            break;
        }
        s += if s.is_empty() { "Names: " } else { ", " };
        s += n;
    }
    let end = if s.is_empty() { "" } else { ". " };
    s + end + "Stop. Yes. No. New tab. Scroll down. Go back. Close this window. Open Notepad. "
}
/// The same sentence over and over is a slip of the model, not of yours.
fn once(t: &str) -> String {
    let t = crate::text::swap(t, r"\s+", " ").trim().to_string();
    let l: Vec<&str> = t.split_inclusive(['.', '!', '?']).map(str::trim).filter(|s| !s.is_empty()).collect();
    let bare = |s: &str| crate::sound::key(s);
    if l.len() > 1 && l.iter().all(|s| bare(s) == bare(l[0]) || !bare(s).is_empty() && bare(l[0]).starts_with(&bare(s))) { l[0].into() } else { t }
}
/// The words in this sound; nothing when nobody speaks.
pub fn hear(sound: &[i16], names: &[String], stop: &Stop) -> Res<String> {
    if best() {
        let l: Res<Vec<_>> = parts(sound).into_iter().map(|p| Ok(pieces(p, stop)?["text"].as_str().unwrap_or("").trim().to_string())).collect();
        if l.is_ok() || !small() || stop.load(SeqCst) {
            return l.map(|l| l.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" "));
        }
    }
    // It always looks at half a minute. Told how much of that is sound, it is five times as fast; the small one then needs some more, or it repeats itself.
    let need = sound.len() * 50 / RATE;
    let room = if need > 1400 { 0 } else if kind().name == "small" { (need + 64).clamp(256, 1500) } else { (need + 400).clamp(768, 1500) };
    let (kind, body) = form(sound, &[
        ("response_format", "json".into()), ("temperature", "0".into()), ("temperature_inc", "0.2".into()), ("no_timestamps", "true".into()), ("suppress_nst", "true".into()),
        ("vad", "true".into()), ("audio_ctx", room.to_string()), ("prompt", hint(names)),
    ]);
    let v = transcribe(kind, body, false, stop)?;
    v["text"].as_str().map(once).ok_or("Hearing gave no answer.".into())
}
/// The same hearing, with the times left in. Never fetch anything for a video.
pub fn timed(sound: &[i16], stop: &Stop) -> Res<serde_json::Value> {
    if best() {
        let r = pieces(sound, stop).map(|v| spelled(&v));
        if r.is_ok() || !small() || stop.load(SeqCst) {
            return r;
        }
    }
    let (kind, body) = form(sound, &[
        ("response_format", "verbose_json".into()), ("temperature", "0".into()), ("suppress_nst", "true".into()),
        ("no_timestamps", "false".into()), ("token_timestamps", "true".into()), ("split_on_word", "true".into()), ("max_len", "1".into()),
    ]);
    transcribe(kind, body, true, stop)
}
fn transcribe(kind: String, body: Vec<u8>, close: bool, stop: &Stop) -> Res<serde_json::Value> {
    let mut g = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    awake(&mut g, close, stop)?;
    let l = g.as_mut().expect("just started");
    let r = wire::agent(stop, 0).post(format!("{}/inference", l.url)).config().timeout_global(Some(Duration::from_secs(120))).build().header("content-type", kind).send(&body[..]);
    let r = r.map_err(|e| format!("Hearing broke off: {e}"))?;
    let ok = r.status().is_success();
    let mut t = String::new();
    let _ = r.into_body().into_reader().take(1_000_000).read_to_string(&mut t);
    l.used = Instant::now();
    let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
    match v["text"].as_str() {
        Some(_) if ok => Ok(v),
        _ => Err(format!("Hearing broke off: {}", crate::text::first(&t, 200))),
    }
}

/// Finds where you begin to talk and how long you have been quiet.
pub struct Cut {
    pub sound: Vec<i16>,
    part: Vec<i16>,
    /// How loud the room is without you.
    floor: f32,
    /// Which of the last eight bits of sound were loud.
    loud: u8,
    pub talking: bool,
    /// Where in `sound` you were last loud.
    pub end: usize,
}
const BIT: usize = RATE * 3 / 100;
impl Cut {
    pub fn new() -> Cut {
        Cut { sound: vec![], part: vec![], floor: 0.01, loud: 0, talking: false, end: 0 }
    }
    pub fn add(&mut self, x: &[i16]) {
        self.part.extend(x);
        let part = std::mem::take(&mut self.part);
        for b in part.chunks(BIT) {
            if b.len() < BIT {
                self.part = b.into();
                break;
            }
            let v = (b.iter().map(|s| (*s as f32 / 32768.0).powi(2)).sum::<f32>() / BIT as f32).sqrt();
            self.floor = if v < self.floor { v.max(0.0005) } else { (self.floor * 1.003).min(0.05) };
            self.sound.extend(b);
            let loud = v > (self.floor * 3.0).max(0.004);
            self.loud = self.loud << 1 | loud as u8;
            if loud {
                self.end = self.sound.len()
            }
            // One click of a key is no word.
            self.talking |= self.loud.count_ones() >= 4;
            if !self.talking && self.sound.len() > RATE {
                self.sound.drain(..self.sound.len() - RATE / 2);
                self.end = self.end.min(self.sound.len());
            }
        }
    }
    /// Seconds since you were last loud.
    pub fn still(&self) -> f32 {
        (self.sound.len() - self.end) as f32 / RATE as f32
    }
    fn next(&mut self) {
        (self.sound, self.end, self.loud, self.talking) = (vec![], 0, 0, false);
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// The words so far; they may still change.
    Part(String),
    Said(String),
    /// A sentence in somebody else's voice, and how alike it was to yours.
    Other(f32),
    Trouble(String),
}
type Ear<'a> = &'a mut dyn FnMut(&[i16]) -> Res<String>;
/// Hands over one sentence at a time until the sound ends. A pause ends one, a longer pause when it sounds as if more is coming.
pub fn listen(rx: &Receiver<Vec<i16>>, ear: Ear, tell: &dyn Fn(Heard)) {
    listen_for(rx, ear, &|_| None, tell)
}
/// `yours`: whether this stretch of sound is your voice, if that can be told. "Stop" works for everybody.
pub fn listen_for(rx: &Receiver<Vec<i16>>, ear: Ear, yours: &dyn Fn(&[i16]) -> Option<(bool, f32)>, tell: &dyn Fn(Heard)) {
    let mut cut = Cut::new();
    // What was made of the sound up to where, since when it is the same, and how long that took.
    let (mut text, mut at, mut same, mut took) = (String::new(), 0, 0, Duration::ZERO);
    let mut idle = 0;
    while let Ok(x) = rx.recv() {
        cut.add(&x);
        while let Ok(x) = rx.try_recv() {
            cut.add(&x)
        }
        if !cut.talking {
            // Three minutes without a word: you have gone, or forgot that the microphone is on.
            idle += x.len();
            if idle > 180 * RATE {
                return;
            }
            continue;
        }
        idle = 0;
        let (still, long) = (cut.still(), cut.sound.len() > 27 * RATE);
        let pause = still >= 0.4 || long;
        if pause && at != cut.end || !pause && took.as_millis() < 700 && cut.sound.len() > at.max(same) + RATE {
            let t = Instant::now();
            let new = match ear(&cut.sound) {
                Ok(n) => terms::tidy(&n),
                Err(e) => {
                    tell(Heard::Trouble(e));
                    return;
                }
            };
            took = t.elapsed();
            at = if pause { cut.end } else { cut.sound.len() };
            if new != text {
                (text, same) = (new, cut.sound.len());
                if !text.is_empty() {
                    tell(Heard::Part(text.clone()))
                }
            }
        }
        // In a loud room there is no silence. There, words that stop coming end the sentence.
        let dry = !pause && !text.is_empty() && at > same + RATE * 8 / 5;
        let need = if terms::whole(&text) { 0.4 } else if terms::unfinished(&text) { 1.8 } else if text.split(' ').count() > 3 { 0.5 } else { 0.7 };
        if long || dry || pause && still >= need {
            if !text.is_empty() {
                let t = std::mem::take(&mut text);
                match yours(&cut.sound) {
                    Some((false, how)) => {
                        if crate::said::halts(&t) {
                            tell(Heard::Part(t))
                        }
                        tell(Heard::Other(how))
                    }
                    _ => tell(Heard::Said(t)),
                }
            }
            cut.next();
            (at, same) = (0, 0);
        }
    }
}
/// For as long as you hold the key: everything until the sound ends is one request.
pub fn held(rx: &Receiver<Vec<i16>>, ear: Ear, tell: &dyn Fn(Heard)) {
    let (mut sound, mut at, mut took) = (vec![], 0, Duration::ZERO);
    while let Ok(x) = rx.recv() {
        sound.extend(x);
        while let Ok(x) = rx.try_recv() {
            sound.extend(x)
        }
        if took.as_millis() < 700 && sound.len() > at + RATE && sound.len() < 27 * RATE {
            at = sound.len();
            let t = Instant::now();
            if let Some(t) = ear(&sound).ok().filter(|t| !t.is_empty()) {
                tell(Heard::Part(terms::tidy(&t)))
            }
            took = t.elapsed();
        }
    }
    if sound.len() < RATE / 5 {
        return tell(Heard::Said(String::new()));
    }
    tell(match ear(&sound) {
        // Windows gives nothing but zeros when it keeps the microphone from us.
        Ok(t) if t.is_empty() && sound.iter().all(|s| *s == 0) => Heard::Trouble("The microphone gives no sound. Look in the Windows settings under Privacy, Microphone, whether desktop apps may use it.".into()),
        Ok(t) => Heard::Said(terms::tidy(&t)),
        Err(e) => Heard::Trouble(e),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    /// A voice for so many seconds, or a quiet room.
    fn some(s: f32, loud: bool) -> Vec<i16> {
        (0..(s * RATE as f32) as usize).map(|i| if loud { ((i as f32 * 0.2).sin() * 6000.0) as i16 } else { (i % 7) as i16 * 4 }).collect()
    }
    fn run(what: &[(f32, bool)], say: &[&str]) -> Vec<Heard> {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut all = vec![];
        what.iter().for_each(|(s, l)| all.extend(some(*s, *l)));
        // One bit at a time, as a microphone does.
        let out = RefCell::new(vec![]);
        let mut n = 0;
        let mut ear = |_: &[i16]| {
            n += 1;
            Ok(say[(n - 1).min(say.len() - 1)].to_string())
        };
        std::thread::spawn(move || all.chunks(800).for_each(|c| {
            let _ = tx.send(c.to_vec());
            std::thread::sleep(Duration::from_micros(300));
        }));
        listen(&rx, &mut ear, &|h| out.borrow_mut().push(h));
        out.into_inner()
    }
    fn said(l: &[Heard]) -> Vec<&str> {
        l.iter().filter_map(|h| if let Heard::Said(t) = h { Some(&t[..]) } else { None }).collect()
    }
    #[test]
    fn a_pause_ends_a_sentence() {
        assert_eq!(said(&run(&[(1.0, false), (0.8, true), (1.2, false)], &["Scroll down."])), ["Scroll down."]);
        // A short breath after "and" does not.
        assert_eq!(said(&run(&[(0.5, false), (0.8, true), (1.0, false), (0.8, true), (2.2, false)], &["open my mail and", "open my mail and read it"])), ["open my mail and read it"]);
        // Two sentences, and a click between them.
        let l = run(&[(0.5, false), (0.8, true), (1.5, false), (0.05, true), (1.0, false), (0.8, true), (1.5, false)], &["Stop."]);
        assert_eq!(said(&l), ["Stop.", "Stop."]);
        // Noise without words says nothing.
        assert!(run(&[(0.5, false), (0.9, true), (1.5, false)], &[""]).is_empty());
    }
    #[test]
    fn a_loud_room_has_no_silence() {
        assert_eq!(said(&run(&[(0.3, false), (6.0, true)], &["turn it down"])).first(), Some(&"turn it down"));
    }
    #[test]
    fn sound_and_words() {
        let s = some(0.1, true);
        assert_eq!(unwav(&wav(&s)).unwrap(), s);
        assert!(unwav(b"RIFFxxxxWAVEfmt \x10\0\0\0\x01\0\x02\0\x80>\0\0").is_err() && unwav(b"no").is_err());
        for (a, b) in [("Yes. Yes. Yes.", "Yes."), ("Stop. Go on.", "Stop. Go on."), ("scroll down. scroll down. scroll", "scroll down."), ("No", "No"), (" a \n b ", "a b"), ("Open it. Open it", "Open it.")] {
            assert_eq!(once(a), b);
        }
        assert!(hint(&[]).starts_with("Stop.") && hint(&["Zerodha".into()]).starts_with("Names: Zerodha. Stop."));
        assert!(hint(&vec!["abcdefghij".into(); 90]).len() < 560);
    }
    #[test]
    fn pieces_make_words() {
        let v = spelled(&serde_json::json!({"text": " So, um, Obsidian.", "pieces": [" So", ",", " um", ",", " Ob", "sidi", "an", "."], "at": [0.0, 0.4, 0.56, 0.9, 1.2, 1.4, 1.6, 1.8], "long": [0.32, 0.08, 0.32, 0.08, 0.16, 0.16, 0.08, 0.08]}));
        let w = v["segments"][0]["words"].as_array().unwrap();
        assert_eq!(w.iter().map(|w| w["word"].as_str().unwrap()).collect::<Vec<_>>(), [" So,", " um,", " Obsidian."]);
        assert!((w[0]["end"].as_f64().unwrap() - 0.32).abs() < 1e-6 && w[2]["start"] == 1.2 && (w[2]["end"].as_f64().unwrap() - 1.68).abs() < 1e-6);
        assert_eq!(v["text"], "So, um, Obsidian.");
        assert_eq!(spelled(&serde_json::json!({"text": ""}))["segments"], serde_json::json!([]));
        // Long speech is cut where it is quiet, and nothing is lost.
        let long = [some(20.0, true), some(0.5, false), some(25.0, true)].concat();
        let l = parts(&long);
        assert_eq!(l.iter().map(|p| p.len()).sum::<usize>(), long.len());
        assert!(l.len() == 3 && (20 * RATE..20 * RATE + RATE / 2 + 1).contains(&l[0].len()), "{:?}", l.iter().map(|p| p.len()).collect::<Vec<_>>());
        assert_eq!(parts(&long[..RATE]).len(), 1);
    }
    #[test]
    fn what_was_held_is_one_request() {
        for (all, want) in [(some(0.5, true), Heard::Said("open it".into())), (vec![0; 8000], Heard::Said("open it".into()))] {
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(all).unwrap();
            std::mem::drop(tx);
            let out = RefCell::new(vec![]);
            held(&rx, &mut |_| Ok("... open it".into()), &|h| out.borrow_mut().push(h));
            assert_eq!(out.into_inner().last(), Some(&want));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(vec![0; 8000]).unwrap();
        std::mem::drop(tx);
        held(&rx, &mut |_| Ok(String::new()), &|h| assert!(matches!(h, Heard::Trouble(t) if t.contains("Privacy"))));
    }
}
