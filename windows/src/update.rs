//! New versions, from Ronin's page on GitHub. He looks once a day and only tells you; nothing is fetched or changed before you click.
//! Beside each program lies a line signed with a key that isn't on GitHub, so not even somebody who got into that page can slip in another one.
use crate::{desk::Res, fetch, wire::{self, Stop}};
use serde_json::Value;
use std::{fs, io::Read, path::{Path, PathBuf}, time::Duration};

pub const MINE: &str = env!("CARGO_PKG_VERSION");
const LIST: &str = "https://api.github.com/repos/Tejascodex001/ronin/releases?per_page=50";
const HOME: &str = "https://github.com/Tejascodex001/ronin/releases/";
/// The public half of the key, see sign-update.py.
const KEY: &str = "7b9cbb1c8ab73493b0b41c0e2293077e8a7a8764bccc9733779d69e428725e77bbfaa1b5047ae552276931919fccfab9944d26db64381f520275887dfe2e753a";

#[derive(Clone, Debug, PartialEq, Default)]
pub struct New {
    pub version: String,
    pub page: String,
    file: String,
    signed: String,
}
/// 0.10 comes after 0.9.
fn numbers(v: &str) -> Option<[u32; 4]> {
    let mut n = [0; 4];
    let l: Vec<&str> = v.split('.').collect();
    if !(2..=4).contains(&l.len()) {
        return None;
    }
    for (i, p) in l.iter().enumerate() {
        n[i] = p.parse().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit()))?
    }
    Some(n)
}
/// The highest version above this one that has a program for this kind of PC. The versions for the Mac, "v1.2", are left out.
fn pick(l: &Value, mine: &str) -> Option<New> {
    let mine = numbers(mine)?;
    l.as_array()?.iter().filter(|r| r["draft"] != true).filter_map(|r| {
        let version = r["tag_name"].as_str()?.strip_prefix("windows-v")?;
        let n = numbers(version).filter(|n| *n > mine)?;
        let at = |name: &str| r["assets"].as_array()?.iter().find(|a| a["name"] == name)?["browser_download_url"].as_str().filter(|u| u.starts_with(&format!("{HOME}download/"))).map(String::from);
        Some((n, New { version: version.into(), page: format!("{HOME}tag/windows-v{version}"), file: at("ronin.exe")?, signed: at("ronin.exe.signed")? }))
    }).max_by_key(|x| x.0).map(|x| x.1)
}
fn text(url: &str, most: u64, stop: &Stop) -> Res<String> {
    let away = |_| "I can't reach GitHub right now. Try again later.".to_string();
    let r = wire::agent(stop, 5).get(url).config().https_only(true).timeout_global(Some(Duration::from_secs(20))).build().header("Accept", "application/vnd.github+json, */*").call().map_err(|e| away(e.to_string()))?;
    if r.status().as_u16() != 200 {
        return Err(away(String::new()));
    }
    let mut t = String::new();
    r.into_body().into_reader().take(most).read_to_string(&mut t).map_err(|e| away(e.to_string()))?;
    Ok(t)
}
pub fn look(stop: &Stop) -> Res<Option<New>> {
    // There is no ready-made program for ARM yet.
    if !cfg!(target_arch = "x86_64") {
        return Ok(None);
    }
    let v = serde_json::from_str(&text(LIST, 4_000_000, stop)?).map_err(|_| "GitHub answered something I don't understand. Try again later.")?;
    Ok(pick(&v, MINE))
}
const FAKE: &str = "The new version isn't signed by the maker of Ronin, so it was left alone.";
/// The size and checksum that were signed for this version.
fn proven(t: &str, version: &str) -> Res<(u64, String)> {
    let mut l = t.lines();
    let (line, sig) = (l.next().unwrap_or(""), l.next().unwrap_or(""));
    let sig = bytes(sig).filter(|s| s.len() == 64).ok_or(FAKE)?;
    if !signed(&bytes(KEY).expect("the key"), &fetch::sum(line.as_bytes())?, &sig) {
        return Err(FAKE.into());
    }
    match line.split(' ').collect::<Vec<_>>()[..] {
        ["ronin-windows-x64", v, size, sum] if v == version && sum.len() == 64 => Ok((size.parse().map_err(|_| FAKE)?, sum.into())),
        _ => Err("The file is another version than it says, so it was left alone.".into()),
    }
}
fn bytes(hex: &str) -> Option<Vec<u8>> {
    let h = hex.trim().as_bytes();
    if !h.len().is_multiple_of(2) || !h.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    h.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}
#[cfg(windows)]
fn signed(key: &[u8], sum: &[u8; 32], sig: &[u8]) -> bool {
    use windows::Win32::Security::Cryptography::*;
    let blob: Vec<u8> = BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes().into_iter().chain(32u32.to_le_bytes()).chain(key.iter().copied()).collect();
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(k, None, sum, sig, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(k);
        ok
    }
}
#[cfg(not(windows))]
fn signed(_: &[u8], _: &[u8; 32], _: &[u8]) -> bool {
    false
}
pub fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut n = exe.as_os_str().to_owned();
    n.push(end);
    n.into()
}
/// Fetches it next to this program, checks it and puts it in this one's place. A running program may be renamed, and the old one stays until the new one runs.
pub fn get(new: &New, stop: &Stop, tell: &mut dyn FnMut(f64)) -> Res<()> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (size, sha256) = proven(&text(&new.signed, 4000, stop)?, &new.version)?;
    let fresh = beside(&exe, ".new");
    let _ = fs::remove_file(&fresh);
    fs::write(&fresh, b"").and_then(|_| fs::remove_file(&fresh)).map_err(|_| "I can't write to the folder I'm in. Move ronin.exe to a folder of your own, such as Documents, and open him there.")?;
    // These few letters stay in memory until the restart, which comes right after.
    let f = fetch::File { url: Box::leak(new.file.clone().into_boxed_str()), size, sha256: Box::leak(sha256.into_boxed_str()) };
    fetch::get(&f, &fresh, stop, &mut |n| tell(n as f64 / size.max(1) as f64))?;
    swap(&exe, &fresh)
}
pub fn swap(exe: &Path, fresh: &Path) -> Res<()> {
    let old = beside(exe, ".old");
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).map_err(|e| format!("Windows didn't let me replace myself: {e}"))?;
    if let Err(e) = fs::rename(fresh, exe) {
        let _ = fs::rename(&old, exe);
        return Err(format!("The new version could not take its place, so the old one stays: {e}"));
    }
    Ok(())
}
/// Opens the new one, which waits until this one is gone.
pub fn again(exe: &Path) -> Res<()> {
    std::process::Command::new(exe).args(["--after", &std::process::id().to_string()]).spawn().map(|_| ()).map_err(|e| format!("The new version is in its place, but didn't start: {e}. Quit Ronin and open him again."))
}
/// In the new one: waits for the old one to end, and clears it away.
#[cfg(windows)]
pub fn after(exe: &Path, pid: u32) {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, 30_000);
            let _ = CloseHandle(p);
        }
    }
    let old = beside(exe, ".old");
    // His helpers run from the same file and take a moment longer.
    for _ in 0..50 {
        if !old.exists() || fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn the_newest_for_windows() {
        let r = |tag: &str, names: &[&str], from: &str| json!({"tag_name": tag, "draft": false, "prerelease": true, "assets": names.iter().map(|n| json!({"name": n, "browser_download_url": format!("{from}{tag}/{n}")})).collect::<Vec<_>>()});
        let (both, home) = (["ronin.exe", "ronin.exe.signed"], &format!("{HOME}download/")[..]);
        let l = json!([r("v9.0", &both, home), r("windows-v0.9.0", &both, home), r("windows-v0.10.0", &both, home), r("windows-v0.11.0", &["ronin.exe"], home), r("windows-v0.12.0", &both, "https://evil.example/"), r("windows-vx", &both, home)]);
        let n = pick(&l, "0.1.0").unwrap();
        assert_eq!((&n.version[..], &n.file[..]), ("0.10.0", &format!("{home}windows-v0.10.0/ronin.exe")[..]));
        assert_eq!(pick(&l, "0.9.5").unwrap().version, "0.10.0");
        assert!(pick(&l, "0.10.0").is_none() && pick(&json!({"message": "no"}), "0.1.0").is_none());
        assert!(numbers("1").is_none() && numbers("1.+2").is_none() && numbers("1.2.3.4.5").is_none() && numbers(MINE).is_some());
    }
    const LINE: &str = "ronin-windows-x64 0.0.1 1 0000000000000000000000000000000000000000000000000000000000000000";
    const SIGNED: &str = "cf55873106748870cdda354e25a97f761039ee3f5ca0f096f020b915a2a0c48138176a8fccbcfedcdd1c2c9f9325b42c80cc820f3e9ba05663a7227f9ae8fda5";
    #[test]
    fn only_what_was_signed() {
        let good = format!("{LINE}\n{SIGNED}\n");
        if cfg!(windows) {
            assert_eq!(proven(&good, "0.0.1").unwrap(), (1, "0".repeat(64)));
            assert!(proven(&good, "0.0.2").unwrap_err().contains("another version"));
        }
        for bad in [good.replace(" 1 ", " 2 "), good.replace("0.0.1", "9.0.0"), LINE.into(), format!("{LINE}\n{}\n", "00".repeat(64)), String::new()] {
            assert_eq!(proven(&bad, "0.0.1").unwrap_err(), FAKE);
        }
    }
    #[test]
    fn the_new_one_takes_the_place() {
        let d = std::env::temp_dir().join(format!("ronin-update-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (exe, new) = (d.join("ronin.exe"), d.join("ronin.exe.new"));
        fs::write(&exe, "old").unwrap();
        assert!(swap(&exe, &new).unwrap_err().contains("the old one stays") && fs::read(&exe).unwrap() == b"old");
        fs::write(&new, "new").unwrap();
        swap(&exe, &new).unwrap();
        assert!(fs::read(&exe).unwrap() == b"new" && fs::read(d.join("ronin.exe.old")).unwrap() == b"old" && !new.exists());
        fs::remove_dir_all(d).unwrap();
    }
}
