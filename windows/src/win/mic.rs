//! The microphone. It is open only while you hold the key or have him listen.
use crate::{desk::Res, ear::RATE};
use std::sync::{atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, mpsc::Sender, Arc};
use std::time::{Duration, Instant};
use windows::Win32::{Foundation::*, Media::Audio::*, System::Threading::*};

/// Let go of it, and the microphone closes. The last sound is still handed over.
pub struct Mic(Arc<AtomicBool>);
impl Drop for Mic {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}
impl Mic {
    /// Sends the sound in bits of a twentieth of a second. The line ends when the microphone is closed or gone.
    /// Nobody waits for it to open: a headset without a wire needs a second for that. `trouble` gets the reason when it can't.
    pub fn open(to: Sender<Vec<i16>>, trouble: impl Fn(String) + Send + 'static) -> Res<Mic> {
        let off = Arc::new(AtomicBool::new(false));
        let o = off.clone();
        let thread = std::thread::Builder::new().spawn(move || match file() {
            Some(sound) => {
                for b in sound.chunks(RATE / 20) {
                    loud(b);
                    if o.load(Relaxed) || to.send(b.to_vec()).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            None => unsafe {
                if let Err(e) = record(&to, &o) {
                    trouble(e)
                }
            },
        });
        thread.map(|_| Mic(off)).map_err(|_| "Cannot start listening.".into())
    }
}
/// How loud it is right now, from 0 to 1. Only for his face.
pub static LOUD: AtomicU32 = AtomicU32::new(0);
fn loud(b: &[i16]) {
    let sum: f64 = b.iter().map(|s| (*s as f64 / 32768.0).powi(2)).sum();
    let v = ((sum / b.len().max(1) as f64).sqrt() * 9.0).min(1.0) as f32;
    LOUD.store((LOUD.load(Relaxed) as f32 * 0.4 + v * 1000.0 * 0.6) as u32, Relaxed)
}
/// The tests have no microphone. They put a sound file in its place.
fn file() -> Option<Vec<i16>> {
    let f = std::env::var_os("RONIN_MIC").filter(|_| crate::config::testing())?;
    std::fs::read(f).ok().and_then(|b| crate::ear::unwav(&b).ok())
}
unsafe fn record(to: &Sender<Vec<i16>>, off: &AtomicBool) -> Res<()> {
    const BIT: usize = RATE / 20;
    let form = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as _, nChannels: 1, nSamplesPerSec: RATE as _, nAvgBytesPerSec: RATE as u32 * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
    let event = CreateEventW(None, false, false, None).map_err(|_| "Cannot start listening.")?;
    let mut h = HWAVEIN::default();
    // The mapper turns what the microphone gives into what we ask for.
    let e = waveInOpen(Some(&mut h), WAVE_MAPPER, &form, Some(event.0 as usize), None, CALLBACK_EVENT);
    if e != 0 {
        let _ = CloseHandle(event);
        return Err(if waveInGetNumDevs() == 0 { "This PC has no microphone, or it is switched off.".into() } else { format!("The microphone can't be used ({e}). Another program may hold it, or the Windows settings under Privacy, Microphone keep it from desktop apps.") });
    }
    let mut sound = vec![[0i16; BIT]; 8];
    let mut heads: Vec<WAVEHDR> = sound.iter_mut().map(|s| WAVEHDR { lpData: windows::core::PSTR(s.as_mut_ptr() as _), dwBufferLength: BIT as u32 * 2, ..Default::default() }).collect();
    let size = size_of::<WAVEHDR>() as u32;
    for b in &mut heads {
        waveInPrepareHeader(h, b, size);
        waveInAddBuffer(h, b, size);
    }
    let ok = waveInStart(h) == 0;
    let (mut next, mut last) = (0, Instant::now());
    // What is full, in its order. `again`: it is filled once more.
    let mut hand = |again: bool| {
        let mut n = 0;
        while n < heads.len() {
            let b = &mut heads[next];
            // Windows changes it at any time.
            let (flags, len) = (std::ptr::read_volatile(&raw const b.dwFlags), b.dwBytesRecorded as usize / 2);
            if flags & WHDR_DONE == 0 {
                break;
            }
            loud(&sound[next][..len.min(BIT)]);
            if len > 0 && to.send(sound[next][..len.min(BIT)].to_vec()).is_err() {
                return None;
            }
            if again {
                waveInAddBuffer(h, b, size);
            } else {
                b.dwFlags &= !WHDR_DONE
            }
            next = (next + 1) % 8;
            n += 1;
        }
        Some(n)
    };
    while ok && !off.load(Relaxed) {
        WaitForSingleObject(event, 100);
        match hand(true) {
            None => break,
            Some(0) if last.elapsed().as_secs() > 3 => break, // It was pulled out.
            Some(0) => {}
            Some(_) => last = Instant::now(),
        }
    }
    // Gives back all of them, also the one that is half full: your last word may be in it.
    waveInReset(h);
    hand(false);
    for b in &mut heads {
        waveInUnprepareHeader(h, b, size);
    }
    waveInClose(h);
    let _ = CloseHandle(event);
    if ok { Ok(()) } else { Err("The microphone didn't start.".into()) }
}
