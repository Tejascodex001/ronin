//! The last look before he says "done": was everything you asked for really done, and does something he saw prove it?
//! Only for jobs that changed something or took several steps, so a quick question stays quick.
use crate::text::{first, groups, has, letters, swap, Args};
use crate::{guard, outside, tools};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Did {
    pub name: String,
    pub args: Value,
    pub result: String,
}
impl Did {
    fn is(&self, l: &[&str]) -> bool {
        l.contains(&self.name.as_str())
    }
    /// The app itself says that nothing came of it.
    fn refused(&self) -> bool {
        // A command may well print "Nothing to do" when all is well.
        if self.name == "run_command" && self.result.starts_with("Nothing ") {
            return self.result.starts_with("Nothing was done: ");
        }
        ["Nothing ", tools::FAILED, "Not scrolled", "The arguments were not", tools::NO, outside::NO, tools::SETTINGS, tools::LOCKED].iter().any(|p| self.result.starts_with(p))
    }
}
/// Tools that change something, or work something out.
const ACTS: [&str; 28] = ["edit_video", "terminal_command", "blender", "test_app", "add_event", "change_event", "add_reminder", "local_server", "test_page", "test_site", "write_sheet", "write_document", "write_slides", "notes_done", "run_command", "write_file", "edit_file", "move_file", "trash_file", "make_folder", "click", "type_text", "press_key", "do_steps", "drag", "draft_email", "take_note", "set_clipboard"];
/// Tools that only look. Anything else may have made the change he speaks of.
const LOOKS: [&str; 25] = ["test_app", "connections", "calendar_events", "find_contact", "recent_work", "gather", "start_research", "point_out", "test_page", "test_site", "read_document", "find_duplicates", "notes_todo", "read_file", "search_files", "list_folder", "find_files", "web_search", "read_page", "browser_page", "look_at_screen", "open_apps", "read_clipboard", "pc_status", "scroll"];

pub fn acted(d: &Did) -> bool {
    d.is(&ACTS) || d.name == "use_connection" && crate::links::acts(d.args["tool"].as_str().unwrap_or(""))
}
/// It made or changed something itself. A command counts as looking: it is what he proves things with.
pub fn changed(d: &Did) -> bool {
    acted(d) && !d.is(&["run_command", "test_app", "test_page", "test_site"])
}
/// Worth a look: it did something, and either took a few steps or was asked for several things.
pub fn due(did: &[Did], asked: &str) -> bool {
    let n = did.iter().filter(|d| acted(d)).count();
    n >= 3 || n >= 1 && (letters(asked) > 160 || did.len() >= 4 || !open(did).is_empty()) || did.len() >= 2 && sums(asked)
}
/// Money and sums out of several papers: a wrong amount costs more than one more look.
pub fn sums(asked: &str) -> bool {
    has(asked, r"\b(how much|cheap(er|est)|totals?|altogether|add(ed)? up|sums?|owes?|average|compare|which (one|offer|supplier)|most expensive)\b")
}
/// What the app itself knows went wrong and was not tried again with success.
pub fn open(did: &[Did]) -> Vec<String> {
    let mut bad: Vec<(String, Option<String>)> = vec![];
    for d in did.iter().filter(|d| acted(d)) {
        let head = d.result.lines().next().unwrap_or("");
        let a = Args(d.args.clone());
        let tool = program(&a.text("command"));
        let key = if d.name == "run_command" { format!("run_command {tool}") } else { format!("{}{}", d.name, a.text("path")) };
        // These end with 1 to say "nothing found" or "not the same", which is an answer and no failure.
        if ["grep", "rg", "diff", "cmp", "test", "[", "pgrep", "findstr", "fc", "robocopy"].contains(&tool.as_str()) && has(head, r"^(?:It )?(?:failed|stopped|ended) with[^0-9]*1\b|^Exit code 1\b") {
            continue;
        }
        let failed = head.starts_with("Nothing was done") || head.starts_with(tools::FAILED) || d.name == "do_steps" && has(&d.result, r"(?m)^Step \d+ was not done, and nothing after it|^The window closed after step \d+, so the steps") || has(head, r"^(?:It )?(?:failed|stopped|ended) (?:with|after)|^Exit code [1-9]|^The arguments were not");
        let now = failed.then(|| format!("{}: {}", d.name, first(head, 160)));
        match bad.iter_mut().find(|b| b.0 == key) {
            Some(b) => b.1 = now,
            None => bad.push((key, now)),
        }
    }
    bad.into_iter().filter_map(|b| b.1).collect()
}
/// The program a command line really runs, so that a later `dir` that works does not hide a test that failed.
pub fn program(line: &str) -> String {
    let parts: Vec<&str> = line.split([';', '&', '|', '\n']).map(str::trim).filter(|p| !p.is_empty()).collect();
    let main = parts.iter().find(|p| !has(p, r"^(?:cd|export|set|source|mkdir|echo|set-location|write-output)\b|^\$?[A-Za-z_:]+\s*=\s*\S*$")).or(parts.first()).copied().unwrap_or("");
    let w = main.split_whitespace().find(|w| !w.contains('=')).unwrap_or("").trim_matches(['"', '\'']);
    let n = w.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
    n.strip_suffix(".exe").unwrap_or(&n).to_string()
}
/// Asked in the same talk. Everything before it is already read, so this costs little.
pub fn look(asked: &str, did: &[Did]) -> String {
    let bad = open(did);
    let bad = if bad.is_empty() { String::new() } else { format!("\nThese steps failed, and nothing after them shows that the same thing worked: {}", bad.join("; ")) };
    format!(
        "(The app: the user has not seen that answer yet. First check it against the request, word for word: \"{}\"\n\
        Go through every single thing it asks for or forbids: names, places, formats, numbers, order, what must stay as it was. For each one, is there a tool result AFTER your last change that shows it is right? What you meant to do, or a command that only ran without an error, is no proof. Rules in a file the request points to, such as a README, count as asked, each of them: tests that pass only prove what they test, so try every rule they leave out yourself. Look out for total rows, near-duplicates, odd names, cut-off lists, later text that changes earlier text, and sums: do the parts add up to the whole? When you name the cheapest, the most or the last, hold it against every other number once more.{bad}\n\
        If something is wrong, missing or not proven, call tools now to look and put it right. If everything is proven and that answer is right as it stands, reply with only: OK. If anything in it has to change, write the whole new answer.)",
        first(asked, 2000)
    )
}
/// The last thing he tried to do was refused or failed, in the app's own words.
pub fn undone(did: &[Did]) -> Option<String> {
    let shut = |d: &Did| {
        let r = d.result.as_str();
        match d.name.as_str() {
            "open_app" => !r.contains(" is open"),
            "open_url" | "open_file" => d.refused() || has(r, r"^There is (?:no|nothing at) |^Opening that would "),
            "quit_app" => !r.ends_with(" is closed."),
            "set_timer" => !r.starts_with("The timer runs "),
            "remember" => !r.starts_with("Added to ") && !r.starts_with("That is known "),
            "set_volume" | "media" | "set_brightness" | "open_settings" | "arrange_window" => d.refused(),
            _ => false,
        }
    };
    // Small things that failed, unless the same thing worked later or something bigger was done after it.
    let mut fine: Vec<&str> = vec![];
    for d in did.iter().rev().take_while(|d| !acted(d)) {
        if !shut(d) {
            fine.push(&d.name);
        } else if !fine.contains(&d.name.as_str()) {
            return Some(first(d.result.lines().next().unwrap_or(""), 160).to_string());
        }
    }
    let d = did.iter().rev().find(|d| acted(d))?;
    let file = d.is(&["write_sheet", "write_document", "write_slides", "write_file", "edit_file", "move_file", "trash_file", "make_folder", "take_note", "notes_done"]);
    let there = has(&d.result, r"\b(?:already|the same)\b") && !has(&d.result, r"^There is no |can't be read: ");
    (d.refused() || file && !made(d) && !there || !open(std::slice::from_ref(d)).is_empty()).then(|| first(d.result.lines().next().unwrap_or(""), 160).to_string())
}
/// Said to him when he calls it done all the same.
pub fn untrue(why: &str) -> String {
    format!("(The app: the user has not seen that answer. It says it is done, but your last step did NOT work: \"{why}\" If the user said no, say that you left it. Otherwise do it another way now with a tool, or say plainly that it did not work.)")
}
/// What the user gets when he says it a second time.
pub fn truth(why: &str) -> String {
    format!("That did not work. The last step answered: {why}")
}
/// The user speaks of getting rid of something, and not of leaving it alone.
pub fn bins(asked: &str) -> bool {
    const BIN: &str = r"(?:delet|remov|trash|bin\b|recycle|throw|toss|discard|get(?:ting)? rid|clean|clear|tidy|wip(?:e|ing)|eras|dispos|empty|dedup|duplicat)";
    has(asked, &format!(r"\b{BIN}")) && !has(asked, &format!(r"^\W*(?:how|what|why|when|where|who|which)\b|\b(?:do not|don['’]?t|never|without|not|nothing)\s+(?:\w+\s+){{0,4}}{BIN}"))
}
pub fn made(d: &Did) -> bool {
    if d.is(&LOOKS) || d.refused() {
        return false;
    }
    // The file tools say so when it worked. Any other answer of theirs is a refusal or a failure.
    if d.is(&["write_sheet", "write_document", "write_slides", "write_file", "edit_file", "move_file", "trash_file", "make_folder", "take_note", "notes_done"]) {
        return ["Saved ", "Added to ", "Changed ", "Moved to ", "It's in the Recycle Bin", "Made "].iter().any(|p| d.result.starts_with(p));
    }
    if d.name != "run_command" {
        return true;
    }
    let c = Args(d.args.clone()).body("command");
    if guard::reads(&c) {
        return false;
    }
    // A command that only reads: every program in it does, and nothing goes into a file.
    if swap(&c, r"\d?>\s*(/dev/null|\$null)|2>&1", "").contains('>') || has(&c, r"\bsed\s+-[a-z]*i|\s-(?:delete|exec\w*)\b") {
        return true;
    }
    !c.split([';', '|', '&', '\n']).map(str::trim).filter(|p| !p.is_empty()).all(|p| has(p, r"^(?:cat|grep|rg|ls|dir|type|head|tail|wc|diff|cmp|find|findstr|sed|awk|cd|echo|pwd|stat|file|sort|uniq|cut|tr|less|nl|test|which|where|date|jq|od|xxd|du|tree|git (?:status|diff|log|show)|(?:get|select|sort|measure|test|format|compare|group|resolve)-\w+|where-object|write-output)\b"))
}
/// You want something on this computer to be different afterwards. Something to write or think up can be an answer in words, so that needs a file or folder in it.
pub fn wants(asked: &str) -> bool {
    has(asked, r"\b(?:fix|correct|repair|chang|updat|edit|replac|renam|mov|delet|remov|tidy|clean|sort|install|sav|add)\w*\b") && !has(asked, r"^\W*(?:how|what|why|when|where|who|which|is|are|was|does|did|has|have)\b")
        || has(asked, r"[/~\\][^\s]+[\s\S]*\b(?:writ|creat|mak|build|put)\w*|\b(?:writ|creat|mak|build|put)\w*[\s\S]*[/~\\][^\s]+")
}
/// "Fixed", "I've changed it", "Done": he says that it is different now.
pub fn claims(said: &str) -> bool {
    groups(said, r"(?:^|[.!\n]\s*|\b(?:i|i['’]ve|i have|it['’]?s|is|are|was|were|has been|have been|all|now)\s+(?:now |just |also |been )?)(?:done|fixed|corrected|repaired|changed|updated|edited|replaced|renamed|moved|deleted|removed|tidied|cleaned|sorted|installed|saved|added|written|wrote|created|made|built|put|finished|completed|all set|opened|launched|open)\b").is_some()
        && !has(&swap(said, r"\bno (?:errors?|problems?|issues?)\b", ""), r"\b(?:nothing|not|no|(?:could|ca|did|does|is|was|are|were|has|have|wo)n['’]?t|cannot|unable|failed|already|without)\b")
}
/// "The timer is set", "It's closed": only asked when the last such step failed, as "closed" can also be an answer about a shop.
pub fn says_set(said: &str) -> bool {
    claims(said) || claims(&swap(said, r"\b(?:set|closed|quit|started|running|paused|muted|unmuted|turned|skipped|remembered|noted)\b", "done"))
}
/// They want something in front of their eyes: "show me the comments", "scroll down to the reviews". "Show me how" wants words.
pub fn sees(asked: &str) -> bool {
    has(asked, r"\b(?:show me|let me see|scroll|take me|bring me|bring up|jump to|go to)\b(?! (?:how|what|why|a (?:way|summary|list|plan|draft)|your)\b)") || opens(asked)
}
pub fn opens(asked: &str) -> bool {
    has(asked, r"(?:^|[,.] ?|\b(?:and|then|please|you|to|ronin) )open (?:up )?(?:the|a|an|my|this|that|its) ")
}
/// Anything that puts something into view, or is no mere look.
fn shown(d: &Did) -> bool {
    (!d.is(&LOOKS) || d.name == "scroll" || d.name == "point_out") && !d.refused()
}
/// He looked at the window or page, and only told what is there.
pub fn only(did: &[Did], asked: &str) -> bool {
    did.iter().any(|d| ["browser_page", "look_at_screen"].contains(&&d.name[..]) || d.name == "read_page" && opens(asked)) && !did.iter().any(shown)
}
pub const UNSEEN: &str = "(The app: the user has not seen that answer yet. They want to SEE it, and you only read the page: browser_page also gives what is far below, out of sight, so \"it is there already\" is no proof. If it is on this page or in this window, bring it into view now, with scroll {\"to\":\"words of its heading\"}, and say what is in view. If they asked you to open something and you only read it, open it for them now, a page with open_url. If it was a question for you to answer in words, give the answer again.)";
pub const UNPROVEN: &str = "(The app: the user has not seen that answer yet. It says something was changed, but nothing has been changed since they asked: no file, no window, no setting. If they want a change, make it now with the tools and look at the result. If it isn't needed or can't be done, say that plainly.)";
pub fn fine(s: &str) -> bool {
    has(s.trim(), r#"^["'*(]*ok(?:ay)?["'*).!]*$"#)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_that_only_look_like_it() {
        for s in ["I don't want you to delete it", "There is nothing to delete", "How do I remove the background noise?", "what does trash mean", "never ever try to remove it"] {
            assert!(!bins(s), "{s}");
        }
        for s in ["Not that one, delete the other", "delete a.txt, not b.txt", "please remove the old copies"] {
            assert!(bins(s), "{s}");
        }
        for s in ["All set!", "Completed.", "I've saved the note. There were no errors.", "Notepad is open.", "I opened it."] {
            assert!(claims(s), "{s}");
        }
        for s in ["I could not save it.", "There is no such program.", "It did not open.", "Notepad isn't open.", "I was unable to get it open."] {
            assert!(!claims(s), "{s}");
        }
        assert!(undone(&[did("run_command", json!({"command": "make"}), "Nothing to be done for 'all'.")]).is_none());
        assert!(undone(&[did("edit_file", json!({}), "There is no already.txt.")]).is_some());
        assert!(undone(&[did("open_file", json!({}), "There is nothing at C:/a.txt.")]).is_some());
        let (no, ok) = ("There is no program \"Notepad\".", "Notepad is open and in front.\nx");
        assert!(undone(&[did("open_app", json!({}), no)]).is_some());
        assert!(undone(&[did("open_app", json!({}), no), did("open_app", json!({}), ok)]).is_none());
        // Small things that failed: seen, unless the same thing worked later.
        for (name, bad, good) in [("set_timer", "A timer can run up to 24 hours.", "The timer runs for 5 minutes. It needs Ronin to stay open."), ("quit_app", tools::NO, "Notepad is closed."), ("quit_app", "There is no open window of \"x\".", "x is closed."), ("remember", "Nothing was saved: disk full", "Added to memory.md."), ("remember", tools::NO, "That is known already."), ("set_volume", "That did not work: no device", "The volume is 5%."), ("media", tools::NO, "The key was pressed.")] {
            assert!(undone(&[did(name, json!({}), bad)]).is_some(), "{name}: {bad}");
            assert!(undone(&[did(name, json!({}), good)]).is_none(), "{name}: {good}");
            assert!(undone(&[did(name, json!({}), bad), did(name, json!({}), good)]).is_none(), "{name}");
            assert!(undone(&[did("open_app", json!({}), no), did(name, json!({}), good)]).is_some(), "{name}");
        }
        assert!(undone(&[did("run_command", json!({"command": "x"}), &tools::failed("I don't run that: it wipes a disk".into()))]).is_some());
        for s in ["The timer is set.", "Notepad is closed.", "I've muted it.", "Done."] {
            assert!(says_set(s), "{s}");
        }
        for s in ["I couldn't set the timer.", "It is not closed.", "A timer runs a day at most."] {
            assert!(!says_set(s), "{s}");
        }
        // Opening something does not hide that the file was not saved.
        assert!(undone(&[did("write_file", json!({}), "Nothing was saved: disk full."), did("open_app", json!({}), ok)]).is_some());
    }
    #[test]
    fn a_step_that_failed_is_seen() {
        for e in ["Stopped.", "That window took too long to answer. Look at it before you try again: part of it may have happened.", "This window is gone.", tools::NO] {
            for name in ["click", "type_text", "press_key", "drag", "do_steps", "set_clipboard", "draft_email"] {
                assert!(undone(&[did(name, json!({}), &tools::failed(e.into()))]).is_some(), "{name}: {e}");
            }
        }
        let some = "1. Clicked OK.\nStep 2 was not done, and nothing after it: Stopped.";
        assert!(undone(&[did("do_steps", json!({}), some)]).is_some());
        assert!(undone(&[did("do_steps", json!({}), "1. Clicked.\nThe window closed after step 1, so the steps after it were not done. Look at the screen first.")]).is_some());
        // A page that says the same is no failure, and a later try that worked ends it.
        assert!(undone(&[did("click", json!({}), "Clicked Next.\nStep 2 was not done, and nothing after it: x")]).is_none());
        assert!(undone(&[did("do_steps", json!({}), some), did("do_steps", json!({}), "1. Clicked OK.")]).is_none());
    }
    use serde_json::json;
    fn did(name: &str, args: Value, result: &str) -> Did {
        Did { name: name.into(), args, result: result.into() }
    }
    #[test]
    fn knows_what_was_done() {
        let ran = |c: &str| did("run_command", json!({"command": c}), "ok");
        assert!(!made(&ran("cat a.txt | grep b")) && !made(&ran("Get-ChildItem | Sort-Object Length")) && made(&ran("echo hi > a.txt")) && made(&ran("npm install")));
        assert!(made(&did("write_file", json!({}), "Saved ~/a.txt")) && !made(&did("write_file", json!({}), "It is there already")));
        assert_eq!(program("cd x; & \"C:\\bin\\Python.exe\" a.py"), "python");
        // A failure is over only when the same program works later.
        let bad = did("run_command", json!({"command": "npm test"}), "Exit code 1\nboom");
        assert_eq!(open(&[bad.clone(), ran("dir")]).len(), 1);
        assert!(open(&[bad, ran("npm test")]).is_empty());
        assert!(open(&[did("run_command", json!({"command": "findstr x a.txt"}), "Exit code 1")]).is_empty());
    }
    #[test]
    fn knows_when_it_did_not_work() {
        let no = did("write_file", json!({"path": "C:/Users/Ronin/a.txt"}), tools::SETTINGS);
        let yes = did("write_file", json!({"path": "~/a.txt"}), "Saved ~/a.txt");
        assert!(undone(&[no.clone()]).is_some() && undone(&[no.clone(), yes.clone()]).is_none() && undone(&[yes.clone(), no.clone()]).is_some());
        assert!(undone(&[no, did("read_file", json!({}), "text")]).is_some() && undone(&[]).is_none());
        assert!(undone(&[did("write_file", json!({}), "It is there already")]).is_none());
        assert!(undone(&[did("run_command", json!({"command": "npm test"}), "Exit code 1\nboom")]).is_some());
        assert!(undone(&[did("trash_file", json!({}), tools::NO)]).is_some());
        assert!(claims("I've saved the note \"Shopping with milk and eggs\" to your file system.") && claims("I've written a note titled \"shopping\"."));
    }
    #[test]
    fn knows_who_wants_it_gone() {
        assert!(["delete old.txt", "put a.txt in the bin", "Tidy up my Downloads", "throw it away", "Please get rid of the copies"].iter().all(|s| bins(s)));
        assert!(!["summarise a.txt", "sort my photos, but don't delete anything", "never remove a file", "put it together without deleting any of them", "open the binder"].iter().any(|s| bins(s)));
    }
    #[test]
    fn knows_a_claim() {
        assert!(claims("Fixed the typo.") && claims("I've moved it.") && !claims("There is no typo in it, so I left it as it is.") && !claims("I've fixed nothing."));
        assert!(wants("Fix the typo in ~/a.txt") && !wants("Why was the bridge moved?") && !wants("Write a short poem about rain"));
        assert!(fine("OK.") && fine("**OK**") && !fine("OK, but one thing"));
        assert!(sees("open the article") && !sees("show me how to do it"));
    }
    #[test]
    fn due_redirect_and_scroll() {
        let ok_cmd = did("run_command", json!({"command": "npm test"}), "ok");
        let bad_cmd = did("run_command", json!({"command": "npm test"}), "Exit code 1\nboom");
        assert!(!due(&[ok_cmd.clone()], &"a".repeat(160)));
        assert!(due(&[ok_cmd], &"a".repeat(161)));
        assert!(due(&[bad_cmd], "hi"));
        assert!(!made(&did("run_command", json!({"command": "grep foo a.txt > /dev/null"}), "ok")));
        let look = did("look_at_screen", json!({}), "App: X");
        let scroll = did("scroll", json!({}), "Scrolled.");
        assert!(only(&[look.clone()], "scroll down"));
        assert!(!only(&[look, scroll], "scroll down"));
    }
}
