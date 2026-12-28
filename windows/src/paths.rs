//! Ways to files, on Windows and, for the tests, on a Mac.
use crate::text::{has, swap};
use std::path::{Component, Path, PathBuf};

pub fn home() -> PathBuf {
    let k = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(k).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" }))
}
/// A whole path from what somebody wrote: "~" and %NAME% are filled in, ".." is worked out, and anything else starts at the home folder.
pub fn path(s: &str) -> PathBuf {
    let p = expanded(s);
    own_home(&p, &home()).filter(|_| !p.exists()).map(|p| moved(&p, &home(), &known).unwrap_or(p)).unwrap_or(p)
}
pub const MAIN: [&str; 6] = ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos"];
/// Where Windows keeps one of these folders. OneDrive and people move them away from the home folder.
pub fn known(name: &str) -> PathBuf {
    #[cfg(windows)]
    {
        use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
        let id = match name {
            "Desktop" => FOLDERID_Desktop,
            "Documents" => FOLDERID_Documents,
            "Downloads" => FOLDERID_Downloads,
            "Music" => FOLDERID_Music,
            "Pictures" => FOLDERID_Pictures,
            _ => FOLDERID_Videos,
        };
        unsafe {
            if let Ok(s) = SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY, None) {
                let p = s.to_string().map(PathBuf::from);
                CoTaskMemFree(Some(s.0 as _));
                if let Some(p) = p.ok().filter(|p| p.is_absolute()) {
                    return p;
                }
            }
        }
    }
    home().join(name)
}
/// "~/Documents/a.txt" when that folder was moved. What is still at the old place is meant as written.
fn moved(p: &Path, home: &Path, known: &dyn Fn(&str) -> PathBuf) -> Option<PathBuf> {
    let mut rest = p.strip_prefix(home).ok()?.components();
    let first = rest.next()?.as_os_str().to_string_lossy().to_string();
    let name = MAIN.iter().find(|n| n.eq_ignore_ascii_case(&first))?;
    let rest = rest.as_path();
    if !rest.as_os_str().is_empty() && std::fs::symlink_metadata(p).is_ok() {
        return None;
    }
    let to = known(name);
    (key(&to) != key(&home.join(name))).then(|| if rest.as_os_str().is_empty() { to } else { to.join(rest) })
}
pub(crate) fn expanded(s: &str) -> PathBuf {
    let s = s.trim().trim_matches(|c| c == '"' || c == '\'');
    let s = s.strip_prefix("file:///").map(|r| if cfg!(windows) { r.to_string() } else { format!("/{r}") }).unwrap_or(s.to_string());
    let mut full = String::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find('%') {
        full.push_str(&rest[..i]);
        match rest[i + 1..].find('%').map(|j| (&rest[i + 1..i + 1 + j], i + j + 2)) {
            Some((n, end)) if !n.is_empty() && cfg!(windows) && std::env::var(n).is_ok() => {
                full.push_str(&std::env::var(n).unwrap());
                rest = &rest[end..];
            }
            _ => {
                full.push('%');
                rest = &rest[i + 1..];
            }
        }
    }
    full.push_str(rest);
    let p = match full.strip_prefix('~') {
        Some(r) if r.is_empty() || r.starts_with(['/', '\\']) => home().join(r.trim_start_matches(['/', '\\'])),
        _ => PathBuf::from(&full),
    };
    let p = tidy(&if p.is_absolute() { p } else { home().join(p) });
    moved(&p, &home(), &known).unwrap_or(p)
}
/// A small brain makes up the name in "C:/Users/<name>/". When nobody on this PC has that name, it means the home folder.
fn own_home(p: &Path, home: &Path) -> Option<PathBuf> {
    let all = home.parent()?;
    let s = p.to_string_lossy().replace('\\', "/");
    let root = all.to_string_lossy().replace('\\', "/");
    let rest = s.get(root.len()..).filter(|_| s.get(..root.len()).is_some_and(|b| b.eq_ignore_ascii_case(&root)))?.strip_prefix('/')?;
    let (name, rest) = rest.split_once('/')?;
    // A small brain that doesn't know your name writes "Public". Its Documents are not where you would look.
    let public = || name.eq_ignore_ascii_case("Public") && MAIN.iter().any(|m| rest.split('/').next().is_some_and(|r| r.eq_ignore_ascii_case(m)));
    (!name.is_empty() && !rest.is_empty() && !name.contains(':') && !rest.contains(':')
        && rest.split('/').all(|part| !matches!(part, "" | "." | ".."))
        && (public() || std::fs::symlink_metadata(all.join(name)).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound))).then(|| home.join(rest))
}
/// Without "." and "..", as Windows would read it.
pub fn tidy(p: &Path) -> PathBuf {
    let mut o = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if o.parent().is_some() {
                    o.pop();
                }
            }
            c => o.push(c),
        }
    }
    o
}
/// One spelling for comparing: small letters and "/" only.
pub fn slashed(s: &str) -> String {
    s.to_lowercase().replace('\\', "/")
}
pub fn key(p: &Path) -> String {
    slashed(&p.to_string_lossy())
}
/// As people write it, with "~" for the home folder.
pub fn short(p: &Path) -> String {
    match p.strip_prefix(home()) {
        Ok(r) if r.as_os_str().is_empty() => "~".into(),
        Ok(r) => Path::new("~").join(r).to_string_lossy().into_owned(),
        _ => p.to_string_lossy().into_owned(),
    }
}
pub fn under(p: &Path, folder: &Path) -> bool {
    key(p).starts_with(&(key(folder).trim_end_matches('/').to_string() + "/"))
}
/// Where it really is, with links followed. For a file that isn't there yet the folder around it counts.
pub fn real(p: &Path) -> PathBuf {
    if let Ok(r) = std::fs::canonicalize(p) {
        let s = r.to_string_lossy().into_owned();
        // Windows answers with \\?\C:\… and \\?\UNC\server\…
        if let Some(u) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{u}"));
        }
        return PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s));
    }
    match (p.parent(), p.file_name()) {
        (Some(d), Some(n)) if d != p => real(d).join(n),
        _ => p.to_path_buf(),
    }
}
pub fn project(p: &Path) -> Option<PathBuf> {
    const MARKS: [&str; 11] = [".git", "package.json", "pyproject.toml", "requirements.txt", "Cargo.toml", "Package.swift", "go.mod", "pom.xml", "build.gradle", "Gemfile", "composer.json"];
    let mut d = if p.is_dir() { p.to_path_buf() } else { p.parent()?.to_path_buf() };
    while under(&d, &home()) {
        if MARKS.iter().any(|m| d.join(m).exists()) {
            return Some(d);
        }
        d = d.parent()?.to_path_buf();
    }
    None
}

/// Another computer, or a device such as \\.\C:. Only looking there can send your sign-in away.
pub fn elsewhere(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.len() > 1 && s.bytes().take(2).all(|c| c == b'/' || c == b'\\')
}
/// Files that hold keys or passwords. They are never read, whoever asks.
pub fn secret(p: &Path) -> bool {
    if crate::overdrive::on() {
        return false;
    }
    let k = key(p);
    // "name.txt::$DATA" and "name. " are other spellings of the same file on Windows.
    let k = if cfg!(windows) { swap(&k, r"(?<=.{3}):.*$|[. ]+(?=/|$)", "") } else { k };
    has(&k, r"\.pem$|\.p12$|\.pfx$|\.kdbx$|\.keychain|\.key$|\.ppk$|id_rsa|id_ed25519|(^|/)(\.(ssh|aws|azure|gnupg|kube)(/|$)|\.netrc|_netrc|\.npmrc|\.pypirc|\.git-credentials|\.docker/config|\.codex/auth\.json$|(?:\.config/gh|github cli)/hosts\.yml$)|\.env(rc)?(\.(?!example$|sample$|template$)[\w.-]+)?$")
        || has(&k, r"/microsoft/(credentials|protect|vault|crypto)(/|$)|/system32/config(/|$)|/(ntuser|usrclass)\.dat|/user data/.*(login data|cookies|local state|web data)|/firefox/profiles/|/config/systemprofile|/unattend(ed)?\.xml|/ronin/keys")
        || has(k.rsplit('/').next().unwrap_or(""), r"credential|secret|passwor[dt]|passwd|(?<![a-z])tokens?(?![a-z])") && !code(p)
}
pub fn code(p: &Path) -> bool {
    const CODE: &str = " swift py js mjs cjs jsx ts tsx vue svelte html css scss go rs java kt c h cpp hpp cc m mm cs rb php lua dart scala r sql scad ipynb ps1 vb fs ";
    p.extension().is_some_and(|e| CODE.contains(&format!(" {} ", e.to_string_lossy().to_lowercase())))
}
/// Only your own folders are his to change, and nothing that starts by itself or holds settings of Windows.
pub fn may_change(p: &Path) -> bool {
    if crate::overdrive::on() {
        return !crate::overdrive::vital(p) && !crate::overdrive::vital(&real(p));
    }
    if elsewhere(p) || secret(p) {
        return false;
    }
    let r = real(p);
    let k = key(&r);
    if elsewhere(&r) || secret(&r) || cfg!(windows) && k.get(2..).is_some_and(|t| t.contains(':')) {
        return false;
    }
    // Scripts in these folders are run by PowerShell at every start.
    if has(&k, r"(^|/)(windows)?powershell/|profile\.ps1$") {
        return false;
    }
    let h = real(&home());
    if under(&r, &h) {
        let inside = &k[key(&h).trim_end_matches('/').len() + 1..];
        let start = inside.split('/').next().unwrap_or("");
        let hidden = inside.split('/').any(|n| n.starts_with('.') && !has(n, r"^\.(gitignore|gitattributes|editorconfig|prettierrc[.a-z]*|prettierignore|eslintrc[.a-z]*|nvmrc|node-version|python-version|dockerignore|stylelintrc[.a-z]*|babelrc|env\.(example|sample|template)|github)$"));
        return !start.is_empty() && start != "appdata" && start != "library" && !hidden && !inside.contains(".app/");
    }
    // Another drive, such as D:\, is yours too, apart from the folders of Windows itself.
    cfg!(windows) && has(&k, r"^[a-z]:/.") && !has(&k, r"^[a-z]:/(windows|program files|program files \(x86\)|programdata|users|\$recycle\.bin|system volume information|recovery|boot|efi|perflogs|msys64)(/|$)") && !k.starts_with(&key(Path::new(&std::env::var("SystemDrive").unwrap_or("C:".into()))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_moved_folder_is_found() {
        let me = std::env::temp_dir().join(format!("ronin-moved-{}", std::process::id()));
        std::fs::create_dir_all(me.join("Documents")).unwrap();
        std::fs::write(me.join("Documents/old.txt"), "x").unwrap();
        let away = |n: &str| if n == "Documents" { me.join("OneDrive/Documents") } else { me.join(n) };
        let at = |s: &str| moved(&me.join(s), &me, &away);
        assert_eq!(at("Documents"), Some(me.join("OneDrive/Documents")));
        assert_eq!(at("documents/new/a.txt"), Some(me.join("OneDrive/Documents/new/a.txt")));
        // What still lies at the old place, folders nobody moved, and everything else stay as written.
        for s in ["Documents/old.txt", "Desktop/a.txt", "Projects/Documents/a.txt", "OneDrive/Documents/a.txt", "DocumentsOld", ""] {
            assert_eq!(at(s), None, "{s}");
        }
        assert_eq!(moved(Path::new("/elsewhere/Documents"), &me, &away), None);
        std::fs::remove_dir_all(&me).unwrap();
    }
    #[test]
    fn the_main_folders_are_known() {
        for n in MAIN {
            assert!(known(n).is_absolute());
            assert_eq!(key(&path(&format!("~/{n}"))), key(&known(n)));
        }
        assert!(!may_change(&known("Documents").join("WindowsPowerShell/profile.ps1")));
        assert!(!may_change(Path::new(if cfg!(windows) { "D:/Docs/PowerShell/a.ps1" } else { "/Docs/PowerShell/a.ps1" })));
    }
    #[test]
    fn a_made_up_name_means_home() {
        let all = std::env::temp_dir().join(format!("ronin-users-{}", std::process::id()));
        let (me, other) = (all.join("ana"), all.join("ben"));
        std::fs::create_dir_all(&me).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        assert_eq!(own_home(&all.join("Ronin/notes/a.txt"), &me), Some(me.join("notes/a.txt")));
        // Somebody else's folder stays theirs, and so does everything that is no home folder.
        std::fs::create_dir_all(all.join("Public/Documents")).unwrap();
        assert_eq!(own_home(&all.join("Public/Documents/a.txt"), &me), Some(me.join("Documents/a.txt")));
        assert_eq!(own_home(&all.join("Public/Libraries/a.txt"), &me), None);
        assert_eq!(own_home(&other.join("a.txt"), &me), None);
        assert_eq!(own_home(&me.join("a.txt"), &me), None);
        assert_eq!(own_home(&all.join("a.txt"), &me), None);
        assert_eq!(own_home(Path::new("/elsewhere/x/a.txt"), &me), None);
        std::fs::remove_dir_all(&all).unwrap();
    }
}

#[test]
fn review_auth_files() {
    for p in [".codex/auth.json", ".claude/.credentials.json", ".config/gh/hosts.yml", "AppData/Roaming/GitHub CLI/hosts.yml"] {
        assert!(secret(Path::new(p)), "{p}");
    }
    assert!(!secret(Path::new(".codex/README.md")));
}

#[test]
fn review_invalid_profile_is_not_missing() {
    let me = std::env::temp_dir().join("ronin-review").join("me");
    for suffix in ["bad\0name/a.txt", "missing/D:/a.txt", "missing/../a.txt"] {
        assert_eq!(own_home(&me.parent().unwrap().join(suffix), &me), None);
    }
}

#[test]
fn tidy_keeps_root() {
    assert_eq!(tidy(Path::new("/../a")), PathBuf::from("/a"));
}

#[test]
fn may_change_blocks_links_hidden_ps_and_library() {
    if std::env::var_os("RONIN_TEST_MAY_CHANGE").is_none() {
        let root = std::env::temp_dir().join(format!("ronin-maychange-{}", std::process::id()));
        let home = root.join("home");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&home).unwrap();
        let ok = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "paths::may_change_blocks_links_hidden_ps_and_library"])
            .env("RONIN_TEST_MAY_CHANGE", "1").env("HOME", &home).env("USERPROFILE", &home)
            .status().unwrap().success();
        let _ = std::fs::remove_dir_all(&root);
        assert!(ok);
        return;
    }
    let home = home();
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let secret_file = work.join("id_rsa");
    std::fs::write(&secret_file, "key").unwrap();
    assert!(may_change(&work.join("ok.txt")));
    assert!(!may_change(&home.join(".bashrc")));
    assert!(!may_change(&home.join("work/WindowsPowerShell/profile.ps1")));
    assert!(!may_change(&home.join("Library/LaunchAgents/x.plist")));
    #[cfg(unix)]
    {
        let link = work.join("innocent.txt");
        std::os::unix::fs::symlink(&secret_file, &link).unwrap();
        assert!(!may_change(&link));
        // A name that speaks of passwords is enough, wherever the link leads.
        std::fs::write(work.join("plain.txt"), "x").unwrap();
        let link = work.join("passwords.txt");
        std::os::unix::fs::symlink(work.join("plain.txt"), &link).unwrap();
        assert!(!may_change(&link));
    }
}
