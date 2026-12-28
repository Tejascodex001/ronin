//! One door into the terminals you have open. He types a command there, makes sure that it stands there, and only then presses Enter.
//! What is typed there runs outside the rules around commands, so nothing else types there.
use crate::desk::Win;
use crate::guard::{self, Verdict};
use crate::screen;
use crate::text::{groups, has, last, swap, Args};
use crate::tools::{Hands, NO};
use std::time::Duration;

/// Windows Terminal, the windows of the shells themselves, and terminals of others.
pub fn is(w: &Win) -> bool {
    has(&w.exe, r"^(?:windowsterminal|wt|cmd|powershell|pwsh|conhost|openconsole|wsl|mintty|bash|git-bash|ubuntu\w*|powershell_ise|putty|kitty|alacritty|wezterm(?:-gui)?|hyper|conemu\w*|cmder|warp|tabby|ghostty|termius|rio|wave|mobaxterm\w*|securecrt|fluentterminal\w*)\.exe$")
}
/// Commands that only show something. They run at once. Everything else is shown first, also in Overdrive: in a terminal nothing else holds it back.
pub fn simple(c: &str) -> bool {
    // Two slashes at a start lead to another computer.
    if c.chars().count() > 160 || shown(c) != Verdict::Run || has(c, r#"(?:^|[\s"',=:])[/\\]{2}"#) {
        return false;
    }
    guard::reads(c) || looks(c) || {
        // More that only shows something, alone or behind each other in a pipe. Nothing the shell would still work out.
        let t = swap(c, r#"'[^']*'|"[^"]*""#, "q");
        !c.contains(|x| "$`<>\\(){}&;%^".contains(x)) && t.split('|').map(str::trim).all(|p| looks(p) || has(p, r"^(?:clear|cls|ver|history|ps(?: .*)?|uptime|whoami|hostname|id|arch|uname(?: -\w+)?|ipconfig(?: /all)?|systeminfo|tasklist|ping (?:-[a-z] ?\d+ )*[\w.:-]+(?: -[cn] ?\d{1,2})?|tailscale (?:status|ip|version|ping [\w.:-]+)|docker (?:ps|images|version|info|stats --no-stream|logs(?: --tail \d+)? [\w.-]+)(?: -\w+)*|winget (?:list|search|show|--version)(?: [\w@./-]+)*|(?:python3?|py|node|npm|pip3?|git|docker|cargo|go|java|ruby|uv|ollama|gh|dotnet) (?:--version|-v|-V)|npm (?:ls|list|outdated)|pip3? (?:list|show [\w.-]+)|ollama (?:list|ps)|nvidia-smi|man [\w.-]+|dig [\w.-]+|nslookup [\w.-]+|host [\w.-]+|less [^-].*|more [^-].*|jq .*)$"))
    }
}
/// Several reading commands in a row or behind pipes are no more serious than reading a file. Nothing in them writes, runs other code or is still to be worked out by the shell.
fn looks(c: &str) -> bool {
    let t = swap(&swap(&swap(c, r"\s*(?:2>&1|2>\s*(?:/dev/null|\$null|nul)\b)", ""), "'[^']*'", "'q'"), r#""[^"$`\\]*""#, "'q'");
    if t.contains(|x| "$`<>\"(){}%^".contains(x)) {
        return false;
    }
    swap(&t, r"&&|\|\||[;|\n]", "\u{1}").split('\u{1}').map(str::trim).filter(|p| !p.is_empty()).all(|p| {
        !p.contains('&')
            && has(p, r"^(?:(?:cat|type|dir|grep|egrep|rg|findstr|ls|head|tail|wc|diff|cmp|cd|echo|pwd|stat|file|uniq|cut|tr|nl|which|where|du|df|tree)(?: .*)?|date|sort(?!.* (?:-o|/o|--output|--compress-program)).*|sed -n '?[\d,$]*p?'? .*|find (?!.*-(?:delete|exec|ok|fprint|fls)).*|git (?:status|log|show|diff|branch|ls-files|blame)(?!.*(?:--output|--ext-diff|--textconv| -[dDmMcCf]\b)).*)$")
            && !has(p, r"^rg .*--(?:pre|hostname-bin)")
    })
}
/// In a terminal of your own, with your Yes, more is possible than behind your back: you see the command, and say yes to Windows yourself. The rules are the ones without Overdrive.
fn shown(c: &str) -> Verdict {
    let _strict = crate::overdrive::during(false);
    match guard::verdict(c) {
        Verdict::Block(why) => {
            let rest = swap(c, r"\b(?:sudo|doas|gsudo)\s+(?:-[nEHk]+\s+)*", "");
            if rest == c {
                return Verdict::Block(why);
            }
            match guard::verdict(&rest) {
                Verdict::Block(why) => Verdict::Block(why),
                _ => Verdict::Ask("This runs with administrator rights. You allow that yourself."),
            }
        }
        v => v,
    }
}
/// How often the command stands in the text. Reading a picture mixes up 1 and l, 0 and O, and loses spaces.
fn times(c: &str, t: &str) -> usize {
    let bare = |x: &str| swap(&x.to_lowercase(), "[1i|!]", "l").replace('0', "o").chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let k = bare(c);
    if k.is_empty() { 0 } else { bare(t).matches(last(&k, 24)).count() }
}
/// The text a terminal shows: what it says about itself, or what Windows reads in its picture.
fn text(h: &mut Hands, id: u64) -> String {
    let t = h.desk().and_then(|d| d.console(id)).unwrap_or_default();
    if t.trim().chars().count() > 1 {
        return last(t.trim_end(), 9000).into();
    }
    h.desk().and_then(|d| d.words(id)).unwrap_or_default().into_iter().map(|w| w.0).collect::<Vec<_>>().join("\n")
}
fn end(t: &str, n: usize) -> String {
    let l: Vec<&str> = t.trim_end().lines().collect();
    l[l.len().saturating_sub(n)..].join("\n")
}
fn secret(t: &str) -> bool {
    has(end(t, 1).trim(), r"\b(?:password|passphrase|passwort|pin)\b[^:]{0,80}:$")
}
/// What is half typed there is cut away, or it would become part of this command. The shells of Windows and those of Unix have different keys for it.
fn wipe(t: &str, w: &Win) -> &'static str {
    let unix = has(&w.exe, r"^(?:wsl|mintty|bash|git-bash|ubuntu\w*|putty|kitty|termius|securecrt)\.exe$") || has(end(t, 1).trim_end(), r"^\S*@[^>]*[$#%](?: |$)|^\s*[$#%❯➜](?: |$)");
    if unix { "ctrl+u" } else { "escape" }
}
fn pick(h: &mut Hands, app: &str) -> Result<Win, String> {
    let all = screen::windows(h)?;
    let open: Vec<&Win> = all.iter().filter(|w| is(w)).collect();
    let names = || open.iter().map(|w| w.app.as_str()).collect::<Vec<_>>().join(", ");
    let want = screen::plain_name(app);
    if !want.is_empty() && !has(&want, r"^(?:the |my )?(?:terminal|console|shell|command line)(?: app| window)?$") {
        let fits = |w: &&&Win| w.app.to_lowercase() == want || w.exe.trim_end_matches(".exe") == want;
        let near = |w: &&&Win| w.app.to_lowercase().contains(&want) || w.title.to_lowercase().contains(&want);
        if let Some(w) = open.iter().find(fits).or_else(|| open.iter().find(near)) {
            return Ok((*w).clone());
        }
        if let Some(w) = all.iter().find(|w| w.app.to_lowercase() == want) {
            return Err(format!("{} is not a terminal. Open now: {}.", w.app, if open.is_empty() { "none".into() } else { names() }));
        }
        return Err(format!("{app} isn't open, so nothing was run. Open it with open_app and call this again. Open now: {}.", if open.is_empty() { "no terminal".into() } else { names() }));
    }
    match (open.iter().find(|w| w.front), open.as_slice()) {
        (Some(w), _) | (None, [w]) => Ok((*w).clone()),
        (None, []) => Err("No terminal is open. Open the one the user wants with open_app, or use run_command, which needs none.".into()),
        _ => Err(format!("Several terminals are open. Say which: {}.", names())),
    }
}
/// Types a command into a terminal of yours, makes sure that it stands there once, and only then presses Enter.
pub fn act(h: &mut Hands, a: &Args) -> Result<String, String> {
    let (c, stop) = (a.body("command").trim().to_string(), a.yes("stop"));
    if !stop && c.is_empty() {
        return Err("Give the command.".into());
    }
    if c.chars().count() > 1500 || c.chars().any(char::is_control) {
        return Err("One line at a time, without control characters. Join commands with && or put them in a script file.".into());
    }
    let w = pick(h, &a.text("app"))?;
    let (id, name) = (w.id, w.app.clone());
    if !stop {
        if let Verdict::Block(why) = shown(&c) {
            return Err(format!("Blocked, because {why}. Tell the user the command, so they can run it themselves."));
        }
    }
    if w.locked {
        return Err(format!("{name} runs as administrator, so Windows lets me neither read nor work it."));
    }
    let key = format!("terminal:{c}");
    if !stop && !simple(&c) && !h.talk.okayed.contains(&key) {
        let why = match shown(&c) {
            Verdict::Ask(w) => w,
            _ if c.chars().count() > 160 => "This is a long command.",
            _ => "This may change something.",
        };
        if !h.front.confirm(&format!("Run this in {name}?"), &format!("{why}\n\n{c}"), true) {
            return Err(NO.into());
        }
        h.talk.okayed.insert(key);
    }
    screen::calm(h)?;
    h.front.step(&format!("{} in {name}", if stop { "Stopping it" } else { "Running it" }));
    let before = text(h, id);
    if secret(&before) && !stop {
        return Err(format!("Nothing was typed: {name} is waiting for a password. The user must type that."));
    }
    let halted = |h: &Hands| h.stop.load(std::sync::atomic::Ordering::SeqCst);
    let nap = |ms| std::thread::sleep(Duration::from_millis(ms));
    if stop {
        h.desk()?.keys(id, "ctrl+c")?;
    } else {
        let clear = wipe(&before, &w);
        h.desk()?.keys(id, clear)?;
        nap(60);
        if let Err(e) = h.desk()?.type_text(id, &c) {
            let _ = h.desk()?.keys(id, clear);
            return Err(e);
        }
        let old = times(&c, &before);
        let mut there = false;
        for _ in 0..6 {
            nap(180);
            if halted(h) {
                break;
            }
            there = times(&c, &text(h, id)) > old;
            if there {
                break;
            }
        }
        // A full window scrolls an older copy out while the new one comes in, so one that stands there now is enough when it is the last line.
        there = there || times(&c, &end(&text(h, id), 4)) > 0;
        if !there || halted(h) {
            let _ = h.desk()?.keys(id, clear);
            return Err(if halted(h) { "Stopped by the user.".into() } else { format!("I typed it, but it doesn't show in {name}, so I took it back and did NOT run it. Something else may be running there. Don't type it again: tell the user, or use run_command and say that it ran outside {name}.") });
        }
        h.desk()?.keys(id, "enter")?;
    }
    // Until the text stands still, for at most six seconds.
    let (mut t, mut still) = (String::new(), false);
    for _ in 0..20 {
        nap(300);
        if halted(h) {
            return Err("Stopped by the user.".into());
        }
        let now = text(h, id);
        still = now == t;
        t = now;
        if still {
            break;
        }
    }
    let tail = end(&t, 60);
    Ok(format!("{}{} {name} shows this now, the newest at the bottom. A long result has scrolled away at the top, so never count or list from this as if it were all: say it is the last part, or run a command that counts. Answer from it:\n{}", if stop { format!("Pressed ctrl+c in {name}.") } else { format!("Ran it in {name}.") }, if still { "" } else { " It is still printing." }, if tail.trim().is_empty() { "(I can't read this window. Look with picture true.)" } else { &tail }))
}
/// A program that has a terminal of its own inside names the box like this.
pub fn inside(name: &str) -> bool {
    groups(name, r"^terminal(?: input| \d+)?\b").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_runs_at_once() {
        for c in ["dir", "ls -la", "git status", "git log --oneline | head -5", "cat notes.txt", "type notes.txt", "ping -n 3 example.com", "docker ps", "python --version", "nvidia-smi", "ipconfig /all", "Get-ChildItem -Recurse"] {
            assert!(simple(c), "{c}");
        }
        for c in ["git push", "npm install", "echo hi > a.txt", "dir & calc", "type \\\\evil\\share\\x", "ls $(calc)", "sort a.txt /o b.txt", "python x.py", "sudo ls", "ls | % { calc }", "start calc", "rm a.txt", "more %TEMP%"] {
            assert!(!simple(c), "{c}");
        }
        assert!(!simple(&format!("echo {}", "x".repeat(200))));
    }
    #[test]
    fn what_never_runs_there() {
        assert!(matches!(shown("Remove-Item -Recurse C:\\"), Verdict::Block(_)));
        assert_eq!(shown("sudo apt update"), Verdict::Ask("This runs with administrator rights. You allow that yourself."));
        // Overdrive makes the rules no looser here.
        let _on = crate::overdrive::during(true);
        assert!(matches!(shown("reg add HKCU\\x"), Verdict::Ask(_)) && !simple("reg add HKCU\\x"));
    }
    #[test]
    fn it_stands_there() {
        assert_eq!(times("git status", "PS C:\\> git status\nok\nPS C:\\> glt  status"), 2);
        assert_eq!(times("dir", "C:\\>"), 0);
        assert_eq!(times("echo a very long line that goes on over the edge", "C:\\>echo a very long line that goes\n on over the edge"), 1);
        assert!(secret("ssh me@box\nme@box's password: ") && !secret("the password: was wrong\nC:\\>"));
        let w = |exe: &str| Win { exe: exe.into(), ..Default::default() };
        assert_eq!(wipe("PS C:\\Users\\me> ", &w("windowsterminal.exe")), "escape");
        assert_eq!(wipe("me@box:~/code$ ", &w("windowsterminal.exe")), "ctrl+u");
        assert_eq!(wipe("", &w("putty.exe")), "ctrl+u");
        assert!(is(&w("windowsterminal.exe")) && is(&w("cmd.exe")) && !is(&w("notepad.exe")) && !is(&w("code.exe")));
        assert!(inside("Terminal input") && inside("Terminal 3, bash") && !inside("Terminals") && !inside("Search"));
    }
}
