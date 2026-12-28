//! "Ask Ronin" in the right-click menu of files and folders. Only when you switch it on, and gone without a trace when you switch it off.
use super::*;
use windows::{core::{w, HSTRING, PCWSTR}, Win32::System::Registry::*};
const PLACES: [&str; 2] = ["Software\\Classes\\*\\shell\\Ronin", "Software\\Classes\\Directory\\shell\\Ronin"];

unsafe fn put(key: &str, name: PCWSTR, v: &str) -> Res<()> {
    let v = HSTRING::from(v);
    RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), name, REG_SZ.0, Some(v.as_ptr().cast()), (v.len() as u32 + 1) * 2).ok().map_err(err)
}
pub fn on() -> bool {
    let mut k = HKEY::default();
    unsafe {
        let there = RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(PLACES[0]), None, KEY_READ, &mut k).is_ok();
        if there {
            let _ = RegCloseKey(k);
        }
        there
    }
}
pub fn set(on: bool) -> Res<()> {
    for p in PLACES {
        unsafe {
            if on {
                let exe = std::env::current_exe().map_err(|_| "Cannot find Ronin.")?.display().to_string();
                put(p, PCWSTR::null(), "Ask Ronin")?;
                put(p, w!("Icon"), &format!("\"{exe}\",0"))?;
                put(&format!("{p}\\command"), PCWSTR::null(), &format!("\"{exe}\" --about \"%1\""))?;
            } else {
                match RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(p)) {
                    ERROR_FILE_NOT_FOUND => {}
                    v => v.ok().map_err(err)?,
                }
            }
        }
    }
    Ok(())
}
