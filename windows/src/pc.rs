//! What this computer has: for the status, and to choose what of a model it can carry.
use crate::files::size;

#[derive(Debug, Clone, Copy, Default)]
pub struct Pc {
    pub memory: u64,
    pub free: u64,
    pub disk: u64,
    pub disk_free: u64,
    /// Percent, and whether it is plugged in.
    pub battery: Option<(u32, bool)>,
    pub cores: usize,
}
#[cfg(windows)]
pub fn now() -> Pc {
    use windows::Win32::{Storage::FileSystem::GetDiskFreeSpaceExW, System::Power::*, System::SystemInformation::*};
    let mut p = Pc { cores: cores(), ..Default::default() };
    unsafe {
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if GlobalMemoryStatusEx(&mut m).is_ok() {
            (p.memory, p.free) = (m.ullTotalPhys, m.ullAvailPhys);
        }
        let home = windows::core::HSTRING::from(crate::paths::home().as_os_str());
        let _ = GetDiskFreeSpaceExW(&home, Some(&mut p.disk_free), Some(&mut p.disk), None);
        let mut b = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut b).is_ok() && b.BatteryFlag & 128 == 0 && b.BatteryLifePercent <= 100 {
            p.battery = Some((b.BatteryLifePercent as u32, b.ACLineStatus == 1));
        }
    }
    p
}
#[cfg(not(windows))]
pub fn now() -> Pc {
    Pc { cores: cores(), ..Default::default() }
}
/// Your name as the PC shows it, or the one you sign in with.
pub fn me() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
        let (mut b, mut n) = ([0u16; 256], 256u32);
        if unsafe { GetUserNameExW(NameDisplay, Some(windows::core::PWSTR(b.as_mut_ptr())), &mut n) } != 0 {
            let s = String::from_utf16_lossy(&b[..(n as usize).min(256)]).trim_end_matches('\0').trim().to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default()
}
/// Seconds since 1970.
pub fn unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
/// How many seconds the clock on the wall is ahead of the one in Greenwich at this moment, summer time included.
#[cfg(windows)]
pub fn zone(t: i64) -> i64 {
    use crate::plan::{date, days};
    use windows::Win32::{Foundation::SYSTEMTIME, System::Time::SystemTimeToTzSpecificLocalTimeEx};
    let (day, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    let (y, m, d) = date(day);
    let u = SYSTEMTIME { wYear: y.clamp(1601, 9999) as u16, wMonth: m as u16, wDay: d as u16, wHour: (s / 3600) as u16, wMinute: (s / 60 % 60) as u16, wSecond: (s % 60) as u16, ..Default::default() };
    let mut l = SYSTEMTIME::default();
    if unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &u, &mut l) }.is_err() {
        return 0;
    }
    let at = |x: &SYSTEMTIME| days(x.wYear as i64, x.wMonth as i64, x.wDay as i64) * 86_400 + x.wHour as i64 * 3600 + x.wMinute as i64 * 60 + x.wSecond as i64;
    at(&l) - at(&u)
}
#[cfg(not(windows))]
pub fn zone(t: i64) -> i64 {
    unsafe {
        let mut l: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut l).is_null() { 0 } else { l.tm_gmtoff as i64 }
    }
}
/// Windows itself says that there is no internet. Asked only when something went wrong, and from a thread of its own, for the one who asks may need the other kind of COM.
#[cfg(windows)]
pub fn offline() -> bool {
    use windows::Win32::{Networking::NetworkListManager::*, System::Com::*};
    std::thread::spawn(|| unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return false;
        }
        let on = CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL).and_then(|m| m.IsConnectedToInternet());
        CoUninitialize();
        on.is_ok_and(|b| !b.as_bool())
    })
    .join()
    .unwrap_or(false)
}
#[cfg(not(windows))]
pub fn offline() -> bool {
    false
}
/// Real cores: the second half of a hyperthreaded one only slows a model down.
#[cfg(windows)]
fn cores() -> usize {
    use windows::Win32::System::SystemInformation::*;
    unsafe {
        let mut n = 0u32;
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut n);
        let mut b = vec![0u64; (n as usize).div_ceil(8)];
        if n > 0 && GetLogicalProcessorInformationEx(RelationProcessorCore, Some(b.as_mut_ptr().cast()), &mut n).is_ok() {
            // Each entry says its own length in its second word.
            let (base, mut at, mut c) = (b.as_ptr().cast::<u8>(), 0usize, 0);
            while at + 8 <= n as usize {
                let len = base.add(at + 4).cast::<u32>().read_unaligned() as usize;
                if len == 0 {
                    break;
                }
                c += 1;
                at += len;
            }
            if c > 0 {
                return c;
            }
        }
    }
    std::thread::available_parallelism().map_or(2, |n| n.get())
}
#[cfg(not(windows))]
fn cores() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get())
}
pub fn status() -> String {
    let p = now();
    let mut l = vec![];
    if let Some((n, on)) = p.battery {
        l.push(format!("Battery: {n}%{}", if on { ", plugged in" } else { "" }));
    }
    if p.disk > 0 {
        l.push(format!("Disk: {} free of {}", size(p.disk_free), size(p.disk)));
    }
    if p.memory > 0 {
        l.push(format!("Memory: {} free of {}", size(p.free), size(p.memory)));
    }
    l.push(format!("Processor: {} cores", p.cores));
    l.join("\n")
}
/// Such as "Monday 28 December 2026, 3:05 PM".
pub fn clock() -> String {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        const D: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        const M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let h = t.wHour;
        format!("{} {} {} {}, {}:{:02} {}", D[t.wDayOfWeek as usize % 7], t.wDay, M[(t.wMonth as usize + 11) % 12], t.wYear, if h % 12 == 0 { 12 } else { h % 12 }, t.wMinute, if h < 12 { "AM" } else { "PM" })
    }
    #[cfg(not(windows))]
    std::process::Command::new("date").arg("+%A %-d %B %Y, %-I:%M %p").output().map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}
