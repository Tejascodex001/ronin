//! Runs a command line and gives back what it printed. A stop or the end of its time ends it with everything it started.
use crate::text::{last, letters};
use crate::wire::Stop;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ROOM: usize = 13_000;

#[cfg(windows)]
pub(crate) struct Tree(std::os::windows::io::OwnedHandle);
#[cfg(windows)]
impl Tree {
    fn free(&self) {
        crate::served::free(&self.0);
    }
    pub(crate) fn end(&self) {
        unsafe {
            let _ = windows::Win32::System::JobObjects::TerminateJobObject(windows::Win32::Foundation::HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&self.0)), 1);
        }
    }
    pub(crate) fn alive(&self) -> bool {
        !crate::served::members(&self.0).is_empty()
    }
    /// The ports it has open, and whether only this PC reaches each.
    pub(crate) fn listens(&self) -> Vec<(u16, bool)> {
        crate::served::listens(&self.0)
    }
}
/// Everything the command starts belongs to the same job from its first moment, so all of it can be ended at once.
#[cfg(windows)]
pub(crate) fn begin(p: &mut Command) -> Result<(Child, Tree), String> {
    crate::served::contained(p, false).map(|(c, j)| (c, Tree(j)))
}
#[cfg(not(windows))]
pub(crate) fn begin(p: &mut Command) -> Result<(Child, Tree), String> {
    p.spawn().map(|c| { let t = Tree(c.id()); (c, t) }).map_err(|e| e.to_string())
}
#[cfg(not(windows))]
pub(crate) struct Tree(u32);
#[cfg(not(windows))]
impl Tree {
    fn free(&self) {}
    pub(crate) fn end(&self) {
        let _ = Command::new("/bin/kill").args(["-9", &format!("-{}", self.0)]).stderr(Stdio::null()).status();
    }
    pub(crate) fn alive(&self) -> bool {
        unsafe { libc::kill(-(self.0 as i32), 0) == 0 }
    }
    pub(crate) fn listens(&self) -> Vec<(u16, bool)> {
        let o = Command::new("/usr/sbin/lsof").args(["-nP", "-a", "-iTCP", "-sTCP:LISTEN", "-g", &self.0.to_string(), "-Fn"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        o.lines().filter_map(|l| l.strip_prefix('n')?.rsplit_once(':')).filter_map(|(h, p)| Some((p.parse().ok()?, ["127.0.0.1", "[::1]", "localhost"].contains(&h)))).collect()
    }
}
#[cfg(windows)]
pub(crate) fn shell(c: &str) -> Command {
    let root = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    let mut p = Command::new(format!("{root}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"));
    // The end code of the last program counts; without one, whether the last line worked.
    let c = format!("$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=New-Object Text.UTF8Encoding $false; $global:LASTEXITCODE=0\n{c}\n$RoninOk=$?; if($LASTEXITCODE){{exit $LASTEXITCODE}}; if(!$RoninOk){{exit 1}}");
    // Without this, Windows as it comes refuses even npm, which is a script. Scripts from the net stay shut out.
    p.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-Command", &c]);
    p
}
#[cfg(not(windows))]
pub(crate) fn shell(c: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let mut p = Command::new("/bin/sh");
    p.args(["-c", c]).process_group(0);
    p
}
pub(crate) fn drain(mut r: impl Read + Send + 'static, into: std::sync::Weak<Mutex<Vec<u8>>>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut b = [0u8; 8192];
        while let Ok(n @ 1..) = r.read(&mut b) {
            // Nobody waits for more: what a program left running still says is let go, but it can go on.
            let Some(v) = into.upgrade() else { continue };
            let mut v = v.lock().unwrap();
            v.extend_from_slice(&b[..n]);
            // The beginning of a huge output is let go; the end tells how it went.
            if v.len() > 2_000_000 {
                v.drain(..1_000_000);
            }
        }
    })
}
/// What a small program prints, without a window. Nothing when it isn't there, fails, or takes longer than this.
pub(crate) fn answer(c: Command, seconds: u64) -> Option<String> {
    collect(c, seconds, None)
}
/// Some programs explain a refusal on standard error. Keep that too, even on a nonzero exit.
pub(crate) fn output(c: Command, seconds: u64, stop: &Stop) -> Option<String> {
    collect(c, seconds, Some(stop))
}
fn collect(mut c: Command, seconds: u64, stop: Option<&Stop>) -> Option<String> {
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(if stop.is_some() { Stdio::piped() } else { Stdio::null() });
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let mut p = c.spawn().ok()?;
    let errors = p.stderr.take().map(|stream| std::thread::spawn(move || {
        let mut bytes = vec![];
        let _ = stream.take(300_000).read_to_end(&mut bytes);
        bytes
    }));
    let out = p.stdout.take()?;
    let read = std::thread::spawn(move || {
        let mut t = vec![];
        let _ = out.take(8_000_000).read_to_end(&mut t);
        t
    });
    let end = Instant::now() + Duration::from_secs(seconds);
    let ok = loop {
        if stop.is_some_and(|s|s.load(SeqCst)) { break false }
        match p.try_wait() {
            Ok(Some(s)) => break s.success() || stop.is_some(),
            Ok(None) if Instant::now() < end && !read.is_finished() => std::thread::sleep(Duration::from_millis(5)),
            // It said all it had to say, and only has to end.
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(1)),
            _ => break false,
        }
    };
    let _ = p.kill();
    let _ = p.wait();
    if !ok { return None }
    let mut bytes = read.join().ok()?;
    if let Some(errors) = errors { bytes.extend(errors.join().ok()?) }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
pub fn run(c: &str, dir: &Path, seconds: u64, stop: &Stop, step: &dyn Fn(&str)) -> String {
    if stop.load(SeqCst) {
        return "Stopped after the user asked for it.".into();
    }
    if c.len() > 24_000 {
        return "Nothing was done: that command is too long. Save it as a script with write_file and run that.".into();
    }
    if !dir.is_dir() {
        return format!("Nothing was done: there is no folder {}.", dir.display());
    }
    let mut p = shell(c);
    p.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().starts_with("RONIN_")) {
        p.env_remove(k);
    }
    let (mut child, tree) = match begin(&mut p) {
        Ok(c) => c,
        Err(e) => return format!("Nothing was done: the command could not be started ({e})."),
    };
    let out = Arc::new(Mutex::new(vec![]));
    let readers = [drain(child.stdout.take().unwrap(), Arc::downgrade(&out)), drain(child.stderr.take().unwrap(), Arc::downgrade(&out))];
    let (start, mut pause, mut told) = (Instant::now(), 5, 0);
    let end = |child: &mut Child| {
        tree.end();
        let _ = child.kill();
        let _ = child.wait();
    };
    let head = loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => break String::new(),
            Ok(Some(s)) => break s.code().map_or("Exit code 1".into(), |c| format!("Exit code {c}")),
            Err(e) => break format!("Exit code 1 ({e})"),
            Ok(None) => {}
        }
        if stop.load(SeqCst) {
            end(&mut child);
            break "Stopped after the user asked for it.".into();
        }
        let s = start.elapsed().as_secs();
        if s >= seconds {
            end(&mut child);
            break format!("Stopped after {seconds} seconds: it was still running. Give it more seconds if it needs them.");
        }
        if s / 10 > told {
            told = s / 10;
            step(&format!("Still running, {s} seconds so far"));
        }
        std::thread::sleep(Duration::from_millis(pause));
        pause = (pause * 2).min(100);
    };
    tree.free();
    // A program left running in the background holds the line open; its words so far are enough.
    let late = Instant::now();
    while readers.iter().any(|r| !r.is_finished()) && late.elapsed() < Duration::from_millis(500) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let t = String::from_utf8_lossy(&out.lock().unwrap()).replace("\r\n", "\n");
    let t = t.trim_end();
    let t = if letters(t) > ROOM { format!("[The first part is left out.]\n{}", last(t, ROOM)) } else { t.to_string() };
    match (head.is_empty(), t.is_empty()) {
        (true, true) => "It worked and printed nothing.".into(),
        (true, _) => t,
        (_, true) => format!("{head}, and it printed nothing."),
        _ => format!("{head}\n{t}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn go(c: &str, s: u64) -> String {
        run(c, &std::env::temp_dir(), s, &Stop::default(), &|_| {})
    }
    #[test]
    fn answers() {
        assert_eq!(go("echo hello", 60), "hello");
        assert!(go("exit 3", 60).starts_with("Exit code 3"));
        let t = Instant::now();
        assert!(go(if cfg!(windows) { "Start-Sleep 30" } else { "sleep 30 & sleep 30" }, 1).starts_with("Stopped after 1 "));
        assert!(t.elapsed().as_secs() < 8);
    }
}

#[test]
fn review_cancelled_before_launch() {
    let stop = Stop::default();
    stop.store(true, SeqCst);
    assert!(run("echo hello", Path::new("no-such-folder"), 60, &stop, &|_| {}).starts_with("Stopped"));
}

#[test]
fn limits_and_stop_during_run() {
    let dir = std::env::temp_dir();
    assert!(run(&"a".repeat(24_001), &dir, 10, &Stop::default(), &|_| {}).starts_with("Nothing was done: that command is too long"));
    let missing = dir.join(format!("ronin-no-such-{}", std::process::id()));
    assert!(run("echo hi", &missing, 10, &Stop::default(), &|_| {}).starts_with("Nothing was done: there is no folder"));
    let stop = Stop::default();
    let s2 = stop.clone();
    let t0 = Instant::now();
    let th = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(80));
        s2.store(true, SeqCst);
    });
    let res = run(if cfg!(windows) { "Start-Sleep 30" } else { "sleep 30" }, &dir, 10, &stop, &|_| {});
    th.join().unwrap();
    assert!(res.starts_with("Stopped after the user asked"), "{res}");
    assert!(t0.elapsed().as_secs() < 5);
    #[cfg(not(windows))]
    {
        let out = run("head -c 15000 /dev/zero | tr '\\0' a", &dir, 10, &Stop::default(), &|_| {});
        assert!(out.starts_with("[The first part is left out.]"), "{}", out.len());
    }
    let buf = Arc::new(Mutex::new(vec![]));
    let data = vec![b'x'; 2_050_000];
    drain(std::io::Cursor::new(data), Arc::downgrade(&buf)).join().unwrap();
    assert!(buf.lock().unwrap().len() < 2_000_000);
}

#[test]
fn strips_ronin_env() {
    if std::env::var_os("RONIN_TEST_ENV_STRIP").is_none() {
        let ok = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "commands::strips_ronin_env"])
            .env("RONIN_TEST_ENV_STRIP", "1").env("RONIN_SECRET", "hunter2")
            .status().unwrap().success();
        assert!(ok);
        return;
    }
    let cmd = if cfg!(windows) { "echo $env:RONIN_SECRET" } else { "printf '%s' \"$RONIN_SECRET\"" };
    let out = run(cmd, &std::env::temp_dir(), 10, &Stop::default(), &|_| {});
    assert!(!out.contains("hunter2"), "{out}");
}

/// A crash or a Quit closes the job. A command in its middle ends then, and what a finished command left running goes on.
#[cfg(windows)]
#[test]
fn a_command_ends_with_ronin() {
    let start = || {
        let mut c = Command::new("ping.exe");
        c.args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null());
        crate::served::contained(&mut c, false).unwrap()
    };
    let ended = |c: &mut Child| {
        let t = Instant::now();
        while t.elapsed().as_secs() < 3 {
            if c.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    };
    let (mut child, job) = start();
    assert!(child.try_wait().unwrap().is_none());
    drop(job);
    assert!(ended(&mut child), "still running");
    let (mut child, job) = start();
    crate::served::free(&job);
    drop(job);
    let gone = ended(&mut child);
    let _ = child.kill();
    assert!(!gone, "ended with a finished command");
}
