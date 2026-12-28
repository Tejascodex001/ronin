//! "What he did": what you asked and which steps he took, one line each, in %APPDATA%\Ronin\activity.log. It never leaves this PC.
//! What a page, a file or a window holds does not go in, only how long it was.
use crate::text::{first, letters, swap, Args};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// Longer than this, and its older part goes.
const FULL: u64 = 1_000_000;
const KEEP: usize = 400_000;
/// Only these say what a step was about without giving away what stands in your files.
const PLAIN: &[&str] = &["app", "name", "item", "x", "y", "how", "keys", "way", "to", "pages", "path", "from", "query", "site", "command", "percent", "mute", "action", "number", "picture", "url", "browser", "folder", "kind", "port", "seconds", "minutes", "at", "days", "every", "where", "page", "enter", "add", "all", "title"];
/// The first line of these is somebody's text already.
const QUIET: &[&str] = &["connections", "use_connection", "calendar_events", "reminders", "find_contact", "recent_work", "gather", "start_research", "read_page", "browser_page", "read_file", "read_document", "read_clipboard", "terminal_command", "run_command", "find_files", "list_folder", "web_search", "search_files", "find_duplicates", "notes_todo", "notes_done", "local_server", "test_page", "test_site", "look_at_screen", "schedules"];

pub fn file() -> PathBuf {
    crate::config::dir().join("activity.log")
}
/// 2026-12-28 21:05:09, by the clock on the wall.
fn stamp(t: i64) -> String {
    let t = t + crate::pc::zone(t);
    let ((y, m, d), s) = (crate::plan::date(t.div_euclid(86_400)), t.rem_euclid(86_400));
    format!("{y}-{m:02}-{d:02} {:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
fn tidy(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let one = swap(&one, r"(?i)((?:pass(?:word|wd|phrase)?|token|secret|key|pwd)[\w-]*\s*[=:]\s*|\bbearer )\S+", "$1…");
    // The link of a calendar lets anybody read it.
    let one = swap(&one, r"\b(?:https?|webcal)://\S*(?:/ical/|\.ics\b|caldav)\S*|\bwebcal://\S+", "(a calendar's link)");
    let lead = if s.starts_with("  ") { "  " } else { "" };
    format!("{lead}{}", first(&one, 400))
}
pub fn add(s: &str) {
    if !cfg!(test) {
        put(&file(), s)
    }
}
/// A log that can't be written is no reason to stop working.
fn put(f: &std::path::Path, s: &str) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if std::fs::metadata(f).is_ok_and(|m| m.len() > FULL) {
        if let Ok(b) = std::fs::read(f) {
            let b = &b[b.len().saturating_sub(KEEP)..];
            // From a whole line on.
            let from = b.iter().position(|c| *c == b'\n').map_or(0, |i| i + 1);
            let _ = std::fs::write(f, &b[from..]);
        }
    }
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        // In one piece, so that two of them never mix.
        let _ = o.write_all(format!("{} {}\n", stamp(crate::pc::unix()), tidy(s)).as_bytes());
    }
}
pub fn tool(name: &str, a: &Args, r: &str, took: Duration) {
    add(&line(name, a, r, took))
}
fn line(name: &str, a: &Args, r: &str, took: Duration) -> String {
    if matches!(name, "test_app" | "blender") { return format!("  {name} -> {} letters ({:.1}s)", letters(r), took.as_secs_f64()) }
    if matches!(name, "agents" | "code_task") { return format!("  {name} ({:.1}s)", took.as_secs_f64()) }
    let said: String = a.0.as_object().into_iter().flatten().filter(|(k, v)| PLAIN.contains(&k.as_str()) && !v.is_null()).map(|(k, v)| format!(" {k}={}", first(&v.as_str().map_or(v.to_string(), String::from), 160))).collect();
    let head = r.lines().next().unwrap_or("");
    let got = if QUIET.contains(&name) && letters(head) > 60 || name == "read_clipboard" { format!("{} letters", letters(r)) } else { first(head, 160).to_string() };
    format!("  {name}{said} -> {got} ({:.1}s)", took.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn a_line_says_what_but_not_what_stands_there() {
        let l = |n: &str, a, r: &str| line(n, &Args(a), r, Duration::from_millis(1240));
        assert_eq!(l("open_app", json!({"name": "Notepad"}), "Notepad is open.\nApp: Notepad"), "  open_app name=Notepad -> Notepad is open. (1.2s)");
        assert_eq!(l("type_text", json!({"item": 4, "text": "my diary"}), "Typed."), "  type_text item=4 -> Typed. (1.2s)");
        assert_eq!(l("read_clipboard", json!({}), "hunter2"), "  read_clipboard -> 7 letters (1.2s)");
        assert!(l("read_file", json!({"path": "a.txt"}), &"private ".repeat(20)).contains("-> 160 letters"));
        assert_eq!(tidy("  run_command command=curl -H token: abc123  x --password=hunter2 y"), "  run_command command=curl -H token: … x --password=… y");
        assert_eq!(tidy("ASKED a\nb"), "ASKED a b");
    }
    #[test]
    fn it_stays_small_and_whole() {
        let f = std::env::temp_dir().join(format!("ronin-trail-{}", std::process::id())).join("activity.log");
        put(&f, "ASKED one");
        std::fs::write(&f, "2026-01-01 00:00:00 an old line é\n".repeat(32_000)).unwrap();
        put(&f, "ASKED two");
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.len() < KEEP + 200 && t.starts_with("2026-01-01") && t.ends_with(" ASKED two\n"));
        assert!(crate::text::has(t.lines().last().unwrap(), r"^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d ASKED two$"));
        std::fs::remove_dir_all(f.parent().unwrap()).unwrap();
    }
}
