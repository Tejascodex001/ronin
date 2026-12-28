use crate::desk::*;
use std::{
    collections::HashMap,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, BOOL, BSTR, HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        Security::*,
        System::{Com::*, Threading::*},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
};

pub(crate) mod glass;
mod index;
mod behind;
mod input;
pub mod letters;
pub mod menu;
pub mod media;
pub mod mic;
pub mod record;
pub mod note;
mod picture;
pub(crate) mod place;
mod shell;
pub mod sherpa;
mod tree;
pub mod voice;
pub use input::{hotkey, Escape, Hotkey, Key};
pub use shell::{run, startup, WinShell};

fn err(e: windows::core::Error) -> String {
    e.to_string()
}
fn wait(ms: u64) {
    thread::sleep(Duration::from_millis(ms))
}
fn hwnd(id: u64) -> HWND {
    HWND(id as *mut _)
}
fn pid(h: HWND) -> u32 {
    unsafe {
        let mut p = 0;
        GetWindowThreadProcessId(h, Some(&mut p));
        p
    }
}
fn class(h: HWND) -> String {
    unsafe {
        let mut b = [0; 256];
        let n = GetClassNameW(h, &mut b);
        String::from_utf16_lossy(&b[..n as usize])
    }
}
unsafe extern "system" fn collect(h: HWND, data: LPARAM) -> BOOL {
    if IsWindowVisible(h).as_bool() {
        (*(data.0 as *mut Vec<HWND>)).push(h)
    }
    true.into()
}
fn handles(parent: Option<HWND>) -> Vec<HWND> {
    let mut all = vec![];
    let data = LPARAM(&mut all as *mut _ as _);
    unsafe {
        if parent.is_some() {
            let _ = EnumChildWindows(parent, Some(collect), data);
        } else {
            let _ = EnumWindows(Some(collect), data);
        }
    }
    all
}
/// What the maker calls a program ("Microsoft Word" for winword.exe). Looked up once for each.
fn made(path: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::*;
    static SEEN: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(vec![]);
    let mut seen = SEEN.lock().ok()?;
    if let Some(s) = seen.iter().find(|s| s.0 == path) {
        return s.1.clone();
    }
    let read = || unsafe {
        let p = HSTRING::from(path);
        let n = GetFileVersionInfoSizeW(&p, None);
        if n == 0 {
            return None;
        }
        // In words of 32 bits, as Windows wants them lined up.
        let mut b = vec![0u32; (n as usize).div_ceil(4)];
        GetFileVersionInfoW(&p, None, n, b.as_mut_ptr().cast()).ok()?;
        let ask = |k: &str| {
            let (mut at, mut len) = (std::ptr::null_mut(), 0);
            (VerQueryValueW(b.as_ptr().cast(), &HSTRING::from(k), &mut at, &mut len).as_bool() && len > 0).then(|| std::slice::from_raw_parts(at as *const u16, len as usize))
        };
        let t = ask("\\VarFileInfo\\Translation").filter(|t| t.len() >= 2)?;
        let d = ask(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]))?;
        let d = String::from_utf16_lossy(d);
        let d = d.split(['\0', '\n', '\r']).next().unwrap_or("").trim().to_string();
        (!d.is_empty() && d.chars().count() <= 40).then_some(d)
    };
    let d = read();
    seen.push((path.into(), d.clone()));
    d
}
/// The whole path of its file, and whether it runs as administrator.
fn process(p: u32) -> (String, bool) {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p) else {
            return (String::new(), true);
        };
        let mut buf = [0; 2048];
        let mut n = buf.len() as u32;
        let name =
            if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
                .is_ok()
            {
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                String::new()
            };
        let mut token = HANDLE::default();
        let mut level = TOKEN_ELEVATION::default();
        let locked = if OpenProcessToken(h, TOKEN_QUERY, &mut token).is_ok() {
            let failed = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut level as *mut _ as _),
                size_of_val(&level) as _,
                &mut n,
            )
            .is_err();
            let _ = CloseHandle(token);
            failed || level.TokenIsElevated != 0
        } else {
            true
        };
        let _ = CloseHandle(h);
        (name, locked)
    }
}
pub(crate) fn title_of(h: u64) -> String {
    let mut b = [0; 1024];
    let n = unsafe { GetWindowTextW(HWND(h as _), &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}
fn describe(h: HWND) -> Win {
    unsafe {
        let mut b = [0; 1024];
        let n = GetWindowTextW(h, &mut b);
        let title = String::from_utf16_lossy(&b[..n as usize]);
        let p = pid(h);
        let child = if class(h) == "ApplicationFrameWindow" {
            handles(Some(h)).into_iter().map(pid).find(|&x| x != p)
        } else {
            None
        };
        let (path, elevated) = process(child.unwrap_or(p));
        let file = path.rsplit('\\').next().unwrap_or_default();
        let locked =
            (elevated || (child.is_some() && process(p).1)) && !process(GetCurrentProcessId()).1;
        let exe = file.to_lowercase();
        let app = match exe.as_str() {
            "chrome.exe" => "Google Chrome",
            "msedge.exe" => "Microsoft Edge",
            "firefox.exe" => "Firefox",
            "notepad.exe" => "Notepad",
            "calculatorapp.exe" | "calc.exe" | "win32calc.exe" => "Calculator",
            "explorer.exe" => "File Explorer",
            _ => "",
        }
        .to_string();
        let app = if app.is_empty() { made(&path).unwrap_or_else(|| file.get(..file.len().saturating_sub(4)).unwrap_or(file).into()) } else { app };
        Win {
            id: h.0 as _,
            title,
            exe,
            app,
            front: GetForegroundWindow() == h,
            minimised: IsIconic(h).as_bool(),
            locked,
        }
    }
}
fn check(id: u64) -> Res<HWND> {
    checked_window(id).map(|(h, _)| h)
}
fn checked_window(id: u64) -> Res<(HWND, Win)> {
    let h = hwnd(id);
    if pid(h) == 0 || pid(h) == std::process::id() {
        return Err("That window is gone. Look again.".into());
    }
    let win = describe(h);
    if win.locked {
        return Err("That window runs as administrator. Ronin cannot use it.".into());
    }
    Ok((h, win))
}
fn responsive(h: HWND) -> Res<()> {
    unsafe {
        if SendMessageTimeoutW(
            h,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            450,
            None,
        )
        .0 == 0
        {
            return Err("That window is not responding.".into());
        }
    }
    Ok(())
}
fn programs() -> Res<Vec<(String, String)>> {
    use std::os::windows::process::CommandExt;
    let output=std::process::Command::new("powershell.exe").creation_flags(0x08000000)
        .args(["-NoProfile","-NonInteractive","-Command","[Console]::OutputEncoding=[Text.Encoding]::UTF8; ConvertTo-Json -Compress -InputObject @(Get-StartApps)"])
        .output().map_err(|_|"Cannot read the Start menu.")?;
    let rows: Vec<serde_json::Value> =
        serde_json::from_slice(&output.stdout).map_err(|_| "Cannot read the Start menu.")?;
    Ok(rows
        .iter()
        .filter_map(|v| Some((v["Name"].as_str()?.into(), v["AppID"].as_str()?.into())))
        .collect())
}

struct Apartment;
impl Apartment {
    fn enter(mode: COINIT) -> windows::core::Result<Self> {
        unsafe { CoInitializeEx(None, mode).ok()? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

struct Automation {
    ui: Option<IUIAutomation2>,
    requests: [Option<IUIAutomationCacheRequest>; 2],
    trees: HashMap<u64, HashMap<u32, IUIAutomationElement>>,
    next: u32,
    _com: Option<Apartment>,
}
impl Automation {
    pub fn new() -> Self {
        Self {
            ui: None,
            requests: [None, None],
            trees: HashMap::new(),
            next: 0,
            _com: None,
        }
    }
    fn automation(&mut self) -> Res<IUIAutomation2> {
        if let Some(ui) = &self.ui {
            return Ok(ui.clone());
        }
        self._com = Some(Apartment::enter(COINIT_MULTITHREADED).map_err(err)?);
        let ui = unsafe {
            CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .and_then(|ui| {
                    ui.SetConnectionTimeout(800)?;
                    ui.SetTransactionTimeout(1200)?;
                    Ok(ui)
                })
                .map_err(err)?
        };
        self.ui = Some(ui.clone());
        Ok(ui)
    }
    fn element(&self, id: u64, item: u32) -> Res<IUIAutomationElement> {
        check(id)?;
        self.trees
            .get(&id)
            .and_then(|t| t.get(&item))
            .cloned()
            .ok_or_else(|| "That control is gone. Look again.".into())
    }
}
type Job = Box<dyn FnOnce(&mut Automation) + Send>;

pub struct WinDesk {
    queue: Option<std::sync::mpsc::Sender<Job>>,
    pending: Option<std::sync::mpsc::Receiver<()>>,
    stop: crate::wire::Stop,
}
impl WinDesk {
    pub fn new(stop: crate::wire::Stop) -> Self {
        Self {
            stop,
            queue: None,
            pending: None,
        }
    }
    // A provider may outlive the UIA timeout. Do not queue clicks behind a stalled read.
    fn call<T: Send + 'static>(
        &mut self,
        limit: Duration,
        work: impl FnOnce(&mut Automation) -> Res<T> + Send + 'static,
    ) -> Res<T> {
        use std::sync::mpsc::*;
        if let Some(done) = &self.pending {
            if matches!(done.try_recv(), Err(TryRecvError::Empty)) {
                return Err("The last window is still busy. Try again shortly.".into());
            }
            self.pending = None;
        }
        let queue = self.queue.get_or_insert_with(|| {
            let (tx, rx) = channel::<Job>();
            thread::spawn(move || {
                let mut desk = Automation::new();
                for job in rx {
                    job(&mut desk)
                }
            });
            tx
        });
        let (tx, rx) = channel();
        let (done, finished) = channel();
        // Set when nobody waits any more: a job that wakes up late must not type or click after all.
        let off = crate::wire::Stop::default();
        let given_up = off.clone();
        queue
            .send(Box::new(move |desk| {
                input::heed(&off);
                let result = input::go().and_then(|_| work(desk));
                let _ = done.send(());
                let _ = tx.send(result);
            }))
            .map_err(|_| "Cannot reach Windows.")?;
        let start = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(r) => return r,
                Err(RecvTimeoutError::Disconnected) => return Err("Cannot reach Windows.".into()),
                Err(_) => {}
            }
            let stopped = self.stop.load(std::sync::atomic::Ordering::SeqCst);
            if stopped || start.elapsed() >= limit {
                given_up.store(true, std::sync::atomic::Ordering::SeqCst);
                self.pending = Some(finished);
                return Err(if stopped { "Stopped." } else { "That window took too long to answer. Look at it before you try again: part of it may have happened." }.into());
            }
        }
    }
}
/// For a click or a page: far more than a healthy window needs.
const ACT: Duration = Duration::from_secs(15);
impl Desk for WinDesk {
    fn windows(&mut self) -> Res<Vec<Win>> {
        use windows::Win32::Graphics::Dwm::*;
        Ok(handles(None)
            .into_iter()
            .filter(|&h| unsafe {
                let mut cloak = 0u32;
                let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloak as *mut _ as _, 4);
                pid(h) != std::process::id()
                    && cloak == 0
                    && (GetWindowTextLengthW(h) > 0 || class(h) == "#32768")
            })
            .map(describe)
            .collect())
    }
    fn look(&mut self, id: u64) -> Res<Look> {
        self.call(Duration::from_millis(2500), move |a| a.read(id, true))
    }
    fn picture(&mut self, id: u64, side: u32) -> Res<Vec<u8>> {
        self.call(Duration::from_secs(8), move |a| a.capture(id, side))
    }
    fn frame(&mut self, id: u64) -> Res<Rect> {
        let r = picture::bounds(check(id)?)?;
        Ok((r.left, r.top, r.right - r.left, r.bottom - r.top))
    }
    fn words(&mut self, id: u64) -> Res<Vec<(String, Rect)>> {
        self.call(Duration::from_secs(8), move |a| {
            let r = picture::bounds(check(id)?)?;
            // A small window that says little is only a small window.
            if r.right - r.left < 480 || r.bottom - r.top < 360 {
                return Ok(vec![]);
            }
            letters::seen(a.safe(id)?, r.left, r.top)
        })
    }
    fn press(&mut self, id: u64, item: u32, how: Press) -> Res<bool> {
        self.call(ACT, move |a| a.activate(id, item, how))
    }
    fn press_at(&mut self, id: u64, x: i32, y: i32, how: Press) -> Res<bool> {
        input::heed(&self.stop);
        behind::click(id, x, y, how)
    }
    fn write(&mut self, id: u64, item: u32, text: &str, replace: bool) -> Res<String> {
        let text = text.to_owned();
        self.call(ACT + Duration::from_millis(5 * text.len() as u64), move |a| a.fill(id, item, &text, replace))
    }
    fn type_text(&mut self, id: u64, text: &str) -> Res<()> {
        input::heed(&self.stop);
        let h = check(id)?;
        if behind::type_text(h, text)? {
            return Ok(());
        }
        behind::raise(h)?;
        input::type_text(h, text)
    }
    fn keys(&mut self, id: u64, keys: &str) -> Res<()> {
        input::heed(&self.stop);
        let h = check(id)?;
        if behind::keys(h, keys)? {
            return Ok(());
        }
        behind::raise(h)?;
        input::keys(Some(h), keys)
    }
    fn scroll(&mut self, id: u64, item: Option<u32>, way: Way, pages: u32) -> Res<()> {
        self.call(ACT, move |a| a.move_page(id, item, way, pages))
    }
    fn sign(&mut self, id: u64, s: Sign) {
        glass::sign(id, s)
    }
    fn numbered(&mut self) -> bool {
        glass::numbered()
    }
    fn clear_at(&mut self, id: u64, x: i32, y: i32) -> bool {
        let h = hwnd(id);
        unsafe {
            let hit = WindowFromPoint(POINT { x, y });
            !hit.0.is_null() && (GetAncestor(hit, GA_ROOT) == h || GetAncestor(hit, GA_ROOTOWNER) == h)
        }
    }
    fn reveal(&mut self, id: u64, words: &str) -> Res<String> {
        let words = words.to_owned();
        self.call(ACT, move |a| a.reveal(id, &words))
    }
    fn wheel(&mut self, id: u64, way: Way, far: Far) -> Res<()> {
        self.call(ACT, move |a| {
            let h = check(id)?;
            place::wheel(a.automation().ok().as_ref(), h, way, far)
        })
    }
    fn place(&mut self, id: u64, spot: Spot) -> Res<()> {
        input::heed(&self.stop);
        input::go()?;
        place::place(check(id)?, spot)
    }
    fn system(&mut self, keys: &str) -> Res<()> {
        input::heed(&self.stop);
        input::go()?;
        input::keys(None, keys)
    }
    fn drag(&mut self, id: u64, from: (i32, i32), to: (i32, i32)) -> Res<()> {
        input::heed(&self.stop);
        input::drag(check(id)?, from, to)
    }
    fn front(&mut self, id: u64) -> Res<()> {
        behind::stay();
        input::bring(check(id)?)
    }
    fn wake(&mut self, id: u64) -> Res<()> {
        let h = check(id)?;
        let _back = behind::Back::new(h);
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }
    fn rest(&mut self) {
        behind::home()
    }
    fn mine(&mut self) -> Option<u64> {
        let h = unsafe { GetForegroundWindow() };
        (!h.is_invalid() && pid(h) == std::process::id()).then_some(h.0 as u64)
    }
    fn again(&mut self, own: u64) -> bool {
        let h = hwnd(own);
        pid(h) == std::process::id() && input::bring(h).is_ok()
    }
    fn tabs(&mut self, id: u64) -> Res<Vec<Tab>> {
        self.call(Duration::from_millis(2500), move |a| Ok(a.tabs(id)?.into_iter().map(|t| t.0).collect()))
    }
    fn console(&mut self, id: u64) -> Res<String> {
        self.call(Duration::from_secs(5), move |a| a.console(id))
    }
    fn page(&mut self, id: u64) -> Res<crate::desk::Page> {
        self.call(Duration::from_secs(9), move |a| a.page(id))
    }
    fn tab(&mut self, id: u64, n: usize, name: &str, close: bool) -> Res<()> {
        let name = name.to_string();
        self.call(ACT, move |a| a.tab(id, n, &name, close))
    }
    fn close(&mut self, id: u64) -> Res<()> {
        unsafe { PostMessageW(Some(check(id)?), WM_CLOSE, WPARAM(0), LPARAM(0)).map_err(err) }
    }
    fn apps(&mut self) -> Res<Vec<String>> {
        Ok(programs()?.into_iter().map(|p| p.0).collect())
    }
    fn open_app(&mut self, name: &str) -> Res<Win> {
        let matches = |w: &Win| {
            w.app.eq_ignore_ascii_case(name)
                || w.exe.eq_ignore_ascii_case(name)
                || w.exe.trim_end_matches(".exe").eq_ignore_ascii_case(name)
        };
        let before = self.windows()?;
        if let Some(w) = before.iter().find(|w| matches(w)) {
            self.front(w.id)?;
            return Ok(describe(hwnd(w.id)));
        }
        let (_, app) = programs()?
            .into_iter()
            .find(|p| p.0.eq_ignore_ascii_case(name))
            .ok_or("No such app in Start.")?;
        shell::open(&format!("shell:AppsFolder\\{app}"))?;
        let start = Instant::now();
        while start.elapsed().as_secs() < 10 {
            wait(150);
            if let Some(w) = self.windows()?.into_iter().find(|w| {
                matches(w)
                    || (!before.iter().any(|v| v.id == w.id)
                        && w.title.to_lowercase().contains(&name.to_lowercase()))
            }) {
                // A new window fills up bit by bit: it is whole once it stays the same and
                // something in it has the keyboard, or once it has been still for a while.
                let (mut last, mut still, there) = (0, Instant::now(), Instant::now());
                while !w.locked && there.elapsed().as_millis() < 2500 {
                    let (n, held) = self.look(w.id).map_or((0, false), |l| (l.items.len(), l.items.iter().any(|i| i.focused && i.writes)));
                    if n == 0 || n != last {
                        (last, still) = (n, Instant::now());
                    } else if held || still.elapsed().as_millis() > 800 {
                        break;
                    }
                    wait(150);
                }
                return Ok(w);
            }
        }
        Err("The app has not shown a window yet.".into())
    }
    fn user_busy(&mut self) -> bool {
        input::busy()
    }
}
pub(crate) use shell::TRAY;
/// The card, what lies behind it, and the icon.
pub(crate) static MINE: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

#[test]
fn a_hung_window_can_be_left() {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    let stop = crate::wire::Stop::default();
    let mut d = WinDesk::new(stop.clone());
    static LATE: AtomicBool = AtomicBool::new(false);
    let job = |_: &mut Automation| {
        thread::sleep(Duration::from_millis(1500));
        // What every click and key asks first.
        input::go()?;
        LATE.store(true, SeqCst);
        Ok(())
    };
    let (s, t) = (stop.clone(), Instant::now());
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        s.store(true, SeqCst)
    });
    assert_eq!(d.call(ACT, job).unwrap_err(), "Stopped.");
    assert!(t.elapsed().as_millis() < 1000);
    stop.store(false, SeqCst);
    assert!(d.call(ACT, |_| Ok(())).unwrap_err().contains("still busy"));
    thread::sleep(Duration::from_millis(1800));
    // The next request works again, and the job that woke up late did nothing.
    assert_eq!(d.call(ACT, |_| Ok(7)), Ok(7));
    assert!(!LATE.load(SeqCst));
    // The end of its time does the same.
    assert!(d.call(Duration::from_millis(100), job).unwrap_err().contains("too long"));
    thread::sleep(Duration::from_millis(1800));
    assert_eq!(d.call(ACT, |_| Ok(7)), Ok(7));
    assert!(!LATE.load(SeqCst));
}

/// Somebody locked the PC, or Windows asks for a password right now.
pub fn shut() -> bool {
    use windows::Win32::System::StationsAndDesktops::*;
    unsafe {
        match OpenInputDesktop(Default::default(), false, DESKTOP_SWITCHDESKTOP) {
            Ok(d) => {
                let _ = CloseDesktop(d);
                false
            }
            Err(_) => true,
        }
    }
}

/// Windows speaks English here, so you most likely do too.
pub fn english() -> bool {
    unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 9 }
}
