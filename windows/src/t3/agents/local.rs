//! A terminal is never a place to inject keystrokes. A confirmed reply goes on the clipboard.
use super::*;
use crate::desk::Shell;
use std::io::{Read, Seek, SeekFrom};

fn files(p: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink())).map(|e| e.path())
}
fn tail(p: &Path) -> Vec<Value> {
    let Ok(mut f) = fs::File::open(p) else { return vec![] };
    let mut buf = vec![];
    let n = f.metadata().map_or(0, |m| m.len()).saturating_sub(3_000_000);
    if f.seek(SeekFrom::Start(n)).is_err() || f.take(3_000_000).read_to_end(&mut buf).is_err() {
        return vec![];
    }
    buf.split(|&c| c == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).collect()
}
fn session(r: &mut Row, lines: &[Value]) {
    let mut log = vec![];
    let mut question = String::new();
    for j in lines {
        if j["isSidechain"] == true || j["isMeta"] == true {
            continue;
        }
        let p = &j["payload"];
        let m = &j["message"];
        if j["type"] == "user" && m["content"].is_string() || p["type"] == "user_message" {
            r.blocked = false;
            question.clear();
            r.state = 2;
        }
        let mut say = |kind: &str, text: &str| {
            if text.is_empty() {
                return;
            }
            if kind == "user" {
                r.title = first(&flat(text), 80).into();
            }
            r.what = first(&flat(text), 300).into();
            log.push(format!("{kind}: {}", first(text, 1200)));
        };
        match field(j, "type") {
            "user" | "assistant" => {
                if m["stop_reason"] == "end_turn" {
                    r.state = 3
                }
                if j["isApiErrorMessage"] == true {
                    r.state = 1
                }
                let role = field(j, "type");
                say(role, field(m, "content"));
                for x in m["content"].as_array().into_iter().flatten() {
                    match field(x, "type") {
                        "text" => say(role, field(x, "text")),
                        "tool_use" => {
                            let name = field(x, "name");
                            if matches!(name, "AskUserQuestion" | "ExitPlanMode") {
                                r.blocked = true;
                                r.state = 0;
                            }
                            say(name, if x["input"]["command"].is_string() { field(&x["input"], "command") } else { name })
                        }
                        "tool_result" => {
                            r.blocked = false;
                            r.state = 2;
                            if x["is_error"] == true {
                                say("error", field(x, "content"))
                            }
                        }
                        _ => {}
                    }
                }
            }
            "event_msg" | "response_item" => match field(p, "type") {
                "task_started" | "turn_started" => r.state = 2,
                "turn_complete" | "task_complete" | "turn_aborted" => r.state = 3,
                "error" | "stream_error" => {
                    r.state = 1;
                    say("error", field(p, "message"))
                }
                "user_message" => say("user", field(p, "message")),
                "agent_message" => say("assistant", field(p, "message")),
                "function_call" => {
                    let args: Value = serde_json::from_str(field(p, "arguments")).unwrap_or_default();
                    match field(p, "name") {
                        "request_user_input" | "request_secret" => {
                            r.blocked = true;
                            r.state = 0;
                            question = field(p, "call_id").into();
                        }
                        name => say(name, field(&args, "cmd")),
                    }
                }
                "function_call_output" if !question.is_empty() && question == field(p, "call_id") => {
                    r.blocked = false;
                    r.state = 2;
                    question.clear()
                }
                "item_completed" => {
                    let i = &p["item"];
                    if i["type"] == "CommandExecution" {
                        say("command", field(i, "command"));
                        if i["status"] == "failed" {
                            say("error", field(i, "aggregated_output"))
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
        if let Some(t) = j["timestamp"].as_str() {
            r.at = t.into()
        }
    }
    if r.blocked {
        r.state = 0;
        r.what = "It asks for a choice or permission in its own window.".into()
    } else if r.state == 3 && r.what.ends_with('?') {
        r.state = 0
    }
    r.log = clean(&log[log.len().saturating_sub(12)..].join("\n"));
}
pub(super) fn list(shell: &dyn Shell, home: &Path) -> Vec<Row> {
    let ps = shell.programs();
    let mut out = vec![];
    let claude = home.join(".claude");
    let mut codex = vec![];
    for (pid, parent, name, start) in &ps {
        let agent = matches!(name.as_str(), "claude.exe" | "codex.exe");
        let shell = |n: &str| matches!(n, "cmd.exe" | "powershell.exe" | "pwsh.exe" | "bash.exe" | "wsl.exe");
        if !agent && (shell(name) || !ps.iter().any(|p| p.0 == *parent && shell(&p.2) && p.3 <= *start)) {
            continue;
        }
        let mut above = *parent;
        let mut child = false;
        for _ in 0..32 {
            let Some((_, pp, n, _)) = ps.iter().find(|p| p.0 == above) else { break };
            if matches!(n.as_str(), "ronin.exe" | "t3 code.exe" | "t3code.exe" | "claude.exe" | "codex.exe") {
                child = true;
                break;
            }
            above = *pp;
        }
        if child {
            continue;
        }
        if !agent {
            out.push(Row {
                id: format!("terminal:{pid}:{start}"),
                title: name.trim_end_matches(".exe").into(),
                project: "a terminal".into(),
                by: "program".into(),
                state: 2,
                what: "running in a terminal".into(),
                ..Default::default()
            });
            continue;
        }
        let by = if name == "claude.exe" { "Claude Code" } else { "Codex" };
        let mut r = Row {
            id: format!("terminal:{pid}:{start}"),
            title: by.into(),
            project: "a terminal".into(),
            by: by.into(),
            state: 2,
            what: "no session file found, so what it does is unknown".into(),
            ..Default::default()
        };
        if name == "claude.exe" {
            let note = files(&claude.join("sessions")).filter(|p| p.extension().is_some_and(|s| s == "json")).map(|p| read(&p)).find(|v| v["pid"] == *pid);
            if let Some(j) = note {
                if j["entrypoint"] == "t3-code" || j["startedAt"].as_i64().is_some_and(|t| *start > t / 1000 + 30) {
                    continue;
                }
                let id = field(&j, "sessionId");
                if valid(id) {
                    if let Some(f) = files(&claude.join("projects")).map(|p| p.join(format!("{id}.jsonl"))).find(|p| p.is_file() && !p.is_symlink()) {
                        session(&mut r, &tail(&f));
                    }
                }
                if let Some(cwd) = j["cwd"].as_str() {
                    r.project = cwd.into()
                }
                if field(&j, "status").contains("wait") {
                    r.blocked = true;
                    r.state = 0;
                    r.what = "It waits for an answer in its own window.".into()
                }
            }
        } else {
            codex.push((*pid, out.len()))
        }
        out.push(r);
    }
    if !codex.is_empty() {
        let base = home.join(".codex/sessions");
        let mut logs = vec![];
        for ago in 0..8 {
            let (y, m, d) = crate::plan::date((crate::pc::unix() + crate::pc::zone(crate::pc::unix())) / 86400 - ago);
            logs.extend(files(&base.join(format!("{y}/{m:02}/{d:02}"))).filter(|p| p.extension().is_some_and(|x| x == "jsonl")));
        }
        logs.sort_by_cached_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
        for p in logs.iter().take(40) {
            let owners = shell.readers(p);
            if let Some(n) = codex.iter().position(|x| owners.contains(&x.0)) {
                let (_, i) = codex.remove(n);
                let lines = tail(p);
                if let Some(cwd) = lines.iter().find(|j| j["type"] == "session_meta").and_then(|j| j["payload"]["cwd"].as_str()) {
                    out[i].project = cwd.into()
                }
                session(&mut out[i], &lines);
                if codex.is_empty() {
                    break;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_the_user_answers_a_menu() {
        let mut row = Row { by: "Claude Code".into(), ..Default::default() };
        session(
            &mut row,
            &[json!({"type":"user","message":{"content":"Build it"}}), json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"AskUserQuestion"}]}})],
        );
        assert_eq!(row.title, "Build it");
        assert!(row.check().is_err());
        let mut row = Row { by: "Codex".into(), ..Default::default() };
        session(
            &mut row,
            &[
                json!({"type":"event_msg","payload":{"type":"user_message","message":"Run tests"}}),
                json!({"type":"event_msg","payload":{"type":"error","message":"Failed. token=placeholder"}}),
            ],
        );
        assert_eq!(row.state, 1);
        assert!(row.log.contains("Failed") && !row.log.contains("placeholder"));
    }
}
