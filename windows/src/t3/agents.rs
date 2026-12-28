use super::*;
mod local;

#[derive(Default, Debug)]
struct Row {
    by: String,
    log: String,
    id: String,
    title: String,
    project: String,
    at: String,
    state: usize,
    what: String,
    // A helper's question belongs under its parent, but only the helper gets the answer.
    target: String,
    request: String,
    blocked: bool,
    away: bool,
}
impl Row {
    fn line(&self) -> String {
        format!("{} ({}, {}), {}: {}", self.title, self.project, self.by, first(&self.at, 16), first(&self.what, 400))
    }
    fn fits(&self, k: &str) -> bool {
        [&self.title, &self.project, &self.by].iter().any(|s| s.to_lowercase().contains(k))
    }
    fn check(&self) -> Res<()> {
        if self.blocked && self.by != "T3 Code" {
            return Err("It shows a question with choices in its own window. Only the user can answer it there. Nothing was sent.".into());
        }
        if self.blocked {
            return Err(format!("{} Only the user gives that, in T3 Code itself. Nothing was sent.", self.what));
        }
        Ok(())
    }
    fn same(&self, now: &Self) -> Res<()> {
        now.check()?;
        if self.state == 0 && now.state != 0
            || self.state != 0 && now.state == 0
            || self.id != now.id
            || self.project != now.project
            || self.target != now.target
            || self.request != now.request
            || self.state == 0 && self.what != now.what
        {
            return Err("It asks something else by now, so nothing was sent. Read it again.".into());
        }
        Ok(())
    }
}
fn projects(d: &Db) -> Option<Vec<Vec<String>>> {
    d.rows("select p.project_id,p.title,p.workspace_root from projection_projects p left join orchestration_v2_projection_threads t on t.project_id=p.project_id where p.deleted_at is null and p.archived_at is null group by p.project_id order by coalesce(max(t.updated_at),p.updated_at) desc",&[])
}
/// Older databases may still support thread list and show. Without a reliable check for pending approvals, never send a reply.
fn fallback(d: &Db, stop: &Stop) -> Vec<Row> {
    let mut out = vec![];
    for p in projects(d).unwrap_or_default().into_iter().take(12) {
        if !valid(&p[0]) {
            continue;
        }
        let Ok(v) = run(&["thread", "list", "--project", &p[0], "--json"], None, stop) else { break };
        for t in v.as_array().into_iter().flatten() {
            let id = field(t, "threadId");
            if !valid(id) || t["parentThreadId"].is_string() {
                continue;
            }
            let state = if t["waitingForInput"] == true {
                0
            } else {
                match field(t, "status") {
                    "failed" => 1,
                    "running" => 2,
                    _ => 3,
                }
            };
            out.push(Row {
                by: "T3 Code".into(),
                id: id.into(),
                project: p[1].clone(),
                title: field(t, "title").into(),
                state,
                at: field(t, "updatedAt").into(),
                away: t["settled"] == true,
                blocked: true,
                what: "I cannot check what it asks in this version of T3 Code.".into(),
                ..Default::default()
            });
        }
    }
    out
}
fn rows(d: &Db) -> Option<Vec<Row>> {
    let threads=d.rows("select t.thread_id,t.title,p.title,t.updated_at,json_extract(t.payload_json,'$.lineage.parentThreadId'),json_extract(t.payload_json,'$.settledOverride')='settled' or json_extract(t.payload_json,'$.snoozedUntil')>strftime('%Y-%m-%dT%H:%M:%SZ','now') from orchestration_v2_projection_threads t join projection_projects p on p.project_id=t.project_id where t.deleted_at is null and t.archived_at is null and p.deleted_at is null order by t.updated_at desc",&[])?;
    let mut all = vec![];
    let mut roots = std::collections::HashMap::new();
    for t in &threads {
        if !t[4].is_empty() {
            continue;
        }
        roots.insert(&t[0], all.len());
        all.push(Row {
            by: "T3 Code".into(),
            id: t[0].clone(),
            title: flat(&t[1]),
            project: flat(&t[2]),
            at: t[3].clone(),
            state: 3,
            target: t[0].clone(),
            away: t[5] == "1",
            ..Default::default()
        });
    }
    for _ in 0..20 {
        let n = roots.len();
        for t in &threads {
            if let Some(&i) = roots.get(&t[4]) {
                roots.insert(&t[0], i);
            }
        }
        if n == roots.len() {
            break;
        }
    }
    let runs=d.rows("select r.thread_id,r.status from orchestration_v2_projection_runs r join (select thread_id,max(ordinal) n from orchestration_v2_projection_runs where status!='rolled_back' group by thread_id) x on r.thread_id=x.thread_id and r.ordinal=x.n",&[])?;
    for run in runs {
        let Some(&i) = roots.get(&run[0]) else { continue };
        let r = &mut all[i];
        if matches!(run[1].as_str(), "queued" | "starting" | "running" | "waiting") {
            r.state = 2;
            r.what = if r.id == run[0] { "working now" } else { "its helpers are still at work" }.into();
        } else if r.id == run[0] && r.state != 2 && run[1] == "failed" {
            r.state = 1;
            r.what = "failed".into()
        }
    }
    // A quiet thread can still be waiting for its helpers. Count native helpers too.
    let mut crew = std::collections::HashMap::new();
    for a in d
        .rows("select thread_id,count(*) from orchestration_v2_projection_subagents where origin='provider_native' and status='running' group by thread_id", &[])
        .unwrap_or_default()
    {
        if let Some(&i) = roots.get(&a[0]) {
            crew.insert(i, a[1].clone());
        }
    }
    for (i, r) in all.iter_mut().enumerate().filter(|(_, r)| r.state == 2) {
        if let Some(n) = crew.get(&i) {
            r.what = format!("working now, {n} helpers at work");
            continue;
        }
        if r.what != "working now" {
            continue;
        }
        if let Some(last) = d
            .rows(
                "select (julianday('now')-julianday(updated_at))*1440>45 from orchestration_v2_projection_turn_items where thread_id=? order by ordinal desc limit 1",
                &[&r.id],
            )
            .and_then(|v| v.into_iter().next())
        {
            if last[0] == "1" {
                r.state = 1;
                r.what = "no sign of life for over 45 minutes, may be stuck".into()
            }
        }
    }
    for a in d.rows("select thread_id,runtime_request_id,kind,created_at from orchestration_v2_projection_runtime_requests where status='pending' order by created_at", &[])? {
        let Some(&i) = roots.get(&a[0]) else { continue };
        let r = &mut all[i];
        if r.blocked || r.state == 0 && a[2] == "user_input" {
            continue;
        }
        r.state = 0;
        r.blocked = a[2] != "user_input";
        r.at = a[3].clone();
        r.target = a[0].clone();
        r.request = a[1].clone();
        let item=d.rows("select payload_json from orchestration_v2_projection_turn_items where thread_id=? and type in ('user_input_request','approval_request') and json_extract(payload_json,'$.requestId')=? order by ordinal desc limit 1",&[&a[0],&a[1]])?;
        let j: Value = item.first().and_then(|x| serde_json::from_str(&x[0]).ok()).unwrap_or_default();
        r.what = if r.blocked {
            format!("It asks for a permission: {} {}", a[2], field(&j, "prompt"))
        } else {
            let q = j["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| {
                    let options = v["options"].as_array().into_iter().flatten().take(5).map(|o| o.as_str().unwrap_or(field(o, "label"))).collect::<Vec<_>>().join(" / ");
                    format!("{} {options}", v["question"].as_str().unwrap_or(field(v, "title")))
                })
                .collect::<Vec<_>>()
                .join(" And: ");
            if q.is_empty() {
                "it asks a question".into()
            } else {
                q
            }
        };
        if r.id != r.target {
            r.what = format!("a helper asks: {}", r.what)
        }
    }
    for a in d.rows(
        "select thread_id from orchestration_v2_projection_turn_items where type in ('secret_request','link_request') and status in ('running','pending','waiting')",
        &[],
    )? {
        if let Some(&i) = roots.get(&a[0]) {
            let r = &mut all[i];
            r.state = 0;
            r.blocked = true;
            r.what = "It asks for something only the user may give.".into();
        }
    }
    all.sort_by(|a, b| a.state.cmp(&b.state).then_with(|| if a.state == 0 { a.at.cmp(&b.at) } else { b.at.cmp(&a.at) }));
    Some(all)
}
fn story(d: &Db, id: &str) -> String {
    let items=d.rows("select type,status,substr(payload_json,1,3000000) from orchestration_v2_projection_turn_items where thread_id=? and type in ('user_message','assistant_message','error','command_execution','dynamic_tool','file_change') order by ordinal desc limit 40",&[id]).unwrap_or_default();
    let mut out = vec![];
    for x in items {
        let Ok(j) = serde_json::from_str::<Value>(&x[2]) else { continue };
        let text = ["text", "command", "title", "toolName", "path", "failure"].iter().map(|k| field(&j, k)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        let output = if x[1] == "failed" { field(&j, "output") } else { "" };
        out.push(format!("{} ({}): {} {}", x[0], x[1], first(&clean(&text), 1800), crate::text::last(&clean(output), 800)));
        if out.iter().map(String::len).sum::<usize>() > 8000 {
            break;
        }
    }
    out.reverse();
    out.join("\n")
}
fn notes() -> PathBuf {
    #[cfg(test)]
    if let Some(p) = home() {
        return p;
    }
    config::dir()
}
fn jobs() -> Vec<String> {
    serde_json::from_value(read(&notes().join("t3-jobs.json"))).unwrap_or_default()
}
fn remember(id: &str) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = LOCK.lock().unwrap();
    let mut list = jobs();
    list.retain(|x| x != id);
    list.insert(0, id.into());
    list.truncate(10);
    let _ = fs::write(notes().join("t3-jobs.json"), serde_json::to_vec(&list).unwrap());
}
fn find(id: &str) -> Res<Row> {
    database().and_then(|d| rows(&d)).and_then(|l| l.into_iter().find(|r| r.id == id)).ok_or("That thread is gone from T3 Code. Nothing was sent.".into())
}
fn send(h: &Hands, r: &Row, text: &str) -> Res<()> {
    r.same(&find(&r.id)?)?;
    if !valid(&r.target) {
        return Err("Invalid thread.".into());
    }
    run(&["thread", "send", "--json", &r.target, "-"], Some(text), &h.stop)?;
    remember(&r.id);
    Ok(())
}
fn week(d: &Db) -> Res<String> {
    let l=d.rows("select coalesce(p.title,'No project'),count(*),count(distinct t.thread_id),max(r.requested_at) from orchestration_v2_projection_runs r join orchestration_v2_projection_threads t on t.thread_id=r.thread_id left join projection_projects p on p.project_id=t.project_id where r.requested_at>=strftime('%Y-%m-%dT%H:%M:%SZ','now','-7 days') and t.deleted_at is null and json_extract(t.payload_json,'$.lineage.parentThreadId') is null group by t.project_id order by 2 desc limit 15",&[]).ok_or("This version of T3 Code keeps its list in another way, so I can't count the work.")?;
    if l.is_empty() {
        return Ok("No work in T3 Code in the last seven days.".into());
    }
    Ok(format!(
        "Work in T3 Code in the last seven days, the most first. This is the whole count, so answer from it:\n{}",
        l.iter()
            .map(|r| format!("{}: {} requests in {} thread{}, the last on {}", r[0], r[1], r[2], if r[2] == "1" { "" } else { "s" }, first(&r[3], 10)))
            .collect::<Vec<_>>()
            .join("\n")
    ))
}
fn plain(text: &str) -> String {
    swap(&text.replace("\r\n", "\n"), r"[^\P{Cc}\n\t]|[^\P{Cf}\x{200d}]", "").trim().to_string()
}
pub(super) fn use_tool(h: &mut Hands, a: &Args) -> Res<String> {
    let action = a.text("action").to_lowercase();
    if action == "worked" {
        return Ok(crate::work::done(h, a));
    }
    let db = database();
    if action == "week" {
        return week(db.as_ref().ok_or("I could not read the list of work from T3 Code.")?);
    }
    let found = db.as_ref().and_then(rows);
    let missing = found.is_none() && here();
    let mut all = found.unwrap_or_else(|| db.as_ref().map_or_else(Vec::new, |d| fallback(d, &h.stop)));
    if !cfg!(test) && cfg!(windows) && !config::testing() {
        all.extend(local::list(h.shell.as_ref(), &paths::home()))
    }
    if all.is_empty() && missing {
        return Err("I could not read the agents in this version of T3 Code.".into());
    }
    let details = |r: &Row| {
        if r.by != "T3 Code" {
            return r.log.clone();
        }
        let text = db.as_ref().map_or_else(String::new, |d| story(d, &r.id));
        if !text.is_empty() || !valid(&r.id) {
            return text;
        }
        let Ok(j) = run(&["thread", "show", "--json", "--messages", "8", &r.id], None, &h.stop) else { return text };
        j["messages"].as_array().into_iter().flatten().map(|m| format!("{}: {}", field(m, "role"), field(m, "text"))).collect::<Vec<_>>().join("\n")
    };
    let k = swap(&a.text("which").to_lowercase(), r"^(?:number|no\.?|#)\s*|\.$", "").trim().to_owned();
    if action == "list" || action.is_empty() {
        h.agents.clear();
        let mut out = vec![];
        if missing {
            out.push("I could only read part of the list in this version of T3 Code.".into())
        }
        let now = crate::pc::unix();
        let note = notes().join("agents-asked.json");
        let before = read(&note);
        let last = before[1].as_i64().unwrap_or(now - 86400);
        let since = if now.saturating_sub(last) < 300 { before[0].as_i64().unwrap_or(last) } else { last };
        if k.is_empty() {
            let _ = fs::write(note, format!("[{since},{now}]"));
            let (y, m, d) = crate::plan::date(since.clamp(0, now) / 86400);
            let cutoff = format!("{y}-{m:02}-{d:02}T{:02}:{:02}:{:02}", since / 3600 % 24, since / 60 % 60, since % 60);
            let count = all.len();
            all.retain(|r| r.state != 3 || r.at.is_empty() || r.at >= cutoff);
            if count > all.len() {
                out.push(format!("{} finished before that. Give a project or name to see one.", count - all.len()))
            }
        }
        for (state, (title, limit)) in [("Waiting for the user", 12), ("Failed or stuck", 8), ("Running", 14), ("Finished", 8)].into_iter().enumerate() {
            let l: Vec<_> = all.iter().filter(|r| r.state == state && if k.is_empty() { !r.away || state < 3 } else { r.fits(&k) }).collect();
            if l.is_empty() {
                continue;
            }
            out.push(format!("{title} ({})", l.len()));
            for r in l.into_iter().take(limit) {
                h.agents.push(r.id.clone());
                let mut line = r.line();
                if state != 0 && r.by == "T3 Code" {
                    if let Some(x)=db.as_ref().and_then(|d|d.rows("select json_extract(payload_json,'$.text') from orchestration_v2_projection_turn_items where thread_id=? and type='assistant_message' order by ordinal desc limit 1",&[&r.id])).and_then(|v|v.into_iter().next()){line+=&format!(" {}",first(&flat(&clean(&x[0])),160))}
                }
                out.push(format!("{}. {line}", h.agents.len()));
            }
        }
        return Ok(if out.is_empty() { "Nothing is running or waiting.".into() } else { out.join("\n") });
    }
    if action == "read" && k.is_empty() {
        let out = jobs().iter().filter_map(|id| all.iter().find(|r| r.id == *id)).take(3).map(|r| format!("{}\n{}", r.line(), details(r))).collect::<Vec<_>>();
        return Ok(if out.is_empty() { "I haven't handed over any jobs I can still find.".into() } else { out.join("\n") });
    }
    if k.is_empty() {
        return Err("Say which one, by its number in the list or its name.".into());
    }
    let r = if let Ok(n) = k.parse::<usize>() {
        let id = h.agents.get(n.wrapping_sub(1)).ok_or("Call list first: numbers are those of the last list.")?;
        all.iter().find(|r| &r.id == id)
    } else {
        all.iter().filter(|r| r.fits(&k)).min_by_key(|r| (r.title.to_lowercase() != k, !r.title.to_lowercase().contains(&k)))
    };
    let r = r.ok_or("That one has ended, so nobody would read it.")?;
    if action == "read" {
        return Ok(format!("{}\n{}", r.line(), details(r)));
    }
    if action != "reply" {
        return Err("The action is list, week, worked, read or reply.".into());
    }
    let text = plain(&a.body("text"));
    if text.is_empty() {
        return Err("There is no text to send.".into());
    }
    r.check()?;
    if r.by != "T3 Code" {
        if !h.front.confirm(
            "Copy this, so you can paste it?",
            &format!("There is no safe way to type into that window for you.\nTo: {}\n{}, {}\n\n{text}", clean(&r.title), clean(&r.project), r.by),
            true,
        ) || h.stop.load(SeqCst)
        {
            return Err(NO.into());
        }
        h.shell.set_clipboard(&text)?;
        return Ok(
            "Nothing was sent: it runs in a plain terminal window, where there is no safe way to type for the user. The text is on the clipboard, so they can paste it there."
                .into(),
        );
    }
    if !h.front.confirm("Send this to the agent?", &format!("To: {}\n{}, T3 Code\n{}\n\n{text}", clean(&r.title), clean(&r.project), clean(&r.what)), true) {
        return Err(NO.into());
    }
    send(h, r, &text)?;
    Ok(format!("Sent to \"{}\".", r.title))
}

pub(super) fn hand(h: &Hands, a: &Args) -> Res<String> {
    let task = a.body("task");
    if task.trim().is_empty() {
        return Err("There is no text to send.".into());
    }
    h.front.step("Looking at your T3 projects");
    let mut ps = database().and_then(|d| projects(&d)).filter(|l| !l.is_empty()).ok_or("I could not read the project list from T3 Code.")?;
    let guess = a.text("project").rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
    ps.sort_by_key(|p| !p[1..].iter().any(|s| s.to_lowercase().contains(&guess)));
    let choose = |title: &str, detail: &str, options: Vec<(String, String)>| h.front.choose(title, detail, &options).filter(|&n| n < options.len()).ok_or(NO);
    let p = &ps[choose("Which project?", "", ps.iter().map(|p| (clean(&p[1]), clean(&p[2]))).collect())?];
    if !valid(&p[0]) {
        return Err("Invalid project.".into());
    }
    let list = run(&["thread", "list", "--project", &p[0], "--json"], None, &h.stop)?;
    let mut ts: Vec<_> =
        list.as_array().ok_or("T3 Code didn't return its threads.")?.iter().filter(|t| !t["parentThreadId"].is_string() && t["threadId"].is_string()).collect();
    ts.sort_by_key(|t| (t["settled"] == true, std::cmp::Reverse(field(t, "updatedAt"))));
    let n = ts.iter().take_while(|t| t["settled"] != true).count();
    ts.truncate(n + 6);
    let all = workers();
    if all.is_empty() {
        return Err("No program is signed in in T3 Code. Tell the user to set one up there first.".into());
    }
    let who = a.text("who").to_lowercase();
    let mut fit: Vec<_> = all.iter().filter(|w| w.name.to_lowercase() == who || w.id.to_lowercase() == who).collect();
    if fit.is_empty() {
        fit = all.iter().filter(|w| w.name.to_lowercase().contains(&who) || who.contains(&w.name.to_lowercase())).collect()
    }
    if fit.is_empty() {
        return Err(format!("{who} is not signed in in T3 Code. There are: {}. Ask the user.", all.iter().map(|w| w.name.as_str()).collect::<Vec<_>>().join(", ")));
    }
    let mut w = *fit.iter().find(|w| w.id == h.config.coder).unwrap_or(&fit[0]);
    let mut options = vec![("New thread".into(), format!("{} · {}", w.name, model(w, &h.config).1))];
    options.extend(ts.iter().map(|t| {
        (
            clean(field(t, "title")),
            format!(
                "{} · {} · {}",
                if t["waitingForInput"] == true {
                    "waiting for your answer"
                } else if t["settled"] == true {
                    "settled"
                } else {
                    field(t, "status")
                },
                field(t, "providerInstanceId"),
                field(t, "updatedAt")
            ),
        )
    }));
    let idx = choose(&format!("Which thread in {}?", clean(&p[1])), &format!("The task: {}", first(&task, 400)), options)?;
    let old = if idx == 0 {
        None
    } else {
        let t = ts[idx - 1];
        let r = find(field(t, "threadId"))?;
        if r.project != flat(&p[1]) || t["waitingForInput"] == true && r.state != 0 {
            return Err("The thread changed. Nothing was sent. Read it again.".into());
        }
        Some(r)
    };
    let how = if let Some(r) = &old {
        r.check()?;
        format!(
            "Thread: {}\nDone by: {}\n{}",
            clean(&r.title),
            field(ts[idx - 1], "providerInstanceId"),
            if r.state == 0 {
                format!("This thread is waiting for an answer, so your text becomes that answer to: {}", clean(&r.what))
            } else if r.state == 2 {
                "It is busy, so this runs next.".into()
            } else {
                String::new()
            }
        )
    } else {
        if fit.len() > 1 && (!who.is_empty() || matches!(h.config.strong, config::Strong::Ask)) {
            w = fit[choose("Who does it?", "", fit.iter().map(|w| (w.name.clone(), model(w, &h.config).1)).collect())?];
        }
        format!("New thread\nDone by: {}, {}", w.name, model(w, &h.config).1)
    };
    if !h.front.confirm("Send this to T3 Code?", &format!("Project: {}\n{how}\n\n{task}", clean(&p[1])), true) || h.stop.load(SeqCst) {
        return Err(NO.into());
    }
    h.front.step("Sending it to T3 Code");
    let to = if let Some(r) = old {
        send(h, &r, &task)?;
        format!("the thread \"{}\"", r.title)
    } else {
        let m = model(w, &h.config).0;
        if !m.split('/').all(valid) {
            return Err("Choose another model in T3 Code.".into());
        }
        let done = run(&["thread", "start", "--provider", &w.id, "--model", &m, "--json", &p[0], "-"], Some(&task), &h.stop)?;
        if let Some(id) = done["threadId"].as_str() {
            remember(id)
        }
        "a new thread".into()
    };
    Ok(format!("Sent to {to} in {}. The work has only started. agents shows how it is going, when the user asks.", p[1]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers_questions_and_completed_work() {
        assert_eq!(plain("a\x1b\u{202e}b\r\nc"), "ab\nc");
        let d = Db::memory();
        for sql in [
            "create table projection_projects(project_id,title,workspace_root,deleted_at)",
            "create table orchestration_v2_projection_threads(thread_id,project_id,title,payload_json,updated_at,deleted_at,archived_at)",
            "create table orchestration_v2_projection_runs(run_id,thread_id,status,ordinal,requested_at)",
            "create table orchestration_v2_projection_turn_items(thread_id,run_id,type,status,ordinal,payload_json)",
            "create table orchestration_v2_projection_runtime_requests(thread_id,runtime_request_id,kind,created_at,status)",
            "insert into projection_projects values('p','Project','/project',null)",
            "insert into orchestration_v2_projection_threads values('a','p','First','{}','',null,null),('b','p','Helper','{\"lineage\":{\"parentThreadId\":\"a\"}}','',null,null)",
            "insert into orchestration_v2_projection_runs values('r','a','completed',1,'2026-01-01T12:00:00Z'),('s','b','running',2,'2026-01-01T12:00:00Z')",
            "insert into orchestration_v2_projection_turn_items values('a','r','assistant_message','completed',1,'{\"text\":\"Completed. token=placeholder\"}')",
            "insert into orchestration_v2_projection_runtime_requests values('b','q','user_input','','pending')",
            "insert into orchestration_v2_projection_turn_items values('b','s','user_input_request','waiting',2,'{\"requestId\":\"q\",\"questions\":[{\"question\":\"Which one?\"}]}')",
        ]{d.rows(sql,&[]).unwrap();}
        let all = rows(&d).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].target, "b");
        assert!(all[0].what.contains("Which one?"));
        let (work, _) = recent(&d, 0).unwrap();
        assert!(work.contains("Completed.") && !work.contains("placeholder") && !work.contains("Helper"), "{work}");
        d.rows("update orchestration_v2_projection_runtime_requests set kind='approval'", &[]).unwrap();
        assert!(all[0].same(&rows(&d).unwrap()[0]).is_err());
        d.rows("delete from orchestration_v2_projection_runtime_requests", &[]).unwrap();
        d.rows("insert into orchestration_v2_projection_turn_items values('b','s','secret_request','running',3,'{}')", &[]).unwrap();
        assert!(rows(&d).unwrap()[0].check().is_err());
    }
    #[cfg(unix)]
    #[test]
    fn only_stdin_carries_the_task() {
        let text = "--flag\nsecond line & more";
        let result = launch(Path::new("/bin/cat"), &["-"], Some("\"--flag\""), &Stop::default()).unwrap();
        assert_eq!(result, "--flag");
        assert!(launch(Path::new("/bin/cat"), &[text], None, &Stop::default()).is_err());
    }
}

#[cfg(all(test, unix))]
#[test]
fn handing_over_needs_the_whole_task_and_a_yes() {
    use crate::{fake::TestShell, tools::Front};
    use std::{os::unix::fs::PermissionsExt, sync::Arc};
    struct Panel(bool);
    impl Front for Panel {
        fn step(&self, _: &str) {}
        fn words(&self, _: &str) {}
        fn command(&self, _: &str) -> bool {
            panic!()
        }
        fn choose(&self, _: &str, _: &str, options: &[(String, String)]) -> Option<usize> {
            assert!(!options.is_empty());
            Some(0)
        }
        fn confirm(&self, title: &str, detail: &str, serious: bool) -> bool {
            assert!(serious && title.contains("T3 Code") && detail.ends_with("--literal\nsecond line"));
            self.0
        }
    }
    let root = std::env::temp_dir().join(format!("pretend-t3-{}-{}", std::process::id(), crate::pc::unix()));
    fs::create_dir_all(root.join("userdata")).unwrap();
    fs::create_dir(root.join("bin")).unwrap();
    let db = Db::connect(root.join("userdata/statev2.sqlite").to_str().unwrap(), 6).unwrap();
    for sql in [
        "create table projection_projects(project_id,title,workspace_root,updated_at,deleted_at,archived_at)",
        "create table orchestration_v2_projection_threads(project_id,updated_at)",
        "insert into projection_projects values('p','Project','/test','',null,null)",
    ] {
        db.rows(sql, &[]).unwrap();
    }
    drop(db);
    fs::write(root.join("userdata/settings.json"), r#"{"providerInstances":{"claudeAgent":{"driver":"claudeAgent"}}}"#).unwrap();
    let cli = root.join("bin/t3.cmd");
    fs::write(
        &cli,
        r#"#!/bin/sh
case "$2" in
list) echo '[]';;
start) cat > "$0.sent"; echo '{"threadId":"a"}';;
*) exit 1;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
    PRETEND.with(|p| *p.borrow_mut() = Some(root.clone()));
    let sent = root.join("bin/t3.cmd.sent");
    let task = Args(serde_json::json!({"task":"--literal\nsecond line"}));
    for yes in [false, true] {
        let h = Hands::new(Stop::default(), Arc::new(TestShell::default()), Arc::new(Panel(yes)), Default::default(), Arc::new(|_| panic!()));
        let result = hand(&h, &task);
        assert_eq!(result.is_ok(), yes, "{result:?}");
        assert_eq!(sent.exists(), yes);
    }
    assert_eq!(fs::read_to_string(sent).unwrap(), task.body("task"));
    assert_eq!(jobs(), ["a"]);
    PRETEND.with(|p| *p.borrow_mut() = None);
    fs::remove_dir_all(root).unwrap();
}
