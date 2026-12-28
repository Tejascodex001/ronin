//! Browser discovery, private temp profile folder, and process lifetime.
use crate::wire::Stop;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static PROFILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Finds Microsoft Edge first, then Google Chrome. Returns None if neither is installed.
pub fn browser() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        find_windows("msedge.exe", r"Microsoft\Edge\Application\msedge.exe")
            .or_else(|| find_windows("chrome.exe", r"Google\Chrome\Application\chrome.exe"))
    }
    #[cfg(target_os = "macos")]
    {
        find_macos()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

#[cfg(windows)]
pub(crate) fn find_windows(exe: &str, rel: &str) -> Option<PathBuf> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    let sub = HSTRING::from(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}"));
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut size = 0u32;
        let ok = unsafe { RegGetValueW(hive, &sub, PCWSTR::null(), RRF_RT_REG_SZ, None, None, Some(&mut size)) }.is_ok();
        if ok && size >= 2 && size <= 4096 {
            let mut buf = vec![0u16; (size as usize).div_ceil(2)];
            let mut got = (buf.len() * 2) as u32;
            if unsafe { RegGetValueW(hive, &sub, PCWSTR::null(), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut got)) }.is_ok() {
                let len = (got as usize / 2).min(buf.len());
                let s = String::from_utf16_lossy(&buf[..len]);
                let p = PathBuf::from(s.trim_end_matches('\0').trim().trim_matches('"'));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            let p = PathBuf::from(base).join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn find_macos() -> Option<PathBuf> {
    let fixed = [
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    ];
    for s in fixed {
        let p = PathBuf::from(s);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in [
            "Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            "Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        ] {
            let p = home.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
        // When Edge/Chrome are absent on a macOS dev box, use Playwright's cached Chrome for Testing.
        let cache = home.join("Library/Caches/ms-playwright");
        if let Ok(entries) = fs::read_dir(cache) {
            let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("chromium-"))).collect();
            dirs.sort();
            for d in dirs.into_iter().rev() {
                for arch in ["chrome-mac-arm64", "chrome-mac"] {
                    let p = d.join(arch).join("Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

pub struct Proc {
    child: Child,
    pub profile: PathBuf,
    held: Option<fs::File>,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
    #[cfg(not(windows))]
    pgid: i32,
}

/// Kept open while the browser runs, so another Ronin sees that this folder is in use.
fn hold(profile: &Path) -> Option<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create(true).truncate(false);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 0);
    let f = o.open(profile.join("in use")).ok()?;
    let _ = f.try_lock();
    Some(f)
}
/// Folders that are left from a time when he was ended in the middle.
fn sweep() {
    let old = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 120);
    for e in fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let p = e.path();
        if !e.file_name().to_string_lossy().starts_with("ronin-hidden-") || !old(&p) {
            continue;
        }
        let mark = p.join("in use");
        let free = !mark.exists() || fs::OpenOptions::new().write(true).open(&mark).is_ok_and(|f| f.try_lock().is_ok());
        if free {
            let _ = fs::remove_dir_all(&p);
        }
    }
}
pub fn make_profile() -> Result<PathBuf, String> {
    sweep();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let seq = PROFILE_SEQ.fetch_add(1, SeqCst);
    let dir = std::env::temp_dir().join(format!("ronin-hidden-{}-{seq}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|_| "Could not make a temporary folder for the browser.".to_string())?;
    Ok(dir)
}

pub fn browser_args(profile: &Path) -> Vec<String> {
    vec![
        "--headless=new".into(),
        format!("--user-data-dir={}", profile.display()),
        "--remote-debugging-port=0".into(),
        "--remote-debugging-address=127.0.0.1".into(),
        "--window-size=1280,800".into(),
        // Each page has a way out of its own. Nothing else of the browser gets anywhere.
        "--proxy-server=127.0.0.1:9".into(),
        "--proxy-bypass-list=<-loopback>".into(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
        "--disable-background-timer-throttling".into(),
        "--disable-backgrounding-occluded-windows".into(),
        "--disable-renderer-backgrounding".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-sync".into(),
        "--disable-extensions".into(),
        "--disable-default-apps".into(),
        "--disable-component-update".into(),
        "--disable-background-networking".into(),
        "--disable-breakpad".into(),
        "--disable-crash-reporter".into(),
        "--disable-notifications".into(),
        "--deny-permission-prompts".into(),
        "--disable-popup-blocking".into(),
        "--disable-features=Translate,MediaRouter,OptimizationHints,EdgeSidebar".into(),
        "--mute-audio".into(),
        "--metrics-recording-only".into(),
        "--disable-client-side-phishing-detection".into(),
        "--disable-prompt-on-repost".into(),
        "--disable-hang-monitor".into(),
        "--password-store=basic".into(),
        "--use-mock-keychain".into(),
        "about:blank".into(),
    ]
}

pub fn spawn(exe: &Path, profile: &Path) -> Result<Proc, String> {
    let mut cmd = Command::new(exe);
    cmd.args(browser_args(profile))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        let (child, job) = crate::served::contained(&mut cmd, true).map_err(|e| format!("Could not start the hidden browser ({e})."))?;
        Ok(Proc { child, profile: profile.to_path_buf(), held: hold(profile), job: Some(job) })
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        let child = cmd.spawn().map_err(|e| format!("Could not start the hidden browser ({e})."))?;
        let pgid = child.id() as i32;
        Ok(Proc { child, profile: profile.to_path_buf(), held: hold(profile), pgid })
    }
}

pub fn parse_active_port(s: &str) -> Option<(u16, String)> {
    let mut lines = s.lines();
    let port: u16 = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim();
    if port == 0 || !path.starts_with('/') {
        return None;
    }
    Some((port, path.to_string()))
}

pub fn wait_active_port(proc: &mut Proc, stop: &Stop, limit: Duration) -> Result<(u16, String), String> {
    let file = proc.profile.join("DevToolsActivePort");
    let start = Instant::now();
    loop {
        if stop.load(SeqCst) {
            return Err("Stopped by the user.".into());
        }
        if let Ok(raw) = fs::read_to_string(&file) {
            if let Some(pair) = parse_active_port(&raw) {
                return Ok(pair);
            }
        }
        if let Ok(Some(status)) = proc.child.try_wait() {
            return Err(format!("The hidden browser quit right away (code {}).", status.code().unwrap_or(-1)));
        }
        if start.elapsed() >= limit {
            return Err("The hidden browser took too long to start.".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

impl Proc {
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn terminate(&mut self) {
        #[cfg(windows)]
        {
            if let Some(job) = self.job.take() {
                unsafe {
                    let _ = windows::Win32::System::JobObjects::TerminateJobObject(
                        windows::Win32::Foundation::HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&job)),
                        1,
                    );
                }
                drop(job);
            }
            let _ = self.child.kill();
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(1000) && matches!(self.child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
        #[cfg(not(windows))]
        {
            if self.pgid > 0 {
                unsafe {
                    libc::kill(-self.pgid, libc::SIGTERM);
                }
            }
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(400) && matches!(self.child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(15));
            }
            if matches!(self.child.try_wait(), Ok(None)) {
                if self.pgid > 0 {
                    unsafe {
                        libc::kill(-self.pgid, libc::SIGKILL);
                    }
                }
                let _ = self.child.kill();
            }
            let _ = self.child.wait();
        }
        drop(self.held.take());
        remove_profile(&self.profile);
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        self.terminate();
    }
}

fn remove_profile(dir: &Path) {
    let start = Instant::now();
    while dir.exists() && start.elapsed() < Duration::from_millis(1500) {
        if fs::remove_dir_all(dir).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    let _ = fs::remove_dir_all(dir);
}
