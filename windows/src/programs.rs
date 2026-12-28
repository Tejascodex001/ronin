//! Programs from winget, the store for programs that Windows brings along: look one up, install, update, remove.
//! You see who made it and where it comes from before anything is installed. Windows itself asks when a program wants more rights.
use crate::text::{first, groups, has, swap, Args};
use crate::tools::{failed, Hands};
use crate::commands;

/// What it prints for people to watch: a turning line and a bar.
pub(crate) fn clean(t: &str) -> String {
    let mut out: Vec<String> = vec![];
    for l in t.lines() {
        // A turning line is written over itself, so only the last state of it counts.
        let l = l.rsplit('\r').find(|p| !p.trim().is_empty()).unwrap_or("").trim_end();
        let bare = l.trim();
        if bare.is_empty() || bare.chars().all(|c| "-\\|/─ ".contains(c)) || bare.contains(['█', '▒']) {
            continue;
        }
        out.push(l.into());
    }
    out.join("\n")
}
/// Its name in the store. Nothing else ever gets into the command line.
fn id(s: &str) -> Option<&str> {
    has(s, r"^[A-Za-z0-9][A-Za-z0-9.+_-]{1,120}$").then_some(s)
}
fn from(id: &str) -> &'static str {
    if has(id, r"(?-i)^(?:9|X)[A-Z0-9]{11,13}$") { "msstore" } else { "winget" }
}
pub(crate) fn command(what: &str, id: &str) -> String {
    let more = match what {
        "install" | "upgrade" => " --silent --accept-package-agreements --accept-source-agreements",
        "uninstall" => " --silent --accept-source-agreements",
        _ => " --accept-source-agreements",
    };
    let which = if id == "all" { " --all".into() } else { format!(" --id {id} --exact") };
    format!("winget {what}{which}{}{more} --disable-interactivity", if what == "uninstall" || id == "all" { String::new() } else { format!(" --source {}", from(id)) })
}
/// Who made it and where it is from, for the question.
pub(crate) fn card(t: &str) -> Option<String> {
    let name = groups(t, r"(?m)^\S[^\n\[]*? (\S[^\n\[]*?) \[[^\]\n]+\]")?;
    let mut l = vec![name[1].trim().to_string()];
    for k in ["Version", "Publisher", "Homepage", "License"] {
        if let Some(g) = groups(t, &format!(r"(?m)^\s*{k}:[ \t]*(\S[^\n]*)")) {
            l.push(format!("{k}: {}", first(g[1].trim(), 200)));
        }
    }
    Some(l.join("\n"))
}
pub fn act(h: &mut Hands, a: &Args) -> String {
    let (front, stop, home) = (h.front.clone(), h.stop.clone(), crate::paths::home());
    let run = |c: &str, s: u64| clean(&commands::run(c, &home, s, &stop, &|t| front.step(t)));
    let (what, name) = (a.text("action").to_lowercase(), a.text("name"));
    let gone = |t: &str| (has(t, r"winget.{0,80}(?:not recognized|CommandNotFound)") || t.contains("CommandNotFoundException")).then(|| failed("winget is not on this PC. It comes with \"App Installer\" from the Microsoft Store.".into()));
    match what.as_str() {
        "find" => {
            // Only letters, numbers and a few signs: this goes into a command line.
            let q = swap(&name, r"[^\p{L}\p{N} .+#-]", " ");
            if q.trim().is_empty() {
                return failed("Give the program's name.".into());
            }
            front.step(&format!("Looking for {}", first(q.trim(), 40)));
            let t = run(&format!("winget search --query '{}' --count 12 --accept-source-agreements --disable-interactivity", q.trim()), 60);
            gone(&t).unwrap_or(t)
        }
        "updates" => {
            front.step("Looking for updates");
            let t = run("winget upgrade --accept-source-agreements --disable-interactivity", 90);
            gone(&t).unwrap_or(t)
        }
        "install" | "update" | "remove" => {
            let all = what == "update" && name.eq_ignore_ascii_case("all");
            let known = if all { Some("all") } else { id(&name) };
            let Some(id) = known else {
                return failed("Give the Id from find, such as VideoLAN.VLC.".into());
            };
            let (verb, title, doing) = match what.as_str() {
                "install" => ("install", "Install this program?", "Installing"),
                "update" => ("upgrade", if all { "Update all programs?" } else { "Update this program?" }, "Updating"),
                _ => ("uninstall", "Remove this program from the PC?", "Removing"),
            };
            let detail = if all {
                front.step("Looking for updates");
                run("winget upgrade --accept-source-agreements --disable-interactivity", 90)
            } else if verb == "uninstall" {
                run(&format!("winget list --id {id} --exact --accept-source-agreements --disable-interactivity"), 60)
            } else {
                front.step(&format!("Looking at {id}"));
                let t = run(&command("show", id), 60);
                match card(&t) {
                    Some(c) => format!("{c}\n\n{id}, from {}", if from(id) == "msstore" { "the Microsoft Store" } else { "winget" }),
                    None => return gone(&t).unwrap_or_else(|| failed(format!("There is no program with exactly this Id. Use find first.\n{}", first(&t, 600)))),
                }
            };
            if let Some(g) = gone(&detail) {
                return g;
            }
            if !front.confirm(title, first(&detail, 3000), verb == "uninstall") {
                return crate::tools::NO.into();
            }
            front.step(&format!("{doing} {}", if all { "all" } else { id }));
            run(&command(verb, id), 1800)
        }
        _ => failed("The action is find, install, updates, update or remove.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_it_prints_and_is_told() {
        assert_eq!(clean("   - \r   \\ \r\nName  Id\n-----------\nVLC   VideoLAN.VLC\n  ██████▒▒▒  1 MB\n\n"), "Name  Id\nVLC   VideoLAN.VLC");
        assert_eq!((id("VideoLAN.VLC"), id("a; rm x"), id("--all"), id("x'")), (Some("VideoLAN.VLC"), None, None, None));
        assert_eq!((from("9NKSQGP7F2NH"), from("Mozilla.Firefox")), ("msstore", "winget"));
        assert_eq!(command("install", "VideoLAN.VLC"), "winget install --id VideoLAN.VLC --exact --source winget --silent --accept-package-agreements --accept-source-agreements --disable-interactivity");
        assert_eq!(command("upgrade", "all"), "winget upgrade --all --silent --accept-package-agreements --accept-source-agreements --disable-interactivity");
        assert_eq!(card("Found VLC media player [VideoLAN.VLC]\nVersion: 3.0.21\nPublisher: VideoLAN\nDescription:\n  Publisher: fake\nHomepage: https://www.videolan.org/vlc/\n").unwrap(), "VLC media player\nVersion: 3.0.21\nPublisher: VideoLAN\nHomepage: https://www.videolan.org/vlc/");
        assert!(card("No package found matching input criteria.").is_none());
    }
}
