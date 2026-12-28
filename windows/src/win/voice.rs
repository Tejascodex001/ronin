//! He speaks: one sentence after the other, made on a thread of its own and played while the next one is made.
use crate::{config::Config, desk::Res, owner, voice::{self, server, Pack, Sound}, wire::Stop};
use super::sherpa;
use std::{collections::VecDeque, sync::{atomic::Ordering::SeqCst, mpsc::{self, RecvTimeoutError, Sender}, Mutex, MutexGuard, OnceLock}, time::{Duration, Instant}};
use windows::{core::HSTRING, Media::SpeechSynthesis::*, Storage::Streams::*, Win32::{Media::{Audio::*, *}, System::Com::COINIT_MULTITHREADED}};

const HEAD: u32 = size_of::<WAVEHDR>() as u32;
/// The sound card, open from the first sentence until three seconds after the last one.
struct Player {
    h: HWAVEOUT,
    rate: u32,
    line: VecDeque<(Box<WAVEHDR>, Vec<i16>)>,
    /// How many samples were played before the first one in the line.
    past: usize,
}
unsafe impl Send for Player {}
impl Player {
    fn open(rate: u32) -> Option<Player> {
        let form = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as _, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        let mut h = HWAVEOUT::default();
        let ok = unsafe { waveOutOpen(Some(&mut h), WAVE_MAPPER, &form, None, None, CALLBACK_NULL) } == 0;
        ok.then_some(Player { h, rate, line: VecDeque::new(), past: 0 })
    }
    fn put(&mut self, s: &Sound) -> bool {
        let mut b: Vec<i16> = voice::fit(&s.samples, s.rate, self.rate).iter().map(|v| (v * 32767.0) as i16).collect();
        let mut head = Box::new(WAVEHDR { lpData: windows::core::PSTR(b.as_mut_ptr() as _), dwBufferLength: b.len() as u32 * 2, ..Default::default() });
        unsafe {
            if waveOutPrepareHeader(self.h, &mut *head, HEAD) != 0 {
                return false;
            }
            if waveOutWrite(self.h, &mut *head, HEAD) != 0 {
                waveOutUnprepareHeader(self.h, &mut *head, HEAD);
                return false;
            }
        }
        self.line.push_back((head, b));
        true
    }
    /// Takes out what was played, and says how many sentences that were.
    fn done(&mut self) -> usize {
        let mut n = 0;
        // Windows changes it at any time.
        while self.line.front().is_some_and(|b| unsafe { std::ptr::read_volatile(&raw const b.0.dwFlags) } & WHDR_DONE != 0) {
            let (mut head, b) = self.line.pop_front().unwrap();
            unsafe { waveOutUnprepareHeader(self.h, &mut *head, HEAD) };
            self.past += b.len();
            n += 1;
        }
        n
    }
    fn level(&self) -> f32 {
        let Some((_, b)) = self.line.front() else { return 0.0 };
        let mut t = MMTIME { wType: TIME_SAMPLES, ..Default::default() };
        let at = unsafe {
            waveOutGetPosition(self.h, &mut t, size_of::<MMTIME>() as u32);
            match t.wType { TIME_SAMPLES => t.u.sample as usize, TIME_BYTES => t.u.cb as usize / 2, _ => return 0.5 }
        };
        let at = at.saturating_sub(self.past).min(b.len());
        voice::level(&b[at.saturating_sub(1024)..at])
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.h);
            for (head, _) in &mut self.line {
                waveOutUnprepareHeader(self.h, &mut **head, HEAD);
            }
            waveOutClose(self.h);
        }
    }
}
#[derive(Default)]
struct State {
    turn: u64,
    /// How many sentences are still to be said, the one he says now among them.
    waiting: usize,
    /// What he said himself in the last seconds.
    words: Vec<(String, Instant)>,
    over: Option<Instant>,
    player: Option<Player>,
    stop: Stop,
    trouble: String,
    failed: Option<Instant>,
}
impl State {
    fn done(&mut self, n: usize) {
        if n > 0 {
            self.waiting = self.waiting.saturating_sub(n);
            self.over = Some(Instant::now());
        }
    }
    fn look(&mut self) {
        let n = self.player.as_mut().map_or(0, Player::done);
        self.done(n);
        if self.waiting == 0 && self.over.is_none_or(|t| t.elapsed().as_secs() >= 3) {
            self.player = None
        }
    }
}
static STATE: Mutex<Option<State>> = Mutex::new(None);
static LINE: OnceLock<Sender<(u64, String, Config)>> = OnceLock::new();
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g: MutexGuard<Option<State>> = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

/// His words of the last seconds, and how many seconds ago he ended; 0 while he speaks.
pub fn now() -> (String, f32) {
    with(|s| {
        s.look();
        let ended = if s.waiting > 0 { 0.0 } else { s.over.map_or(0.0, |t| t.elapsed().as_secs_f32().max(0.001)) };
        (s.words.iter().map(|w| &w.0[..]).collect::<Vec<_>>().join(" "), ended)
    })
}
/// He has something to say, or says it.
pub fn busy() -> bool {
    with(|s| { s.look(); s.waiting > 0 })
}
/// It can be heard now.
pub fn sounds() -> bool {
    with(|s| { s.look(); s.player.as_ref().is_some_and(|p| !p.line.is_empty()) })
}
/// How loud he is right now, from 0 to 1. For his face.
pub fn level() -> f32 {
    with(|s| s.player.as_ref().map_or(0.0, Player::level))
}
/// Why the voice server did not answer the last time, or empty.
pub fn trouble() -> String {
    with(|s| s.trouble.clone())
}
/// Another server was picked, or you want to try again.
pub fn retry() {
    with(|s| (s.failed, s.trouble) = (None, String::new()))
}
pub fn say(text: &str, c: &Config) {
    let words = voice::clean(text);
    if !words.chars().any(char::is_alphanumeric) {
        return;
    }
    let turn = with(|s| {
        s.look();
        s.words.retain(|w| w.1.elapsed().as_secs() < 40);
        s.words.push((text.into(), Instant::now()));
        s.waiting += 1;
        s.turn
    });
    let line = LINE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(u64, String, Config)>();
        let _ = std::thread::Builder::new().spawn(move || {
            let _com = super::Apartment::enter(COINIT_MULTITHREADED);
            loop {
                let open = with(|s| { s.look(); s.player.is_some() });
                let job = if open { rx.recv_timeout(Duration::from_millis(500)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
                match job {
                    Ok((turn, text, c)) => speak(turn, &text, &c),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(_) => return,
                }
            }
        });
        tx
    });
    let _ = line.send((turn, words, c.clone()));
}
/// Quiet at once, also with what was still to come.
pub fn hush() {
    with(|s| {
        s.look();
        s.turn += 1;
        if s.waiting > 0 {
            s.over = Some(Instant::now())
        }
        s.waiting = 0;
        s.player = None;
        std::mem::take(&mut s.stop).store(true, SeqCst);
    })
}
fn speak(turn: u64, text: &str, c: &Config) {
    let Some(stop) = with(|s| (s.turn == turn).then(|| s.stop.clone())) else { return };
    let sound = make(text, c, &stop);
    with(|s| {
        if s.turn != turn {
            return;
        }
        s.look();
        let ok = sound.is_some_and(|x| {
            if s.player.is_none() {
                s.player = Player::open(x.rate)
            }
            s.player.as_mut().is_some_and(|p| p.put(&x))
        });
        if !ok {
            s.done(1)
        }
    })
}
/// The finished sound for one sentence.
pub fn make(text: &str, c: &Config, stop: &Stop) -> Option<Sound> {
    if c.voice_from == "windows" {
        if let Ok(s) = windows(text, &c.windows_voice) {
            return Some(s);
        }
    }
    // One that just failed is left alone for a minute, so he is not slow each time.
    if c.voice_from == "server" && with(|s| s.failed.is_none_or(|t| t.elapsed().as_secs() > 60)) {
        let r = server::say(&super::WinShell::new(), c, text, stop);
        if stop.load(SeqCst) {
            return None;
        }
        with(|s| (s.failed, s.trouble) = match &r { Ok(_) => (None, String::new()), Err(e) => (Some(Instant::now()), e.clone()) });
        if let Ok(s) = r {
            return Some(s);
        }
    }
    // His own voice steps in, so he never falls silent. Until it is on this PC, that of Windows does.
    if Pack::Ronin.here() {
        let r = sherpa::render(text, c, stop);
        if r.is_ok() || stop.load(SeqCst) {
            return r.ok();
        }
    }
    windows(text, "").ok()
}
/// The voices of Windows: what they are known by, and their names.
pub fn voices() -> Vec<(String, String)> {
    let all = || -> windows::core::Result<Vec<(String, String)>> {
        let _com = super::Apartment::enter(COINIT_MULTITHREADED);
        let mut l = vec![];
        for v in SpeechSynthesizer::AllVoices()? {
            let tag = v.Language()?;
            let speech = windows::Globalization::Language::CreateLanguage(&tag).and_then(|l| l.DisplayName()).unwrap_or(tag);
            l.push((v.Id()?.to_string_lossy(), format!("{} ({})", v.DisplayName()?.to_string_lossy(), speech.to_string_lossy())));
        }
        l.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(l)
    };
    all().unwrap_or_default()
}
fn windows(text: &str, id: &str) -> Res<Sound> {
    let b = || -> windows::core::Result<Vec<u8>> {
        let s = SpeechSynthesizer::new()?;
        if let Some(v) = SpeechSynthesizer::AllVoices()?.into_iter().find(|v| v.Id().is_ok_and(|i| !id.is_empty() && i == id)) {
            s.SetVoice(&v)?
        }
        let s = s.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
        let r = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
        let n = s.Size()? as u32;
        r.LoadAsync(n)?.join()?;
        let mut b = vec![0; n as usize];
        r.ReadBytes(&mut b)?;
        Ok(b)
    };
    server::decode(&b().map_err(super::err)?, "", None).ok_or("The voice of Windows said nothing.".into())
}
/// Whether this was your voice, and how alike it is. None: there is nothing to compare, so it counts as yours.
pub fn yours(sound: &[i16]) -> Option<(bool, f32)> {
    let mine = owner::mine()?;
    owner::same(&mine, &owner::voiced(sound), |x| sherpa::of(x, &Default::default()))
}
