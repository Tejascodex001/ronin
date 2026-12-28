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
