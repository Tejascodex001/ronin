//! A service that runs as a program on this PC and talks over its input and output, one message in each line.
use super::road::{big, late, line as tidy, CAP};
use super::Snag;
use crate::commands::{begin, drain, Tree};
use crate::text::{groups, has, last};
use crate::wire::Stop;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

enum News {
    Answer(Value),
    /// It asks something back, in the middle of a call.
    Asks(Value),
    Gone(String),
}
type Waits = Arc<Mutex<HashMap<i64, Sender<News>>>>;
pub struct Program {
    child: Mutex<Child>,
    tree: Tree,
    out: Mutex<Option<Sender<Vec<u8>>>>,
    waits: Waits,
    over: Arc<AtomicBool>,
    errs: Arc<Mutex<Vec<u8>>>,
}
/// Names of settings that hold something nobody else needs to know.
const KEYS: &str = r"key|token|secret|passw|credential|^(?:RONIN|ANTHROPIC|OPENAI|CLAUDE|CODEX)_|SSH_AUTH";
impl Program {
    /// No shell: the command was taken apart before, so nothing in it can start something else.
    pub fn new(command: &[String], env: &[(String, String)], heard: impl Fn(&Value) + Send + 'static) -> Result<Program, Snag> {
        let name = command.first().map_or("", String::as_str);
        let exe = find(name).ok_or_else(|| Snag::Text(missing(name)))?;
        let room = crate::config::dir().join("empty");
        let _ = std::fs::create_dir_all(&room);
        let mut c = Command::new(exe);
        c.args(&command[1..]).current_dir(room).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(not(windows))]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        for (k, _) in std::env::vars_os().filter(|(k, _)| has(&k.to_string_lossy(), KEYS)) {
            c.env_remove(k);
        }
        c.envs(env.iter().map(|(k, v)| (k, v)));
        let (mut child, tree) = begin(&mut c).map_err(|e| Snag::Text(format!("It didn't start: {e}")))?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (Some(mut stdin), Some(stdout), Some(stderr)) = pipes else { return Err(Snag::Text("It didn't start.".into())) };
        let (waits, over, errs) = (Waits::default(), Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(vec![])));
        drain(stderr, Arc::downgrade(&errs));
        // Apart, because a program that doesn't read would hold everything up.
        let (tx, rx) = channel::<Vec<u8>>();
        std::thread::spawn(move || rx.iter().all(|m| stdin.write_all(&m).and_then(|_| stdin.flush()).is_ok()));
        let (w, o) = (waits.clone(), over.clone());
        std::thread::spawn(move || {
            let mut from = BufReader::new(stdout);
            let mut line = vec![];
            let why = loop {
                line.clear();
                match from.by_ref().take(CAP + 1).read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break "It stopped by itself.".to_string(),
                    Ok(n) if n as u64 > CAP => break String::new(),
                    Ok(_) => {}
                }
                let Ok(m) = serde_json::from_slice::<Value>(&line) else { continue };
                if m["method"].is_null() {
                    if let Some(t) = m["id"].as_i64().and_then(|i| w.lock().unwrap().remove(&i)) {
                        let _ = t.send(News::Answer(m));
                    }
                } else {
                    heard(&m);
                    if !m["id"].is_null() {
                        if let Some(t) = w.lock().unwrap().values().next() {
                            let _ = t.send(News::Asks(m));
                        }
                    }
                }
            };
            o.store(true, SeqCst);
            for (_, t) in w.lock().unwrap().drain() {
                let _ = t.send(News::Gone(why.clone()));
            }
        });
        Ok(Program { child: Mutex::new(child), tree, out: Mutex::new(Some(tx)), waits, over, errs })
    }
    pub fn alive(&self) -> bool {
        !self.over.load(SeqCst) && self.child.lock().unwrap().try_wait().is_ok_and(|s| s.is_none())
    }
    pub fn send(&self, m: &Value) {
        if let Some(o) = &*self.out.lock().unwrap() {
            let _ = o.send(format!("{m}\n").into_bytes());
        }
    }
    /// The last thing it complained about, for when it doesn't start.
    fn gone(&self, why: &str) -> Snag {
        if why.is_empty() {
            return big();
        }
        std::thread::sleep(Duration::from_millis(60));
        let e = String::from_utf8_lossy(&self.errs.lock().unwrap()).into_owned();
        let e = tidy(last(&e, 400), 300);
        Snag::Text(if e.is_empty() { why.into() } else { format!("{why} It said: {e}") })
    }
    pub fn ask(&self, id: i64, m: &Value, seconds: u64, stop: &Stop, answer: &mut dyn FnMut(Value) -> Value) -> Result<Value, Snag> {
        let (tx, rx) = channel();
        self.waits.lock().unwrap().insert(id, tx);
        if !self.alive() {
            self.waits.lock().unwrap().remove(&id);
            return Err(self.gone("It stopped by itself."));
        }
        self.send(m);
        let end = Instant::now() + Duration::from_secs(seconds);
        let r = loop {
            match rx.recv_timeout(Duration::from_millis(60)) {
                Ok(News::Answer(m)) => return Ok(m),
                Ok(News::Asks(m)) => self.send(&answer(m)),
                Ok(News::Gone(why)) => return Err(self.gone(&why)),
                Err(RecvTimeoutError::Disconnected) => return Err(self.gone("It stopped by itself.")),
                Err(_) if stop.load(SeqCst) => break Snag::Stopped,
                Err(_) if Instant::now() > end => break Snag::Text(late(seconds)),
                Err(_) => {}
            }
        };
        self.waits.lock().unwrap().remove(&id);
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id, "reason": "The user stopped it."}}));
        Err(r)
    }
}
impl Drop for Program {
    /// Ends it and everything it started.
    fn drop(&mut self) {
        self.out.lock().unwrap().take();
        self.tree.end();
        let mut c = self.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
    }
}
pub fn missing(name: &str) -> String {
    format!("I can't find the program \"{}\" on this PC.", tidy(name, 80))
}
pub fn find(s: &str) -> Option<PathBuf> {
    let ends: &[&str] = if cfg!(windows) { &["", ".exe", ".cmd", ".bat"] } else { &[""] };
    let known = |p: PathBuf| ends.iter().map(|e| PathBuf::from(format!("{}{e}", p.display()))).find(|f| f.is_file() && (!cfg!(windows) || f.extension().is_some_and(|x| ["exe", "cmd", "bat", "com"].iter().any(|k| x.eq_ignore_ascii_case(k)))));
    if s.is_empty() {
        return None;
    }
    if s.contains(['/', '\\']) {
        return known(crate::paths::path(s));
    }
    let more = [("APPDATA", "npm"), ("LOCALAPPDATA", "Microsoft/WinGet/Links"), ("ProgramFiles", "nodejs"), ("USERPROFILE", ".local/bin")];
    let more = more.iter().filter_map(|(v, r)| std::env::var_os(v).map(|d| PathBuf::from(d).join(r)));
    std::env::var_os("PATH").iter().flat_map(std::env::split_paths).chain(more).filter(|d| d.is_absolute()).find_map(|d| known(d.join(s)))
}
/// Settings for a program, and the words of its command.
type Line = (Vec<(String, String)>, Vec<String>);
/// Cuts a command line into words. Quotes keep words together, and \" is a quote itself; nothing else has a meaning, as \ stands in every path here. NAME=value in front becomes a setting for the program.
pub fn words(s: &str) -> Option<Line> {
    let (mut l, mut w, mut open, mut any) = (vec![], String::new(), None, false);
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        match (x, open) {
            ('\\', q) if q != Some('\'') && c.peek() == Some(&'"') => {
                w.push('"');
                c.next();
                any = true;
            }
            (_, Some(q)) if x == q => open = None,
            (_, Some(_)) => w.push(x),
            ('"' | '\'', _) => (open, any) = (Some(x), true),
            _ if x.is_whitespace() => {
                if any {
                    l.push(std::mem::take(&mut w));
                }
                any = false;
            }
            _ => {
                w.push(x);
                any = true;
            }
        }
    }
    if open.is_some() {
        return None;
    }
    if any {
        l.push(w);
    }
    let mut env = vec![];
    while let Some(g) = l.first().and_then(|f| groups(f, r"^([A-Za-z_][A-Za-z0-9_]*)=([\s\S]*)$")) {
        env.push((g[1].clone(), g[2].clone()));
        l.remove(0);
    }
    (!l.is_empty()).then_some((env, l))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_command_is_cut_into_words() {
        let w = |s: &str| words(s).map(|(e, l)| (e.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "), l.join("|")));
        let is = |e: &str, l: &str| Some((e.to_string(), l.to_string()));
        assert_eq!(w("npx -y some-server"), is("", "npx|-y|some-server"));
        assert_eq!(w(r#"KEY=a=b OTHER="x y" "C:\Program Files\x.exe" C:\a\b '' "#), is("KEY=a=b OTHER=x y", r"C:\Program Files\x.exe|C:\a\b|"));
        assert_eq!(w(r#"x "say \"hi\"" '$(no)' ";""#), is("", "x|say \"hi\"|$(no)|;"));
        assert_eq!(w(r#"x "y"#), None);
        assert_eq!(w("A=b"), None);
        assert!(has("MY_API_KEY", KEYS) && has("SSH_AUTH_SOCK", KEYS) && !has("PATH", KEYS) && !has("USERPROFILE", KEYS));
    }
}
