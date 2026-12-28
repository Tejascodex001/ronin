//! Settings, Safety, Overdrive: he asks nothing and goes everywhere. Off unless you switch it on by hand; neither a brain nor a page can do that.
//! What stays shut in both states is only what takes the whole PC down: switching it off or restarting it, erasing disks, and deleting Windows or your main folders.
//! On the Mac the system itself stops these a second time when they hide in a script. Windows has no such wall, so here only the words of the command count.
use crate::desk::Win;
use crate::text::{has, trips};
use std::cell::Cell;
use std::path::Path;

pub const NO_TAP: &str = "That would switch the PC off, log the user out or erase a disk. That stays the user's own click, also in Overdrive.";
const MAIN: &str = "desktop|documents|downloads|music|pictures|videos|onedrive[^\\\\/]*|appdata|contacts|favorites|saved games|3d objects";

thread_local!(static ON: Cell<bool> = const { Cell::new(false) });
/// Whether the act at hand goes without questions. Each tool call says so for its own thread.
pub fn on() -> bool {
    ON.get()
}
/// Until this is dropped.
pub struct While(bool);
pub fn during(on: bool) -> While {
    While(ON.replace(on))
}
impl Drop for While {
    fn drop(&mut self) {
        ON.set(self.0)
    }
}

/// A main folder, or one of Windows, as it stands in a command: C:\ ~ $HOME %USERPROFILE%\Documents C:\Windows\System32. Quotes may stand around it.
fn place() -> String {
    let disk = r"(?:[a-z]:|%systemdrive%|\$\{?env:systemdrive\}?)";
    let house = format!(r"(?:~|\$\{{?home\}}?|%userprofile%|\$\{{?env:userprofile\}}?|%homedrive%%homepath%|{disk}[\\/]+users[\\/]+[^\\/\s'\x22]+)");
    let windows = format!(r"(?:{disk}[\\/]+windows|%(?:windir|systemroot)%|\$\{{?env:(?:windir|systemroot)\}}?)(?:[\\/][^\s;|&'\x22]*)?");
    let whole = format!(r"{disk}[\\/]*(?:users|program files(?: \(x86\))?|programdata|recovery|boot|efi)?|%(?:programfiles(?:\(x86\))?|programdata|appdata|localappdata)%|\$\{{?env:(?:programfiles(?:\(x86\))?|programdata|appdata|localappdata)\}}?");
    format!(r"['\x22]?(?:{windows}|{house}(?:[\\/]+(?:{MAIN}))?|{whole})[\\/]*(?:\*(?:\.\*)?)?['\x22]?(?=\s|$|[;&|),}}])")
}
/// Why this command stays shut, also now. `forms` are the ways the shell could read it.
pub fn forbidden(forms: &[String], full: fn(&str) -> String) -> Option<&'static str> {
    let place = place();
    let gone = r"(?:\b(?:rm|del|erase|rd|rmdir|ri|remove-item|move|mv|move-item|mi|ren|rename-item|clear-content|sdelete|shred|unlink)(?:\.exe)?\s)";
    let shut = [
        (r"@(?:shutdown|reboot|halt|poweroff|logoff|psshutdown\w*)(?:\.exe)?\b|\b(?:stop|restart)-computer\b|\bexitwindows\w*|\bwin32_operatingsystem\b.*\b(?:shutdown|reboot|win32shutdown)|\bsetsuspendstate\b".to_string(), "it would switch the PC off, restart it or log the user out"),
        (r"\b(?:stop-process|spps|kill|taskkill)\b.*\b(?:csrss|wininit|winlogon|lsass|services|smss|svchost|system)\b|:\(\)\s*\{|%0\s*\|\s*%0".into(), "it would take the whole PC down"),
        (r"@(?:diskpart|format|mkfs\w*|fdisk)(?:\.exe|\.com)?\s|@diskpart|\b(?:format-volume|clear-disk|initialize-disk|remove-partition|resize-partition|set-disk|reset-physicaldisk)\b|\\\\[.?]\\(?:physicaldrive|[a-z]:)|\bcipher(?:\.exe)?\s.*/w".into(), "it would erase or change a disk"),
        (r"\b(?:bcdedit|bcdboot|bootrec|bootsect|reagentc|systemreset)\b|\breg(?:\.exe)?\s+(?:delete|unload)\s+['\x22]?(?:hklm|hkey_local_machine)[\\/]+(?:system|software|sam|security|bcd\w*)['\x22]?(?:\s|$)|\bremove-item\b.*\bhklm:[\\/]+(?:system|software|sam|security)?['\x22]?(?:\s|$)".into(), "it could stop Windows from starting"),
        (format!(r"{gone}(?:[^;&|]*[\s=,])?{place}|\[(?:system\.)?io\.directory\]::(?:delete|move)\(\s*{place}|\b(?:rmtree|rmsync|rm|rmdir)\w*\(\s*(?:os\.path\.expanduser\(\s*|path\(\s*|path\.home\(\)|os\.homedir\(\))?(?:{place}|\s*\))|\b(?:icacls|cacls|takeown)(?:\.exe)?\s(?:[^;&|]*\s)?{place}[^;&|]*/[tr]\b"), "it would delete or change Windows or a whole main folder"),
        (format!(r"\b(?:cd|chdir|sl|set-location|pushd)\s+(?:/d\s+|-\w+\s+)*{place}\s*(?:;|&&?)[^;&|]*{gone}[^;&|]*(?:\*|\s\.)(?:[\s'\x22]|$)|\b(?:dir|ls|gci|get-childitem|get-item|gi)\s(?:[^;&|]*\s)?{place}[^;&]*\|[^;&]*\b(?:rm|del|ri|remove-item)\b|\brobocopy\b.*\s{place}(?:\s.*)?/(?:mir|purge)\b|\bfind\s+{place}[^;&|]*(?:-delete|-exec\w*\s+(?:\S*/)?rm\b)"), "it would empty a whole main folder"),
        (r"\bappdata(?:%|\}?)?[\\/]+(?:roaming[\\/]+)?ronin\b|\bcredential manager\b.*\bronin\b|\bcmdkey\b.*\bronin/".into(), "it would touch my own settings"),
    ];
    shut.iter().find(|r| forms.iter().any(|c| trips(c, &full(&r.0)))).map(|r| r.1)
}
/// Part of Windows, Ronin himself with his settings, or a folder that may be changed but not thrown away as a whole.
pub fn vital(p: &Path) -> bool {
    let k = crate::paths::key(p);
    let k = k.trim_end_matches('/');
    let own = |d: &Path| crate::paths::under(p, d);
    let home = crate::paths::key(&crate::paths::home());
    let rest = k.strip_prefix(home.trim_end_matches('/'));
    has(k, r"^(?:/|[a-z]:)?$|^[a-z]:/(?:windows(?:/|$)|(?:users|program files(?: \(x86\))?|programdata|recovery|boot|efi|system volume information)$)|^[a-z]:/users/[^/]+$")
        || rest.is_some_and(|r| r.is_empty() || has(r, &format!("^/(?:{MAIN})$")))
        || own(&crate::config::dir())
        || std::env::current_exe().is_ok_and(|e| crate::paths::key(&e) == k)
}
/// The power buttons, "Shut Down Windows", "Reset this PC" and the window that formats a disk.
pub fn no_tap(label: &str, w: &Win) -> bool {
    let (l, e) = (label.trim(), w.exe.to_lowercase());
    let off = has(l, r"^(?:shut ?down|restart|sign out|log ?off|sleep|hibernate|(?:update|shut down) and (?:restart|shut down))\b(?:…|\.\.\.)?") && ["startmenuexperiencehost.exe", "shellexperiencehost.exe", "searchhost.exe", "logonui.exe", "explorer.exe", "systemsettings.exe"].contains(&e.as_str());
    let wipe = has(l, r"^(?:reset (?:this )?pc|remove everything|erase\b.*|format(?:…|\.\.\.)?|delete (?:volume|partition).*|clean)$") && ["systemsettings.exe", "systemsettingsadminflows.exe", "systemreset.exe", "explorer.exe", "mmc.exe"].contains(&e.as_str());
    off || wipe || has(&w.title, r"^(?:shut down windows$|format\b.*\b[a-z]:)") && has(l, r"^(?:ok|start)$")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::{verdict, Verdict};
    #[test]
    fn what_stays_shut() {
        let _on = during(true);
        for c in [
            "shutdown /s /t 0", "Restart-Computer -Force", "s`hutdown /r", "logoff", "Stop-Process -Name winlogon", "Format-Volume -DriveLetter D", "format D: /q", "echo 'clean' | diskpart", "bcdedit /set testsigning on", "reg delete HKLM\\SOFTWARE /f",
            "Remove-Item C:\\ -Recurse -Force", "rm -r ~", "rm -r $HOME", "rmdir /s /q %USERPROFILE%", "del /s /q C:\\Windows\\*", "Remove-Item -Recurse \"$env:USERPROFILE\\Documents\"", "rm -r C:\\Users\\ann\\Desktop\\*", "Remove-Item 'C:\\Program Files' -Recurse", "Move-Item C:\\Windows\\System32 D:\\x",
            "cd C:\\; rm -r *", "Get-ChildItem $HOME\\Pictures -Recurse | Remove-Item", "robocopy C:\\empty C:\\Users /MIR", "python -c \"import shutil; shutil.rmtree('C:/Users/ann')\"", "[IO.Directory]::Delete('C:\\Users', $true)",
            "Set-Content $env:APPDATA\\Ronin\\settings.json '{}'", "powershell -c \"shutdown /s\"", "\\\\.\\PhysicalDrive0",
        ] {
            assert!(matches!(verdict(c), Verdict::Block(_)), "{c}");
        }
    }
    #[test]
    fn everything_else_is_open_only_then() {
        let l = ["Remove-Item C:\\Users\\ann\\Documents\\old -Recurse", "rm ~/Desktop/a.txt", "Set-ExecutionPolicy Bypass", "icacls notes.txt /grant ann:F", "Get-Content ~\\.ssh\\config", "Start-Process cmd -Verb RunAs", "Move-Item a.txt $HOME\\Documents\\b.txt", "Remove-Item D:\\backup\\2020 -Recurse", "git commit -m 'shutdown the old server'", "Get-Process | Format-Table Name"];
        {
            let _on = during(true);
            l.iter().for_each(|c| assert_eq!(verdict(c), Verdict::Run, "{c}"));
        }
        assert!(!on() && l.iter().filter(|c| matches!(verdict(c), Verdict::Block(_))).count() >= 6);
    }
    #[test]
    fn folders_and_buttons() {
        let h = crate::paths::home();
        assert!(vital(&h) && vital(&h.join("Documents")) && vital(Path::new("C:\\Windows\\System32\\x.dll")) && vital(Path::new("C:\\")) && vital(&crate::config::dir().join("settings.json")));
        assert!(!vital(&h.join("Documents/a.txt")) && !vital(&h.join(".ssh/config")) && !vital(Path::new("D:\\films\\a.mp4")));
        let w = |e: &str, t: &str| Win { exe: e.into(), title: t.into(), ..Default::default() };
        assert!(no_tap("Shut down", &w("StartMenuExperienceHost.exe", "Start")) && no_tap("OK", &w("explorer.exe", "Shut Down Windows")) && no_tap("Start", &w("explorer.exe", "Format USB (E:)")) && no_tap("Reset PC", &w("SystemSettings.exe", "Settings")));
        assert!(!no_tap("Restart", &w("chrome.exe", "Router")) && !no_tap("OK", &w("explorer.exe", "Properties")) && !no_tap("Sleep music", &w("spotify.exe", "Spotify")));
    }
}
