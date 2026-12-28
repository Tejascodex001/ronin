//! Records the whole screen, with the pointer, until it is told to stop. Nothing beside it is needed.
use super::{err, media::{Canvas, Film, Media}, mic::Mic};
use crate::{desk::Res, ear, film::paint::Frame, recorder::State};
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::SeqCst}, mpsc, Arc, Mutex}, thread::JoinHandle, time::{Duration, Instant}};
use windows::Win32::{Foundation::POINT, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

struct Live {
    file: PathBuf,
    began: Instant,
    off: Arc<AtomicBool>,
    work: JoinHandle<Res<()>>,
}
static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// Four hours at most, so one that was forgotten doesn't fill the disk.
const MOST: u64 = 14_400;

pub fn act(start: Option<(&Path, bool)>) -> Res<State> {
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    match start {
        Some(_) if live.as_ref().is_some_and(|l| !l.work.is_finished()) => Ok(State::Busy),
        Some((p, sound)) => {
            let off = Arc::new(AtomicBool::new(false));
            let (tell, ready) = mpsc::channel();
            let (file, o) = (p.to_path_buf(), off.clone());
            let work = std::thread::Builder::new().spawn(move || film(&file, sound, &o, &tell)).map_err(|_| "The recorder didn't start.")?;
            // It says so when the first picture is in the file. Without a word it has ended, and tells why.
            if ready.recv_timeout(Duration::from_secs(10)).is_err() {
                off.store(true, SeqCst);
                let why = work.join().ok().and_then(|r| r.err()).unwrap_or("it gave no picture.".into());
                let _ = std::fs::remove_file(p);
                return Err(format!("The recorder didn't start: {why}"));
            }
            *live = Some(Live { file: p.into(), began: Instant::now(), off, work });
            Ok(State::Started)
        }
        None => {
            let Some(l) = live.take() else { return Ok(State::Off) };
            let over = l.work.is_finished();
            let n = l.began.elapsed().as_secs();
            l.off.store(true, SeqCst);
            match l.work.join() {
                Ok(Ok(())) if over => Ok(State::Over(l.file)),
                Ok(Ok(())) => Ok(State::Saved(l.file, n)),
                Ok(Err(e)) => Err(format!("The recorder didn't save the recording: {e}")),
                Err(_) => Err("The recorder didn't save the recording.".into()),
            }
        }
    }
}
struct Screen(HDC);
impl Drop for Screen {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0); }
    }
}
/// The main screen as it is now, with the pointer on it.
fn shot(to: &Canvas, (w, h): (i32, i32)) -> Res<Frame> {
    unsafe {
        let from = Screen(GetDC(None));
        let (cw, ch) = (to.size.0 as i32, to.size.1 as i32);
        if (cw, ch) == (w & !1, h & !1) {
            BitBlt(to.dc, 0, 0, cw, ch, Some(from.0), 0, 0, SRCCOPY | CAPTUREBLT).map_err(err)?;
        } else {
            SetStretchBltMode(to.dc, HALFTONE);
            StretchBlt(to.dc, 0, 0, cw, ch, Some(from.0), 0, 0, w, h, SRCCOPY | CAPTUREBLT).ok().map_err(err)?;
        }
        let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as _, ..Default::default() };
        if GetCursorInfo(&mut c).is_ok() && c.flags == CURSOR_SHOWING {
            let mut i = ICONINFO::default();
            if GetIconInfo(c.hCursor.into(), &mut i).is_ok() {
                let POINT { x, y } = c.ptScreenPos;
                let _ = DrawIconEx(to.dc, (x - i.xHotspot as i32) * cw / w, (y - i.yHotspot as i32) * ch / h, c.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
                let _ = DeleteObject(i.hbmMask.into());
                let _ = DeleteObject(i.hbmColor.into());
            }
        }
    }
    Frame::from_raw(to.size.0, to.size.1, to.bytes().to_vec()).ok_or("Windows gave an incomplete picture.".into())
}
fn film(p: &Path, sound: bool, off: &AtomicBool, ready: &mpsc::Sender<()>) -> Res<()> {
    let _media = Media::start()?;
    let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    if screen.0 < 2 || screen.1 < 2 {
        return Err("this PC has no screen.".into());
    }
    let k = (3840. / screen.0.max(screen.1) as f64).min(1.);
    let even = |v: i32| (v as f64 * k) as u32 & !1;
    let canvas = Canvas::new(even(screen.0), even(screen.1))?;
    let (tx, heard) = mpsc::channel();
    let (why, trouble) = mpsc::channel();
    let _mic = if sound { Some(Mic::open(tx, move |e| { let _ = why.send(e); })?) } else { None };
    // A computer without a microphone says so at once.
    if let Some(e) = sound.then(|| trouble.recv_timeout(Duration::from_millis(400)).ok()).flatten() {
        return Err(e);
    }
    let mut film = Film::new(p, canvas.size, 30., sound)?;
    // What was said before the first picture belongs to no picture.
    heard.try_iter().for_each(drop);
    let began = Instant::now();
    let mut told = false;
    while !off.load(SeqCst) && began.elapsed().as_secs() < MOST {
        let now = began.elapsed().as_secs_f64();
        // A locked screen gives no picture. The film goes on with the last one.
        if let Ok(f) = shot(&canvas, screen) {
            film.picture(&f, now, 1. / 30.)?;
            if !told {
                told = true;
                let _ = ready.send(());
            }
        }
        if sound {
            for bit in heard.try_iter() {
                if (film.heard as f64) < (now + 0.3) * 48000. {
                    film.sound(&ear::wide(&bit))?;
                }
            }
            // A microphone that gives nothing must not hold up the film.
            let behind = (now - 0.5) * 48000. - film.heard as f64;
            if behind > 0. {
                film.sound(&vec![0; behind as usize * 2])?;
            }
        }
        std::thread::sleep(Duration::from_secs_f64((1. / 30. - (began.elapsed().as_secs_f64() - now)).max(0.001)));
    }
    film.end()
}
