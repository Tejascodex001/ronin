//! The helper has no window and lives only as long as Ronin.
use crate::desk::Res;
use std::{
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

pub struct Served {
    child: Mutex<Child>,
    tail: Arc<Mutex<Vec<u8>>>,
    private: Vec<String>,
    reader: thread::JoinHandle<()>,
    #[cfg(windows)]
    job: Option<std::os::windows::io::OwnedHandle>,
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    };
    use windows::Win32::{
        Foundation::HANDLE,
        System::{Diagnostics::ToolHelp::*, JobObjects::*, ProcessStatus::*, Threading::*},
    };

    pub fn start(cmd: &mut Command, helper: bool) -> Res<(Child, OwnedHandle)> {
        unsafe {
            let handle =
                CreateJobObjectW(None, None).map_err(|_| "Cannot make a job for the helper.")?;
            let job = OwnedHandle::from_raw_handle(handle.0);
            // Should Ronin end first, all of it ends with him.
            limit(&job, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)
                .map_err(|_| "Cannot set up the helper job.")?;
            let mut child = cmd
                .creation_flags(
                    (CREATE_SUSPENDED
                        | CREATE_NO_WINDOW
                        | if helper { BELOW_NORMAL_PRIORITY_CLASS } else { Default::default() })
                    .0,
                )
                .spawn()
                .map_err(|e| e.to_string())?;
            // No code in the child can run before it belongs to the job.
            if AssignProcessToJobObject(handle, HANDLE(child.as_raw_handle())).is_err()
                || !resume(child.id())
            {
                let _ = child.kill();
                let _ = WaitForSingleObject(HANDLE(child.as_raw_handle()), 500);
                return Err("Cannot start the helper inside its job.".into());
            }
            Ok((child, job))
        }
    }
    fn limit(job: &OwnedHandle, what: JOB_OBJECT_LIMIT) -> windows::core::Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = what;
        unsafe {
            SetInformationJobObject(
                HANDLE(job.as_raw_handle()),
                JobObjectExtendedLimitInformation,
                &info as *const _ as _,
                size_of_val(&info) as _,
            )
        }
    }
    /// What the program started and left running may go on without us.
    pub fn free(job: &OwnedHandle) {
        let _ = limit(job, Default::default());
    }
    unsafe fn resume(pid: u32) -> bool {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
            return false;
        };
        let _list = OwnedHandle::from_raw_handle(list.0);
        let mut item = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as _,
            ..Default::default()
        };
        let mut next = Thread32First(list, &mut item);
        while next.is_ok() {
            if item.th32OwnerProcessID == pid {
                let Ok(t) = OpenThread(THREAD_SUSPEND_RESUME, false, item.th32ThreadID) else {
                    return false;
                };
                let _thread = OwnedHandle::from_raw_handle(t.0);
                return ResumeThread(t) == 1;
            }
            next = Thread32Next(list, &mut item);
        }
        false
    }
    /// All that listen now: a count, then one row for each.
    fn table(family: u32) -> Vec<u32> {
        #[link(name = "iphlpapi")]
        extern "system" {
            fn GetExtendedTcpTable(table: *mut u32, size: *mut u32, sort: i32, family: u32, class: u32, reserved: u32) -> u32;
        }
        let mut size = 4096u32;
        for _ in 0..4 {
            let mut t = vec![0u32; size.div_ceil(4) as usize];
            // TCP_TABLE_OWNER_PID_LISTENER. A changing table can require another attempt.
            match unsafe { GetExtendedTcpTable(t.as_mut_ptr(), &mut size, 0, family, 3, 0) } {
                122 => size += 1024,
                0 => {
                    let n = t[0] as usize * if family == 2 { 6 } else { 14 };
                    t.truncate(n + 1);
                    return t;
                }
                _ => break,
            }
        }
        vec![]
    }
    pub fn owns(pid: u32, port: u16) -> bool {
        table(2).get(1..).unwrap_or(&[]).chunks_exact(6).any(|row| row[1].to_ne_bytes() == [127, 0, 0, 1] && u16::from_be(row[2] as u16) == port && row[5] == pid)
    }
    /// Everything that runs in this job.
    pub fn members(job: &OwnedHandle) -> Vec<u32> {
        // Two counts, then the numbers.
        let mut l = vec![0usize; 1025];
        let ok = unsafe { QueryInformationJobObject(Some(HANDLE(job.as_raw_handle())), JobObjectBasicProcessIdList, l.as_mut_ptr() as _, size_of_val(&l[..]) as _, None) };
        let n = unsafe { *(l.as_ptr() as *const u32).add(1) } as usize;
        if ok.is_err() && n == 0 { vec![] } else { l[1..].iter().take(n).map(|p| *p as u32).collect() }
    }
    /// Which ports these programs have open, and whether only this PC reaches them.
    pub fn open(pids: &[u32]) -> Vec<(u16, bool)> {
        let mut out = vec![];
        // The old addresses come in rows of 6 numbers, the new ones in rows of 14.
        for (family, wide, port, pid) in [(2, 6, 2, 5), (23, 14, 5, 13)] {
            for row in table(family).get(1..).unwrap_or(&[]).chunks_exact(wide) {
                if pids.contains(&row[pid]) {
                    let home = if family == 2 { row[1].to_ne_bytes()[0] == 127 } else { row[..3] == [0; 3] && u32::from_be(row[3]) == 1 };
                    out.push((u16::from_be(row[port] as u16), home));
                }
            }
        }
        out
    }
    pub fn memory(child: &Child) -> (u64, u64) {
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        m.cb = size_of_val(&m) as _;
        unsafe {
            let _ =
                GetProcessMemoryInfo(HANDLE(child.as_raw_handle()), &mut m as *mut _ as _, m.cb);
        }
        (m.PrivateUsage as _, m.WorkingSetSize as _)
    }
}
fn drain(mut pipe: io::PipeReader, tail: Arc<Mutex<Vec<u8>>>) {
    let mut buf = [0; 4096];
    while let Ok(n @ 1..) = pipe.read(&mut buf) {
        let mut v = tail.lock().unwrap();
        let discard = (v.len() + n).saturating_sub(buf.len());
        v.drain(..discard);
        v.extend_from_slice(&buf[..n]);
    }
}
/// Starts a program that belongs to a job from its first moment. A `helper` runs behind everything else and ends with us.
#[cfg(windows)]
pub fn contained(cmd: &mut Command, helper: bool) -> Res<(Child, std::os::windows::io::OwnedHandle)> {
    native::start(cmd, helper)
}
/// The numbers of all programs in a job.
#[cfg(windows)]
pub fn members(job: &std::os::windows::io::OwnedHandle) -> Vec<u32> {
    native::members(job)
}
/// The ports the programs of a job have open, and whether only this PC reaches each.
#[cfg(windows)]
pub fn listens(job: &std::os::windows::io::OwnedHandle) -> Vec<(u16, bool)> {
    native::open(&native::members(job))
}
/// What a program started and left running may go on without us.
#[cfg(windows)]
pub fn free(job: &std::os::windows::io::OwnedHandle) {
    native::free(job)
}
impl Served {
    pub fn start(exe: &Path, args: &[String], env: &[(&str, &str)]) -> Res<Served> {
        let (read, write) = io::pipe().map_err(|e| e.to_string())?;
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(write.try_clone().map_err(|e| e.to_string())?)
            .stderr(write);
        let tail = Arc::new(Mutex::new(Vec::with_capacity(4096)));
        let capture = tail.clone();
        let reader = thread::Builder::new()
            .spawn(move || drain(read, capture))
            .map_err(|_| "Cannot read the helper's output.")?;
        #[cfg(windows)]
        let (child, job) = native::start(&mut cmd, true)?;
        #[cfg(not(windows))]
        let child = cmd.spawn().map_err(|e| e.to_string())?;
        Ok(Self {
            child: Mutex::new(child),
            tail,
            reader,
            private: env
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(_, v)| v.to_string())
                .collect(),
            #[cfg(windows)]
            job: Some(job),
        })
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.get_mut().unwrap().try_wait(), Ok(None))
    }
    pub fn listens(&mut self, _port: u16) -> bool {
        if !self.alive() {
            return false;
        }
        #[cfg(windows)]
        return native::owns(self.child.get_mut().unwrap().id(), _port);
        #[cfg(not(windows))]
        true
    }
    pub fn memory(&self) -> (u64, u64) {
        #[cfg(windows)]
        {
            native::memory(&self.child.lock().unwrap())
        }
        #[cfg(target_os = "macos")]
        unsafe {
            let mut m: libc::rusage_info_v2 = std::mem::zeroed();
            let pid = self.child.lock().unwrap().id();
            if libc::proc_pid_rusage(pid as _, libc::RUSAGE_INFO_V2, &mut m as *mut _ as _) == 0 {
                (m.ri_phys_footprint, m.ri_resident_size)
            } else {
                (0, 0)
            }
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            (0, 0)
        }
    }
    pub fn words(&self) -> String {
        let status = self.child.lock().unwrap().try_wait().ok().flatten();
        // The process can exit before the last bytes have reached the reader.
        if status.is_some() {
            let start = Instant::now();
            while !self.reader.is_finished() && start.elapsed() < Duration::from_millis(100) {
                thread::sleep(Duration::from_millis(2))
            }
        }
        let tail = self.tail.lock().unwrap();
        let mut text = String::from_utf8_lossy(&tail).into_owned();
        // The rolling buffer can begin partway through a private value.
        if tail.len() == 4096 {
            for v in &self.private {
                if let Some(s) = v.char_indices().map(|(i, _)| &v[i..]).find(|s| text.starts_with(s)) {
                    text.replace_range(..s.len(), "[private]");
                }
            }
        }
        for v in &self.private {
            text = text.replace(v, "[private]")
        }
        let text = text.trim().to_owned();
        match status {
            Some(s) if s.code().map(|n| n as u32) == Some(0xc0000135) => {
                let arch = if cfg!(target_arch = "aarch64") {
                    "arm64"
                } else {
                    "x64"
                };
                format!("Exit code 0xC0000135. The Microsoft Visual C++ runtime is missing. Get it at https://aka.ms/vs/17/release/vc_redist.{arch}.exe")
            }
            Some(s) if !s.success() => format!(
                "{}\n{text}",
                s.code()
                    .map_or_else(|| s.to_string(), |n| format!("Exit code {n}"))
            ),
            _ => text,
        }
    }
}
impl Drop for Served {
    fn drop(&mut self) {
        #[cfg(windows)]
        drop(self.job.take());
        let child = self.child.get_mut().unwrap();
        let _ = child.kill();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(600) && matches!(child.try_wait(), Ok(None)) {
            thread::sleep(Duration::from_millis(10))
        }
    }
}

#[test]
fn last_lines() {
    use std::io::Write;
    let (read, mut write) = io::pipe().unwrap();
    let tail = Arc::new(Mutex::new(vec![]));
    let copy = tail.clone();
    let t = thread::spawn(move || drain(read, copy));
    write.write_all(&[b'a'; 18000]).unwrap();
    write.write_all(b"last").unwrap();
    drop(write);
    t.join().unwrap();
    let b = tail.lock().unwrap();
    assert_eq!(b.len(), 4096);
    assert!(b.ends_with(b"last"))
}

#[cfg(unix)]
#[test]
fn review_partial_private_tail() {
    let mut s = Served::start(Path::new("/bin/sh"), &["-c".into(), "printf %s \"$TEST_VALUE\"; printf '%4093s' x".into()], &[("TEST_VALUE", "abc123")]).unwrap();
    let start = Instant::now();
    while s.alive() && start.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(5));
    }
    let out = s.words();
    assert!(out.ends_with('x') && !out.contains("123"));
}

#[cfg(windows)]
#[test]
fn review_listener_owner() {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    assert!(native::owns(std::process::id(), port));
    assert!(!native::owns(0, port));
}
