//! What the user worked on in the last days, in one go: the files they had open, and the commits under their own name.
//! Projects are shared. The work of others stands apart, because in a stand-up it would be a false claim.
use crate::files::closed;
use crate::paths::{home, key, project, short};
use crate::text::{first, groups, swap, Args};
use crate::tools::Hands;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

struct Commit {
    id: String,
    day: String,
    who: String,
    what: String,
}
#[derive(Default)]
struct Repo {
    name: String,
    mine: Vec<Commit>,
    others: Vec<Commit>,
}
/// Day and time on the clock here.
fn local(t: i64) -> (String, String) {
    let t = t + crate::pc::zone(t);
    let ((y, m, d), s) = (crate::plan::date(t.div_euclid(86_400)), t.rem_euclid(86_400));
    (format!("{y}-{m:02}-{d:02}"), format!("{:02}:{:02}", s / 3600, s / 60 % 60))
}
fn git(at: &Path, args: &[&str], seconds: u64) -> Option<String> {
    let mut c = Command::new("git");
    // Nothing in the project can start a program here, and nothing is written or asked.
    c.arg("-C").arg(at).args(["-c", "log.showSignature=false", "-c", "core.fsmonitor=false"]).args(args).env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0");
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().starts_with("RONIN_")) {
        c.env_remove(k);
    }
    crate::commands::answer(c, seconds)
}
fn log(at: &Path, from: i64) -> Option<Repo> {
    // Not what was put aside, not the snapshots of other programs, no merges.
    let l = git(at, &["log", "--exclude=refs/t3/*", "--exclude=refs/stash", "--all", "--no-merges", "--no-show-signature", "-n", "500", &format!("--since={from}"), "--format=%H%x1f%ae%x1f%an%x1f%at%x1f%s"], 8)?;
    if l.trim().is_empty() {
        return None;
    }
    let set = git(at, &["config", "--get-regexp", r"^(user\.(name|email)|remote\.origin\.url)$"], 5).unwrap_or_default();
    let set: Vec<(&str, &str)> = set.lines().filter_map(|l| l.trim().split_once(' ')).collect();
    let me: Vec<String> = set.iter().filter(|s| s.0.starts_with("user.")).map(|s| s.1.to_lowercase()).collect();
    // A folder may be called anything. The name on GitHub is what people know it by.
    let far = set.iter().rfind(|s| s.0 == "remote.origin.url").and_then(|s| groups(s.1, r"([^/:\\]+?)(?:\.git)?/?$"));
    let mut r = Repo { name: far.map_or_else(|| at.file_name().unwrap_or_default().to_string_lossy().into_owned(), |g| g[1].clone()), ..Default::default() };
    for l in l.lines() {
        let p: Vec<&str> = l.splitn(5, '\u{1f}').collect();
        let [id, mail, who, t, what] = p[..] else { continue };
        let c = Commit { id: id.into(), day: local(t.parse().unwrap_or(0)).0, who: who.into(), what: first(what.trim(), 110).into() };
        if me.contains(&mail.to_lowercase()) || me.contains(&who.to_lowercase()) { r.mine.push(c) } else { r.others.push(c) }
    }
    Some(r)
}
/// Folders that were open in VS Code or one of the editors made from it. All of them keep the list the same way.
fn editors() -> Vec<PathBuf> {
    let at = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from) } else { Some(home().join("Library/Application Support")) };
    let dirs = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    let mut l: Vec<_> = at.into_iter().flat_map(dirs).flat_map(|d| dirs(d.join("User").join("workspaceStorage"))).filter_map(|d| {
        let f = d.join("workspace.json");
        let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).ok()?).ok()?;
        let p = url::Url::parse(j["folder"].as_str()?).ok()?.to_file_path().ok()?;
        Some((std::fs::metadata(&d).and_then(|m| m.modified()).ok()?, p))
    }).collect();
    l.sort_by(|a, b| b.0.cmp(&a.0));
    l.into_iter().take(100).map(|x| x.1).collect()
}
/// Projects under git, each one once: further checkouts of it share one history.
fn repos(near: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut l = near;
    let mut roots: Vec<PathBuf> = ["source/repos", "Projects", "Developer", "Code", "GitHub", "src", "dev", "git", "repos", "work"].iter().map(|d| home().join(d)).collect();
    roots.push(crate::paths::known("Documents").join("GitHub"));
    if cfg!(windows) {
        roots.extend(["dev", "code", "src", "git", "repos", "projects"].iter().map(|d| Path::new("C:\\").join(d)));
    }
    for r in roots {
        let mut in_it: Vec<_> = std::fs::read_dir(r).into_iter().flatten().flatten().map(|e| e.path()).collect();
        in_it.sort();
        l.extend(in_it);
    }
    let mut seen = HashSet::new();
    l.retain(|f| {
        let g = f.join(".git");
        if closed(f) || !g.exists() {
            return false;
        }
        let far = std::fs::read_to_string(&g).ok().and_then(|t| groups(&t, r"^gitdir: (.+?)(?:[/\\]worktrees[/\\][^/\\\n]+)?\s*$")).map(|t| PathBuf::from(&t[1]));
        seen.insert(key(&crate::paths::real(&far.unwrap_or(g))))
    });
    l.truncate(200);
    l
}
fn logs(l: Vec<PathBuf>, from: i64) -> Vec<Repo> {
    let (l, out) = (Mutex::new(l.into_iter()), Mutex::new(vec![]));
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| loop {
                let Some(f) = l.lock().unwrap().next() else { break };
                if let Some(r) = log(&f, from) {
                    out.lock().unwrap().push(r)
                }
            });
        }
    });
    out.into_inner().unwrap()
}
fn tell(days: i64, files: &[(PathBuf, i64)], mut l: Vec<Repo>, asked: String) -> String {
    let s = |n: usize| if n == 1 { "" } else { "s" };
    l.sort_by(|a, b| b.mine.len().cmp(&a.mine.len()).then(a.name.cmp(&b.name)));
    // Copies of one project hold the same commits. Each counts once.
    let mut seen = HashSet::new();
    let (mut mine, mut others) = (vec![], vec![]);
    for r in l {
        let m: Vec<_> = r.mine.into_iter().filter(|c| seen.insert(c.id.clone())).collect();
        if !m.is_empty() {
            let mut t = vec![];
            let mut day = "";
            for c in m.iter().take(12) {
                t.push(if c.day == day { c.what.clone() } else { format!("[{}] {}", c.day, c.what) });
                day = &c.day;
            }
            mine.push(format!("- {}, {} commit{}: {}{}", r.name, m.len(), s(m.len()), t.join("; "), if m.len() > 12 { format!("; and {} more", m.len() - 12) } else { String::new() }));
        }
        let mut o = BTreeMap::<String, usize>::new();
        r.others.into_iter().filter(|c| seen.insert(c.id.clone())).for_each(|c| *o.entry(c.who).or_default() += 1);
        if !o.is_empty() {
            let mut o: Vec<_> = o.into_iter().collect();
            o.sort_by(|a, b| b.1.cmp(&a.1));
            others.push(format!("{}: {}", r.name, o.iter().take(4).map(|(w, n)| format!("{w} {n}")).collect::<Vec<_>>().join(", ")));
        }
    }
    let mut out = vec![format!("What the user worked on in the last {days} day{}. This is all there is, so answer from it, without looking further. Name the biggest first.", s(days as usize))];
    if !asked.is_empty() { out.push(asked); }
    if !files.is_empty() {
        let mut t = String::from("Files the user had open, the last one first:");
        let mut day = String::new();
        for (p, at) in files.iter().take(50) {
            let (d, time) = local(*at);
            if d != day {
                t += &format!("\n{d}");
                day = d;
            }
            t += &format!("\n- {time} {}", short(p));
        }
        if files.len() > 50 {
            t += &format!("\nand {} more", files.len() - 50);
        }
        out.push(t);
    }
    out.extend((!mine.is_empty()).then(|| format!("Commits under the user's own name:\n{}", mine.iter().take(12).cloned().collect::<Vec<_>>().join("\n"))));
    out.extend((!others.is_empty()).then(|| format!("Done by OTHERS in the same projects. Not the user's work, never say it was: {}.", others.iter().take(12).cloned().collect::<Vec<_>>().join("; "))));
    if out.len() == 1 {
        return format!("Nothing found for the last {days} day{}: no files opened that Windows remembers, and no commits.", s(days as usize));
    }
    out.join("\n\n")
}
pub fn done(h: &mut Hands, a: &Args) -> String {
    let days = a.int("days").unwrap_or(2).clamp(1, 31);
    h.front.step("Looking at what you worked on");
    let from = crate::pc::unix() - days * 86_400;
    let mut files: Vec<_> = h.shell.recent().into_iter().filter(|(p, t)| *t >= from && !closed(p) && p.extension().is_some()).collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));
    let (asked, places) = crate::t3::asked(from);
    let near = places.into_iter().chain(files.iter().filter_map(|f| project(&f.0)).chain(editors())).collect();
    let r = tell(days, &files, logs(repos(near), from), asked);
    swap(&r, r"[\x00-\x08\x0b-\x1f]", "")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yours_and_theirs() {
        let d = std::env::temp_dir().join(format!("ronin work {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let g = |a: &[&str]| git(&d, a, 20);
        if g(&["init", "-q"]).is_none() {
            return println!("no git here");
        }
        for (k, v) in [("user.name", "Me Myself"), ("user.email", "me@example.com"), ("remote.origin.url", "https://github.com/x/shop.git"), ("commit.gpgsign", "false")] {
            g(&["config", k, v]).unwrap();
        }
        g(&["commit", "-q", "--allow-empty", "-m", "Pay by card"]).unwrap();
        g(&["commit", "-q", "--allow-empty", "--author", "Ann <ann@example.com>", "-m", "Her part"]).unwrap();
        let from = crate::pc::unix() - 86_400;
        assert_eq!(repos(vec![d.clone(), d.clone()]).iter().filter(|p| **p == d).count(), 1);
        let l = logs(vec![d.clone(), d.clone(), d.join("none")], from);
        assert!(l.len() == 2 && l[0].name == "shop");
        let t = tell(2, &[(home().join("Rent.docx"), crate::pc::unix())], l, String::new());
        assert!(t.contains("- shop, 1 commit: [2") && t.contains("] Pay by card\n") && t.contains("never say it was: shop: Ann 1.") && t.contains("Rent.docx") && !t.contains("Her part"), "{t}");
        assert!(tell(1, &[], vec![], String::new()).starts_with("Nothing found for the last 1 day:"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
