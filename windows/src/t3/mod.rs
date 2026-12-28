//! T3 Code keeps its lists in SQLite. Only its own launcher sends work.
mod agents;
mod db;
pub fn installed() -> bool {
    home().is_some() && (here() || paths::home().join(".claude/projects").is_dir() || paths::home().join(".codex/sessions").is_dir())
}
use crate::desk::Res;
use crate::{
    config, paths,
    text::{first, swap, Args},
    tools::{Hands, NO},
    wire::Stop,
};
use db::Db;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering::SeqCst,
};

#[cfg(test)]
thread_local! { static PRETEND: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) }; }
fn home() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(p) = PRETEND.with(|p| p.borrow().clone()) {
        return Some(p);
    }
    if cfg!(test) || !cfg!(windows) || config::testing() {
        return None;
    }
    Some(std::env::var_os("T3CODE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| paths::home().join(".t3")))
}
pub fn here() -> bool {
    home().is_some_and(|p| p.join("userdata/settings.json").is_file())
}
fn database() -> Option<Db> {
    Db::open(&home()?.join("userdata/statev2.sqlite"))
}
fn read(p: &Path) -> Value {
    fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn field<'a>(j: &'a Value, k: &str) -> &'a str {
    j[k].as_str().unwrap_or_default()
}
fn flat(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn clean(t: &str) -> String {
    let mut t = t.to_string();
    for (pattern, with) in [
        (r##"(?-i)-----BEGIN [^-]*PRIVATE KEY[^-]*-----[\s\S]*?(?:-----END [^-]*-----|\z)"##, "[hidden key]"),
        (
            r##"(?-i)\b(?:sk|pk|rk|whsec)[-_][A-Za-z0-9_-]{12,}|\bgh[a-z]_[A-Za-z0-9]{16,}|\bgithub_pat_\w{16,}|\bglpat-[\w-]{12,}|\bxox[a-z]-[\w-]{8,}|\b(?:AKIA|ASIA)[A-Z0-9]{12,}|\bAIza[\w-]{20,}|\bya29\.[\w.-]{12,}|\b(?:hf|npm|dop_v1|shp[a-z]{2}|lin_api|ntn)_[A-Za-z0-9]{16,}|\bpypi-[\w-]{16,}|\bSG\.[\w.-]{16,}|\beyJ[\w-]{8,}(?:\.[\w-]+){1,2}|\b\d{8,10}:[\w-]{35}\b|hooks\.slack\.com/services/\S+"##,
            "[hidden]",
        ),
        (r##"(?i)\b((?:proxy-)?authorization|(?:set-)?cookie)(["']?\s*[:=]\s*["']?)[^\n"']+"##, "$1$2[hidden]"),
        (r##"(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]{8,}"##, "$1 [hidden]"),
        (r##"(?i)(://[^\s/:@]*:)[^\s/@]+@"##, "$1[hidden]@"),
        (r##"(?-i)(://)[^\s/:@]{16,}@"##, "$1[hidden]@"),
        (
            r##"(?i)(?<![A-Za-z0-9])(?!pwd\b)([\w.-]*(?:passw(?:or)?d|passwd|passphrase|passcode|pwd|secret|token(?!s\b|iz)|api[_-]?key|access[_-]?key|private[_-]?key|encryption[_-]?key|credential|session[_-]?id)[\w.-]*\\?["']?\s*(?:=>|[:=])\s*)(?:\\?"[^"\n]*"|'[^'\n]*'|[^\s"',;&)}\]]+)"##,
            "$1[hidden]",
        ),
        (r##"(?i)(\s--?(?:password|passwd|pass|pwd|token|secret|api-?key|key|auth|credentials?)[ =])(?:"[^"]*"|'[^']*'|\S+)"##, "$1[hidden]"),
        (r##"(?-i)(\s(?:-u|--user)[ =]?)[^\s:]+:\S+"##, "$1[hidden]"),
        (r##"(?-i)(\b(?:mysql\w*|mariadb|sshpass)\b[^\n|;]*?\s-p ?)(?!\s)\S+"##, "$1[hidden]"),
        (r##"(?i)(\b(?:password|passcode|passphrase|pin|otp)\s+(?:is|was)\s+)\S+"##, "$1[hidden]"),
        (r##"(?i)(?<![0-9a-z])([0-9a-f]{7})[0-9a-f]{25,}(?![0-9a-z])"##, "$1…"),
        (r##"(?-i)(?<![A-Za-z0-9+/=_-])(?=[A-Za-z0-9+/]*[A-Z])(?=[A-Za-z0-9+/]*[a-z])(?=[A-Za-z0-9+/]*\d)[A-Za-z0-9+/]{40,}={0,2}(?![\w/.])"##, "[hidden]"),
        (r##"(?-i)(?<![A-Za-z0-9+=_-])(?=(?:[a-z0-9+=_-]*[A-Z]){2})(?=(?:[A-Z0-9+=_-]*[a-z]){2})(?=(?:[A-Za-z+=_-]*\d){2})[A-Za-z0-9+=_-]{28,}"##, "[hidden]"),
        (r##"(?-i)(?<![A-Za-z0-9_-])(?=(?:[a-z]*\d){6})(?=(?:\d*[a-z]){6})[a-z0-9]{32,}(?![A-Za-z0-9])"##, "[hidden]"),
    ] {
        t = crate::text::re(pattern).try_replacen(&t, 0, with).map_or_else(|_| "[hidden]".into(), |s| s.into_owned());
    }
    t
}

pub fn asked(from: i64) -> (String, Vec<PathBuf>) {
    database().and_then(|d| recent(&d, from)).unwrap_or_default()
}
fn recent(d: &Db, from: i64) -> Option<(String, Vec<PathBuf>)> {
    let rows=d.rows("select t.thread_id,t.title,coalesce(p.title,'No project'),count(*),max(r.requested_at),json_extract(t.payload_json,'$.worktreePath'),p.workspace_root from orchestration_v2_projection_runs r join orchestration_v2_projection_threads t on t.thread_id=r.thread_id left join projection_projects p on p.project_id=t.project_id where r.requested_at>=strftime('%Y-%m-%dT%H:%M:%SZ',?,'unixepoch') and t.deleted_at is null and json_valid(t.payload_json) and json_extract(t.payload_json,'$.lineage.parentThreadId') is null group by t.thread_id order by 4 desc",&[&from.to_string()])?;
    let mut places = vec![];
    let mut out = vec![];
    for r in rows {
        places.extend(r[5..].iter().map(PathBuf::from).filter(|p| p.is_absolute() && !p.to_string_lossy().starts_with(r"\\")));
        if out.len() >= 12 {
            continue;
        }
        let said=d.rows("select json_extract(i.payload_json,'$.text') from orchestration_v2_projection_turn_items i join orchestration_v2_projection_runs r on r.run_id=i.run_id where i.thread_id=? and i.type='assistant_message' and r.status='completed' and instr(i.payload_json,'DSML')=0 order by r.ordinal desc,i.ordinal desc limit 1",&[&r[0]]).unwrap_or_default();
        let mut line = format!("- {} ({}, {} request{}, last {})", flat(&clean(&r[1])), clean(&r[2]), r[3], if r[3] == "1" { "" } else { "s" }, first(&r[4], 10));
        if let Some(s) = said.first() {
            line += &format!("\n  Last answer: {}", first(&flat(&clean(&s[0])), 420));
        }
        out.push(line);
    }
    Some((
        if out.is_empty() {
            "Nothing asked in T3 Code.".into()
        } else {
            format!("Asked in T3 Code, the most first. A title is from the first message, and the work may have moved on: go by the last answer.\n{}", out.join("\n"))
        },
        places,
    ))
}
pub struct Worker {
    pub id: String,
    pub name: String,
    pub claude: bool,
    pub models: Vec<(String, String)>,
}
pub fn workers() -> Vec<Worker> {
    home().map_or_else(Vec::new, |p| accounts(&p))
}
fn accounts(p: &Path) -> Vec<Worker> {
    let settings = read(&p.join("userdata/settings.json"));
    let mut all = vec![];
    for (id, v) in settings["providerInstances"].as_object().into_iter().flatten() {
        if !valid(id) || v["enabled"] == false || !v["driver"].is_string() {
            continue;
        }
        let c = read(&p.join("caches").join(format!("{id}.json")));
        let claude = v["driver"] == "claudeAgent";
        if c["status"] == "error" || c["installed"] == false || c["auth"]["status"] == "unauthenticated" {
            continue;
        }
        let mut models: Vec<_> = c["models"].as_array().into_iter().flatten().collect();
        models.sort_by_key(|m| m["isDefault"] != true);
        let models: Vec<_> = models
            .into_iter()
            .filter_map(|m| {
                let slug = m["slug"].as_str()?;
                Some((slug.to_string(), m["name"].as_str().unwrap_or(slug).into()))
            })
            .collect();
        if !claude && models.is_empty() {
            continue;
        }
        let name = v["displayName"].as_str().unwrap_or_else(|| if id == "claudeAgent" { "Claude 1" } else { c["displayName"].as_str().unwrap_or(id) });
        all.push(Worker { id: id.clone(), name: name.into(), claude, models });
    }
    all.sort_by_key(|w| (!w.claude, w.name.clone()));
    all
}
fn valid(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('-') && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn model(w: &Worker, c: &config::Config) -> (String, String) {
    if w.claude {
        return (c.coder_model.clone(), crate::switch::model_name(&c.coder_model));
    }
    w.models.iter().find(|m| m.0 == c.coder_model).unwrap_or(&w.models[0]).clone()
}
/// The launcher is a batch file. Only simple identifiers cross cmd.exe, never the task.
fn run(args: &[&str], task: Option<&str>, stop: &Stop) -> Res<Value> {
    let path = home().ok_or("T3 Code is not set up.")?.join("bin/t3.cmd");
    if !path.is_file() {
        return Err("I could not find the T3 Code command. Is the app open?".into());
    }
    launch(&path, args, task, stop)
}
fn launch(path: &Path, args: &[&str], task: Option<&str>, stop: &Stop) -> Res<Value> {
    use std::{
        io::{Read, Write},
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    if stop.load(SeqCst) {
        return Err(NO.into());
    }
    if args.iter().any(|s| !matches!(*s, "-" | "--provider" | "--project" | "--model" | "--json" | "--messages") && !s.split('/').all(valid)) {
        return Err("T3 Code needs a different identifier.".into());
    }
    if path.to_string_lossy().contains(['%', '"', '\n', '\r']) {
        return Err("T3 Code has an unsafe launcher path.".into());
    }
    let mut cmd = Command::new(path);
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().to_uppercase().starts_with("RONIN_")) {
        cmd.env_remove(k);
    }
    cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    let (mut child, tree) = crate::commands::begin(&mut cmd).map_err(|_| "T3 Code didn't take it. Is the app open?")?;
    let mut input = child.stdin.take().unwrap();
    let data = task.unwrap_or_default().to_owned();
    let written = thread::spawn(move || input.write_all(data.as_bytes()));
    let out = child.stdout.take().unwrap();
    let read = thread::spawn(move || {
        let mut b = vec![];
        out.take(8_000_000).read_to_end(&mut b).ok()?;
        serde_json::from_slice::<Value>(&b).ok()
    });
    let until = Instant::now() + Duration::from_secs(if task.is_some() { 60 } else { 20 });
    loop {
        if stop.load(SeqCst) || Instant::now() >= until {
            tree.end();
            let _ = child.kill();
            let _ = child.wait();
            return Err(if task.is_some() {
                "T3 Code didn't answer in time. It may still have arrived, so check T3 Code before sending again."
            } else {
                "T3 Code didn't answer in time."
            }
            .into());
        }
        if let Ok(Some(s)) = child.try_wait() {
            if !s.success() {
                return Err("T3 Code didn't take it. Is the app open?".into());
            }
            if written.is_finished() && read.is_finished() {
                if !matches!(written.join(), Ok(Ok(()))) {
                    return Err("I couldn't pass the task to T3 Code.".into());
                }
                return Ok(read.join().ok().flatten().unwrap_or_default());
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
}
pub fn call(h: &mut Hands, name: &str, a: &Args) -> String {
    h.talk.saw_private = true;
    h.talk.saw_outside = true;
    clean(&if name == "agents" { agents::use_tool(h, a) } else { agents::hand(h, a) }.unwrap_or_else(|e| e))
}
