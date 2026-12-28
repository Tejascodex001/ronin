//! Claude and ChatGPT as a brain, through the login you already pay for. The company's own program keeps that login and does the talking; Ronin never sees it.
//! The program gets none of its own tools, only Ronin's. What it wants done comes out of here as an ordinary call, so every Yes, No and last look is the same as with the others.
use crate::config::{self, Mind};
use crate::repair::Call;
use crate::text::{first, has};
use crate::tools::Tool;
use crate::wire::{Ask, Reply, Stop, Trouble};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{atomic::Ordering::SeqCst, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Who {
    Claude,
    ChatGpt,
}
use Who::*;
/// Stands in the place of an address. Behind it comes the folder of a login that is not the usual one.
pub const AT: &str = "login:";
/// How long a program without a question stays, so that the next answer starts at once.
const REST: Duration = Duration::from_secs(240);

pub fn who(m: &Mind) -> Option<Who> {
    match m.kind.as_str() {
        "claude" => Some(Claude),
        "chatgpt" => Some(ChatGpt),
        _ => None,
    }
}
fn folder(m: &Mind) -> Option<PathBuf> {
    m.url.strip_prefix(AT).filter(|f| !f.is_empty()).map(PathBuf::from)
}
impl Who {
    /// Told while the mouse rests on the button to sign in.
    pub fn opens(self) -> &'static str {
        match (self.exe().is_some(), self) {
            (true, _) => "Opens the sign-in page in your browser",
            (_, Claude) => "Needs Anthropic's Claude Code program",
            _ => "Needs OpenAI's Codex program",
        }
    }
    pub fn word(self) -> &'static str {
        if self == Claude { "Claude" } else { "ChatGPT" }
    }
    fn program(self) -> &'static str {
        if self == Claude { "claude" } else { "codex" }
    }
    fn missing(self) -> String {
        match self {
            Claude => "Claude Code isn't on this PC. Get it from claude.com/claude-code, then press Sign in.",
            ChatGpt => "OpenAI's Codex isn't on this PC. Get it from openai.com/codex, then press Sign in.",
        }
        .into()
    }
    /// A brain with this login. The second one of a kind gets a folder of its own, for another account.
    pub fn mind(self, others: &[Mind]) -> Mind {
        let mine: Vec<&Mind> = others.iter().filter(|m| who(m) == Some(self)).collect();
        let name = (1..).map(|n| if n == 1 { self.word().to_string() } else { format!("{} {n}", self.word()) }).find(|n| !others.iter().any(|m| m.name.eq_ignore_ascii_case(n))).unwrap_or_default();
        let at = if mine.iter().any(|m| folder(m).is_none()) {
            let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
            homes().join(format!("{}-{day}", self.program())).display().to_string()
        } else {
            String::new()
        };
        Mind { name, url: format!("{AT}{at}"), model: if self == Claude { "claude-haiku-5-5".into() } else { String::new() }, kind: self.word().to_lowercase(), aims: self == Claude, ..Default::default() }
    }
    fn exe(self) -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(p) = tests::STAND_IN.get() {
            return Some(p.clone());
        }
        let home = crate::paths::home();
        let mut l: Vec<PathBuf> = vec![home.join(".local").join("bin")];
        l.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
        for (v, rest) in [("APPDATA", "npm"), ("LOCALAPPDATA", "Microsoft/WinGet/Links"), ("LOCALAPPDATA", "Programs/OpenAI/Codex/bin")] {
            l.extend(std::env::var_os(v).map(|d| PathBuf::from(d).join(rest)));
        }
        let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
        l.iter().filter(|d| d.is_absolute()).flat_map(|d| ends.iter().map(move |e| d.join(format!("{}{e}", self.program())))).find(|p| p.is_file())
    }
    /// Its program, with nothing of ours and no key of yours around it: a key would be used instead of the login, and cost money.
    fn command(self, home: Option<&PathBuf>) -> Result<Command, String> {
        let mut c = Command::new(self.exe().ok_or_else(|| self.missing())?);
        for (k, _) in std::env::vars_os() {
            let n = k.to_string_lossy().to_uppercase();
            if n.starts_with("RONIN_") || n.starts_with("ANTHROPIC_") || n.starts_with("CLAUDE") && n != "CLAUDE_CODE_GIT_BASH_PATH" || n.starts_with("OPENAI_") || n.starts_with("CODEX_") {
                c.env_remove(k);
            }
        }
        if let Some(h) = home {
            c.env(if self == Claude { "CLAUDE_CONFIG_DIR" } else { "CODEX_HOME" }, h);
        }
        Ok(c)
    }
}
fn homes() -> PathBuf {
    config::dir().join("logins")
}
/// A place with nothing in it, so that no project's instructions are read.
fn empty() -> PathBuf {
    let d = config::dir().join("empty");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// A program that ends with everything it started, at the latest when Ronin does.
struct Running {
    child: Child,
    #[cfg(windows)]
    job: std::os::windows::io::OwnedHandle,
}
impl Running {
    fn start(c: &mut Command) -> Result<Running, String> {
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        return crate::served::contained(c, false).map(|(child, job)| Running { child, job });
        #[cfg(not(windows))]
        c.spawn().map(|child| Running { child }).map_err(|e| e.to_string())
    }
}
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
/// Runs it to its end, for at most this long. Each line it says is told at once.
fn run(c: Command, most: Duration, stop: &Stop, tell: &mut dyn FnMut(&str)) -> Result<(bool, String), String> {
    ask(c, most, stop, None, tell)
}
/// The same, and what comes from `more` is typed into it, a line each time.
fn ask(mut c: Command, most: Duration, stop: &Stop, more: Option<&Receiver<String>>, tell: &mut dyn FnMut(&str)) -> Result<(bool, String), String> {
    let mut p = Running::start(&mut c)?;
    // The browser it opens is yours and stays. The line to it stays open too: some leave when it closes.
    #[cfg(windows)]
    crate::served::free(&p.job);
    let mut line = p.child.stdin.take();
    let (tx, rx) = channel::<String>();
    for r in [p.child.stdout.take().map(|o| Box::new(o) as Box<dyn Read + Send>), p.child.stderr.take().map(|e| Box::new(e) as _)].into_iter().flatten() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(r.take(1_000_000)).split(b'\n').map_while(Result::ok) {
                let _ = tx.send(String::from_utf8_lossy(&l).trim_end().to_string());
            }
        });
    }
    drop(tx);
    let (t0, mut all, mut over) = (Instant::now(), String::new(), false);
    loop {
        if let (Some(w), Some(s)) = (&mut line, more.and_then(|m| m.try_recv().ok())) {
            let _ = w.write_all(format!("{s}\n").as_bytes()).and_then(|_| w.flush());
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => {
                tell(&l);
                all += &(l + "\n");
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(_) if stop.load(SeqCst) => return Err("Stopped.".into()),
            Err(_) if t0.elapsed() > most => return Err("That took too long, so I stopped waiting.".into()),
            // A browser may hold on to its lines, so they need not end with it.
            Err(_) if over => break,
            Err(_) => over = matches!(p.child.try_wait(), Ok(Some(_))),
        }
    }
    let ok = p.child.wait().is_ok_and(|s| s.success());
    Ok((ok, all))
}
/// Whether this login is good, and whose it is. Asks its program, not the company, so it costs nothing.
pub fn signed_in(m: &Mind) -> Result<(bool, String), String> {
    let w = who(m).ok_or("That brain has no login.")?;
    let mut c = w.command(folder(m).as_ref())?;
    c.args(if w == Claude { ["auth", "status"] } else { ["login", "status"] }).current_dir(empty());
    let (ok, t) = run(c, Duration::from_secs(20), &Stop::default(), &mut |_| {})?;
    if w == ChatGpt {
        return Ok((ok, String::new()));
    }
    let j: Value = t.find('{').and_then(|i| serde_json::Deserializer::from_str(&t[i..]).into_iter().next()?.ok()).unwrap_or_default();
    Ok((j["loggedIn"] == true, [&j["email"], &j["subscriptionType"]].iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")))
}
/// Its program opens the company's page in your browser, and you sign in there. `code`: what you paste when the page can't hand it over by itself.
pub fn sign_in(m: &Mind, stop: &Stop, code: &Receiver<String>, tell: &mut dyn FnMut(String)) -> Result<String, String> {
    let w = who(m).ok_or("That brain has no login.")?;
    let home = folder(m);
    if let Some(h) = &home {
        std::fs::create_dir_all(h).map_err(|e| format!("There is no place to keep it: {e}"))?;
    }
    let mut c = w.command(home.as_ref())?;
    c.args(if w == Claude { &["auth", "login"][..] } else { &["login"] }).current_dir(empty());
    tell(format!("Your browser opens the page of {}. Sign in there, then come back.", if w == Claude { "Anthropic" } else { "OpenAI" }));
    let mut said = false;
    ask(c, Duration::from_secs(900), stop, Some(code), &mut |l| {
        if let Some(g) = crate::text::groups(l, r"(https://(?:claude\.ai|claude\.com|platform\.claude\.com|console\.anthropic\.com|auth\.openai\.com)/\S+)").filter(|_| !said) {
            said = true;
            tell(format!("Sign in on the page that opens in your browser. If none came, open this one: {}", g[1]));
        }
    })?;
    match signed_in(m)? {
        (true, of) => Ok(if of.is_empty() { "Signed in.".into() } else { format!("Signed in as {of}.") }),
        _ => Err("That didn't work: nobody is signed in. Try again.".into()),
    }
}
/// Logins that were added here and stand in no list any more are signed out, and their folders go. A folder of yours is never touched.
pub fn tidy(minds: &[Mind]) {
    let Ok(l) = std::fs::read_dir(homes()) else { return };
    for d in l.flatten().map(|e| e.path()).filter(|d| d.is_dir() && !d.is_symlink()) {
        if minds.iter().any(|m| folder(m).as_ref() == Some(&d)) {
            continue;
        }
        let w = if d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("claude-")) { Claude } else { ChatGpt };
        if let Ok(mut c) = w.command(Some(&d)) {
            c.args(if w == Claude { &["auth", "logout"][..] } else { &["logout"] }).current_dir(empty());
            let _ = run(c, Duration::from_secs(20), &Stop::default(), &mut |_| {});
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
/// The program is there. Whether the login is good shows with the first question.
pub fn there(m: &Mind) -> Result<(), Trouble> {
    who(m).map_or(Ok(()), |w| w.exe().map(|_| ()).ok_or_else(|| Trouble::Own(w.missing())))
}
/// Its own words for a refusal, in ours. The next brain may take over after any of them.
fn explain(name: &str, t: &str) -> Trouble {
    let t = serde_json::from_str::<Value>(t).ok().and_then(|j| Some(j["detail"].as_str()?.to_string())).unwrap_or(t.to_string());
    Trouble::Own(if has(&t, r"\blimits?\b|quota|credits?\b|\b429\b") {
        format!("{name} has reached the limit of its plan. {}", first(&t, 120))
    } else if has(&t, r"log ?in|logged out|sign ?in|authenticat|unauthorized|\b401\b|api key|oauth") {
        format!("{name} is signed out. Press Sign in, in Settings.")
    } else {
        format!("{name} had a problem: {}", if t.trim().is_empty() { "it stopped without saying why." } else { first(t.trim(), 200) })
    })
}

/// One talk with the program. It remembers what was said, so each question only brings what is new.
pub struct Line {
    who: Who,
    stop: Stop,
    key: String,
    name: String,
    running: Running,
    input: ChildStdin,
    heard: Receiver<Value>,
    errors: Arc<Mutex<String>>,
    /// How each of its answers can be known again in the talk.
    said: Vec<(String, Vec<String>)>,
    /// Calls it waits for: the number of the question to us, and the number of the call in the talk.
    waits: Vec<(Value, String)>,
    /// What it said while the program itself was asked something.
    ready: Vec<News>,
    tools: Vec<Value>,
    fit: bool,
    /// A question is open: it works, or waits for a tool.
    open: bool,
    thread: String,
    turn: String,
    count: u64,
    used: Instant,
}
pub type Kept = Arc<Mutex<Option<Line>>>;
enum News {
    Words(String),
    Call(Value, String, Value),
    /// The answer to a question of ours.
    Back(u64, Result<Value, String>),
    /// All was said. With the words, should none have come before.
    End(String),
    Failed(String),
    Nothing,
}
fn shape(t: &Tool) -> Value {
    json!({"name": t.name, "description": t.about, "inputSchema": t.shape()})
}
/// The talk so far as text, for a program that starts in the middle of it.
fn told(talk: &[Value]) -> String {
    let mut out = vec![];
    for m in talk {
        let t = m["content"].as_str().map(String::from).unwrap_or_else(|| parts(m).0);
        match m["role"].as_str().unwrap_or("") {
            "user" => out.push(format!("User: {t}")),
            "tool" => out.push(format!("(Result: {})", first(&t, 6000))),
            _ => {
                if !t.trim().is_empty() {
                    out.push(format!("You: {t}"));
                }
                for c in m["tool_calls"].as_array().into_iter().flatten() {
                    out.push(format!("(You used {} {})", c["function"]["name"].as_str().unwrap_or(""), first(c["function"]["arguments"].as_str().unwrap_or(""), 2000)));
                }
            }
        }
    }
    out.join("\n")
}
/// The words and the pictures of a message, each picture as its kind and its data.
fn parts(m: &Value) -> (String, Vec<(String, String)>) {
    let Some(l) = m["content"].as_array() else { return (m["content"].as_str().unwrap_or("").into(), vec![]) };
    let t = l.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n");
    let pics = l.iter().filter_map(|p| p["image_url"]["url"].as_str()?.strip_prefix("data:")?.split_once(";base64,")).map(|(k, d)| (k.to_string(), d.to_string())).collect();
    (t, pics)
}
/// All that comes from your side in this part of the talk.
fn yours(talk: &[Value]) -> (String, Vec<(String, String)>) {
    let l: Vec<_> = talk.iter().filter(|m| m["role"] == "user").map(parts).collect();
    (l.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join("\n"), l.into_iter().flat_map(|p| p.1).collect())
}
impl Line {
    fn new(stop: &Stop, m: &Mind, a: &Ask) -> Result<Line, Trouble> {
        let own = |e: String| Trouble::Own(e);
        let w = who(m).ok_or_else(|| own("That brain has no login.".into()))?;
        let home = folder(m);
        let mut c = w.command(home.as_ref()).map_err(own)?;
        c.current_dir(empty());
        // What he knows about you is in the instructions, so they go by a file in Ronin's own folder and not in the command line, which every program can read.
        let words = config::dir().join(format!("words-{}-{:?}.txt", std::process::id(), Instant::now()).replace([' ', ':', '{', '}'], ""));
        if w == Claude {
            std::fs::write(&words, a.system).map_err(|e| own(format!("I can't write to my own folder ({e}).")))?;
            let mcp = config::dir().join("tools-for-claude.json");
            let _ = std::fs::write(&mcp, r#"{"mcpServers":{"ronin":{"type":"sdk","name":"ronin"}}}"#);
            c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--tools", "", "--strict-mcp-config", "--mcp-config"]).arg(&mcp);
            c.args(["--allowedTools", "mcp__ronin", "--setting-sources", "", "--no-session-persistence", "--disable-slash-commands", "--effort", level(a.effort)]);
            if !m.model.is_empty() {
                c.args(["--model", &m.model]);
            }
            c.arg("--system-prompt-file").arg(&words);
            // You may take a while to answer a question.
            c.env("ENABLE_TOOL_SEARCH", "false").env("MCP_TOOL_TIMEOUT", "3600000");
        } else {
            // The talk is fenced in below. These switch the same things off once more, for the whole program.
            c.args(["app-server", "-c", "features.shell_tool=false", "-c", "web_search=disabled", "-c", "mcp_servers={}"]);
        }
        let gone = Gone(words);
        let mut running = Running::start(&mut c).map_err(|e| own(format!("{} didn't start: {e}", w.word())))?;
        let (Some(input), Some(o), Some(e)) = (running.child.stdin.take(), running.child.stdout.take(), running.child.stderr.take()) else { return Err(own("The program has no line to it.".into())) };
        let (tx, heard) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(o).split(b'\n').map_while(Result::ok) {
                if let Ok(v) = serde_json::from_slice(&l) {
                    if tx.send(v).is_err() {
                        return;
                    }
                }
            }
        });
        let errors = Arc::new(Mutex::new(String::new()));
        let keep = errors.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(e).split(b'\n').map_while(Result::ok) {
                let mut k = keep.lock().unwrap_or_else(|e| e.into_inner());
                if k.len() < 4000 {
                    *k += &(String::from_utf8_lossy(&l) + "\n");
                }
            }
        });
        let mut line = Line {
            who: w, stop: stop.clone(), key: key(m, a), name: m.name.clone(), running, input, heard, errors, said: vec![], waits: vec![], ready: vec![],
            tools: a.tools.iter().map(|t| shape(t)).collect(), fit: false, open: false, thread: String::new(), turn: String::new(), count: 0, used: Instant::now(),
        };
        line.begin(m, a)?;
        drop(gone);
        Ok(line)
    }
    fn fits(&mut self, m: &Mind, a: &Ask) -> bool {
        self.key == key(m, a) && matches!(self.running.child.try_wait(), Ok(None))
    }
    fn begin(&mut self, m: &Mind, a: &Ask) -> Result<(), Trouble> {
        if self.who == Claude {
            self.send(json!({"type": "control_request", "request_id": "start", "request": {"subtype": "initialize"}}));
            // It is ready once it has asked for the tools.
            while !self.fit {
                self.next(30)?;
            }
            return Ok(());
        }
        self.call("initialize", json!({"clientInfo": {"name": "ronin_assistant", "title": "Ronin", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"experimentalApi": true}}))?;
        self.send(json!({"method": "initialized"}));
        if !self.call("account/read", json!({}))?["account"].is_object() {
            return Err(Trouble::Own(format!("{} is signed out. Press Sign in, in Settings.", self.name)));
        }
        let mut q = json!({"cwd": empty(), "ephemeral": true, "isolatedDynamicTools": true, "environments": [], "sandbox": "read-only", "approvalPolicy": "untrusted",
            "dynamicTools": self.tools.iter().map(|t| { let mut t = t.clone(); t["type"] = json!("function"); t }).collect::<Vec<_>>()});
        if !m.model.is_empty() {
            q["model"] = json!(m.model);
        }
        // An older one doesn't know the fence and would quietly hand out its own shell. So first comes a request that only one with the fence refuses.
        match self.call("thread/start", q.clone()) {
            Err(Trouble::Own(e)) if e.contains("isolated dynamic tools") => {}
            Err(e) => return Err(e),
            Ok(_) => return Err(Trouble::Own("This Codex can't switch off its own tools, so I don't use it as a brain. Update it and try again.".into())),
        }
        q["baseInstructions"] = json!(a.system);
        q["developerInstructions"] = json!("Use only the tools you were given.");
        self.thread = self.call("thread/start", q)?["thread"]["id"].as_str().unwrap_or("").into();
        if self.thread.is_empty() { Err(explain(&self.name, "it gave no talk.")) } else { Ok(()) }
    }
    fn send(&mut self, v: Value) {
        // A program that is gone shows itself at the next listening.
        let _ = self.input.write_all(format!("{v}\n").as_bytes()).and_then(|_| self.input.flush());
    }
    fn number(&mut self) -> u64 {
        self.count += 1;
        self.count
    }
    /// Asks the program itself something, and waits for that.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, Trouble> {
        let n = self.number();
        self.send(json!({"id": n, "method": method, "params": params}));
        loop {
            match self.next(30)? {
                News::Back(k, r) if k == n => return r.map_err(|e| if e.contains("isolated dynamic tools") { Trouble::Own(e) } else { explain(&self.name, &e) }),
                News::Back(..) | News::Nothing => {}
                other => self.ready.push(other),
            }
        }
    }
    /// The next thing it says, within so many seconds.
    fn next(&mut self, seconds: u64) -> Result<News, Trouble> {
        let t0 = Instant::now();
        loop {
            return match self.heard.recv_timeout(Duration::from_millis(50)) {
                Ok(v) => self.take(v),
                Err(RecvTimeoutError::Disconnected) => Err(self.ended()),
                Err(_) if self.stop.load(SeqCst) => Err(Trouble::Stopped),
                Err(_) if t0.elapsed().as_secs() >= seconds => Err(Trouble::Line("slow", format!("{} went quiet", self.name))),
                Err(_) => continue,
            };
        }
    }
    fn ended(&self) -> Trouble {
        std::thread::sleep(Duration::from_millis(100));
        explain(&self.name, &self.errors.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn take(&mut self, j: Value) -> Result<News, Trouble> {
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        if self.who == Claude {
            return Ok(match j["type"].as_str().unwrap_or("") {
                "stream_event" if j["event"]["delta"]["type"] == "text_delta" => News::Words(s(&j["event"]["delta"]["text"])),
                "result" if j["is_error"] == true => News::Failed(s(&j["result"])),
                "result" => News::End(s(&j["result"])),
                "control_request" => self.asked(&j),
                _ => News::Nothing,
            });
        }
        let q = &j["params"];
        let Some(m) = j["method"].as_str() else {
            let Some(n) = j["id"].as_u64() else { return Ok(News::Nothing) };
            return Ok(News::Back(n, if j["error"].is_object() { Err(s(&j["error"]["message"])) } else { Ok(j["result"].clone()) }));
        };
        Ok(match m {
            "item/tool/call" => News::Call(j["id"].clone(), s(&q["tool"]), q["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok()).unwrap_or(q["arguments"].clone())),
            "item/agentMessage/delta" => News::Words(s(&q["delta"])),
            // The second wall: should it ever start something of its own, the program is ended at once.
            "item/started" if ["commandExecution", "fileChange", "mcpToolCall", "webSearch", "collabAgentToolCall", "imageGeneration", "imageView"].iter().any(|k| q["item"]["type"] == *k) => return Err(own_tool()),
            "turn/completed" if q["turn"]["status"] == "completed" => News::End(String::new()),
            "turn/completed" => News::Failed(s(&q["turn"]["error"]["message"])),
            _ if j["id"].is_null() => News::Nothing,
            _ => {
                let id = j["id"].clone();
                self.send(json!({"id": id, "error": {"code": -32601, "message": "not supported"}}));
                if m.to_lowercase().contains("approval") {
                    return Err(own_tool());
                }
                News::Nothing
            }
        })
    }
    /// Claude asks the app something: which tools there are, or to use one.
    fn asked(&mut self, j: &Value) -> News {
        let (id, m) = (j["request_id"].clone(), &j["request"]["message"]);
        if j["request"]["subtype"] != "mcp_message" {
            self.send(json!({"type": "control_response", "response": {"subtype": "error", "request_id": id, "error": "not supported"}}));
            return News::Nothing;
        }
        let q = &m["params"];
        let r = match m["method"].as_str().unwrap_or("") {
            "initialize" => json!({"protocolVersion": q["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "ronin", "version": "1"}}),
            "tools/list" => {
                self.fit = true;
                json!({"tools": self.tools})
            }
            "tools/call" => return News::Call(json!([id, m["id"]]), q["name"].as_str().unwrap_or("").into(), q["arguments"].clone()),
            _ => json!({}),
        };
        self.mcp(&json!([id, m["id"]]), r);
        News::Nothing
    }
    fn mcp(&mut self, id: &Value, r: Value) {
        self.send(json!({"type": "control_response", "response": {"subtype": "success", "request_id": id[0], "response": {"mcp_response": {"jsonrpc": "2.0", "id": id[1], "result": r}}}}));
    }
    /// What came of a call.
    fn done(&mut self, id: &Value, t: &str, pics: &[(String, String)]) {
        if self.who == Claude {
            let l: Vec<Value> = std::iter::once(json!({"type": "text", "text": t})).chain(pics.iter().map(|(k, d)| json!({"type": "image", "data": d, "mimeType": k}))).collect();
            self.mcp(id, json!({"content": l}));
        } else {
            let l: Vec<Value> = std::iter::once(json!({"type": "inputText", "text": t})).chain(pics.iter().map(|(k, d)| json!({"type": "inputImage", "imageUrl": format!("data:{k};base64,{d}")}))).collect();
            self.send(json!({"id": id, "result": {"success": true, "contentItems": l}}));
        }
    }
    /// Your words, or a note of the app. `on`: into the work that is going on.
    fn speak(&mut self, t: &str, pics: &[(String, String)], effort: &str, on: bool) -> Result<(), Trouble> {
        if self.who == Claude {
            let l: Vec<Value> = pics.iter().map(|(k, d)| json!({"type": "image", "source": {"type": "base64", "media_type": k, "data": d}})).chain([json!({"type": "text", "text": t})]).collect();
            self.send(json!({"type": "user", "message": {"role": "user", "content": l}, "parent_tool_use_id": null, "session_id": ""}));
            return Ok(());
        }
        let l: Vec<Value> = std::iter::once(json!({"type": "text", "text": t})).chain(pics.iter().map(|(k, d)| json!({"type": "image", "url": format!("data:{k};base64,{d}")}))).collect();
        if on {
            let n = self.number();
            self.send(json!({"id": n, "method": "turn/steer", "params": {"threadId": self.thread, "expectedTurnId": self.turn, "input": l}}));
            return Ok(());
        }
        let r = self.call("turn/start", json!({"threadId": self.thread, "input": l, "effort": level(effort)}))?;
        self.turn = r["turn"]["id"].as_str().unwrap_or("").into();
        Ok(())
    }
    /// Where in the talk its last own answer stands. None when the talk went on without it.
    fn place(&self, talk: &[Value]) -> Option<usize> {
        let i = talk.iter().rposition(|m| m["role"] == "assistant")?;
        let t = talk[i]["content"].as_str().unwrap_or("").trim();
        let ids: Vec<&str> = talk[i]["tool_calls"].as_array().into_iter().flatten().filter_map(|c| c["id"].as_str()).collect();
        self.said.iter().any(|(s, c)| *c == ids && (!ids.is_empty() || s == t)).then_some(i)
    }
    /// Gives it what is new. False when it doesn't know this talk, or waits for something that is not in it.
    fn bring(&mut self, a: &Ask) -> Result<bool, Trouble> {
        let new = match self.place(a.talk) {
            Some(i) => &a.talk[i + 1..],
            None if self.said.is_empty() && !self.open => {
                // It begins here. Everything before the last question is told to it.
                let i = a.talk.iter().rposition(|m| m["role"] != "user").map_or(0, |i| i + 1);
                let (t, pics) = yours(&a.talk[i..]);
                let past = told(&a.talk[..i]);
                let t = if past.is_empty() { t } else { format!("[Earlier in this talk]\n{past}\n[New]\n{}", if t.is_empty() { "Go on with this job from here." } else { &t }) };
                self.speak(&t, &pics, a.effort, false)?;
                self.open = true;
                return Ok(true);
            }
            None => return Ok(false),
        };
        let result = |id: &str| new.iter().find(|m| m["role"] == "tool" && m["tool_call_id"] == id).map(|m| m["content"].as_str().unwrap_or("").to_string());
        let waits = std::mem::take(&mut self.waits);
        let results: Vec<(Value, Option<String>)> = waits.into_iter().map(|(n, id)| (n, result(&id))).collect();
        if results.iter().any(|r| r.1.is_none()) || results.is_empty() == self.open {
            return Ok(false);
        }
        let (text, pics) = yours(new);
        if results.is_empty() {
            // Whatever is still on the line belongs to the answer before.
            while let Ok(v) = self.heard.try_recv() {
                if matches!(self.take(v)?, News::Call(..)) {
                    return Ok(false);
                }
            }
            self.ready.clear();
            self.speak(if text.is_empty() { "Go on." } else { &text }, &pics, a.effort, false)?;
            self.open = true;
            return Ok(true);
        }
        // Sent before the results, so that it finds both at its next step.
        if !text.is_empty() {
            self.speak(&text, &[], a.effort, true)?;
        }
        let last = results.len() - 1;
        for (k, (n, t)) in results.into_iter().enumerate() {
            self.done(&n, &t.unwrap_or_default(), if k == last { &pics } else { &[] });
        }
        Ok(true)
    }
    fn listen(&mut self, stop: &Stop, a: &Ask, chunk: &mut dyn FnMut(&str)) -> Result<Reply, Trouble> {
        let (t0, mut last, mut r) = (Instant::now(), Instant::now(), Reply { whole: true, ..Default::default() });
        loop {
            let news = if self.ready.is_empty() {
                match self.heard.recv_timeout(Duration::from_millis(50)) {
                    Ok(v) => {
                        last = Instant::now();
                        self.take(v)?
                    }
                    Err(RecvTimeoutError::Disconnected) => return Err(self.ended()),
                    Err(_) if stop.load(SeqCst) => return Err(Trouble::Stopped),
                    Err(_) if last.elapsed().as_secs() > 120 => return Err(Trouble::Line("slow", format!("{} went quiet", self.name))),
                    Err(_) => continue,
                }
            } else {
                self.ready.remove(0)
            };
            if stop.load(SeqCst) {
                return Err(Trouble::Stopped);
            }
            match news {
                News::Words(w) => {
                    if r.text.is_empty() {
                        r.wait = t0.elapsed().as_secs_f64();
                    }
                    r.text += &w;
                    chunk(&w);
                }
                News::Call(id, ..) if a.quiet => self.done(&id, "The tools are off now, so nothing was done. Answer in words.", &[]),
                News::Call(id, name, args) => {
                    let n = self.number();
                    let call = format!("login{n:05}");
                    self.waits.push((id, call.clone()));
                    r.calls.push(Call { id: call.clone(), name: name.trim_start_matches("mcp__ronin__").into(), args: if args.is_object() { args.to_string() } else { "{}".into() }, extra: None });
                    self.said.push((r.text.trim().into(), vec![call]));
                    return Ok(r);
                }
                News::End(t) => {
                    self.open = false;
                    if r.text.trim().is_empty() && !t.trim().is_empty() {
                        chunk(&t);
                        r.text = t;
                    }
                    self.said.push((r.text.trim().into(), vec![]));
                    return Ok(r);
                }
                News::Failed(e) => return Err(explain(&self.name, &e)),
                // A steer that came too late is told with the next question.
                News::Back(..) | News::Nothing => {}
            }
        }
    }
}
struct Gone(PathBuf);
impl Drop for Gone {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
fn own_tool() -> Trouble {
    Trouble::Own("Codex tried to use a tool of its own, so I stopped it.".into())
}
/// Neither of them can be told not to think at all.
fn level(effort: &str) -> &str {
    if ["medium", "high"].contains(&effort) { effort } else { "low" }
}
/// Other instructions or tools need a program of their own.
fn key(m: &Mind, a: &Ask) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    a.system.hash(&mut h);
    a.tools.iter().for_each(|t| (t.name, t.about).hash(&mut h));
    format!("{}|{}|{}|{}", m.kind, m.url, m.model, h.finish())
}
/// Starts the program while you still type. No question is asked, so it costs nothing.
pub fn warm(kept: &Kept, m: &Mind, a: &Ask) {
    let mut k = kept.lock().unwrap_or_else(|e| e.into_inner());
    if !k.as_mut().is_some_and(|l| l.fits(m, a)) {
        *k = None;
        // A stop from the job before says nothing about this one.
        *k = Line::new(&Stop::default(), m, a).ok();
        drop(k);
        doze(kept);
    }
}
/// It goes when nobody has needed it for a while.
fn doze(kept: &Kept) {
    // One watcher is enough.
    if Arc::weak_count(kept) > 0 {
        return;
    }
    let kept = Arc::downgrade(kept);
    let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(20));
        let Some(k) = kept.upgrade() else { return };
        let Ok(mut l) = k.try_lock() else { continue };
        // A tool may take long, and so may your Yes. But a job that was left in the middle doesn't come back.
        if l.as_ref().is_none_or(|l| l.used.elapsed() > if l.waits.is_empty() { REST } else { REST * 15 }) {
            *l = None;
            return;
        }
    });
}
pub fn say(kept: &Kept, stop: &Stop, m: &Mind, a: &Ask, chunk: &mut dyn FnMut(&str)) -> Result<Reply, Trouble> {
    let mut k = kept.lock().unwrap_or_else(|e| e.into_inner());
    let known = k.as_mut().is_some_and(|l| {
        l.stop = stop.clone();
        l.fits(m, a) && l.bring(a).unwrap_or(false)
    });
    if !known {
        // The old one first, or two of them would run.
        *k = None;
        let mut l = Line::new(stop, m, a)?;
        l.bring(a)?;
        *k = Some(l);
        doze(kept);
    }
    let r = k.as_mut().map_or(Err(Trouble::Stopped), |l| {
        let r = l.listen(stop, a, chunk);
        l.used = Instant::now();
        r
    });
    // What it was doing is over. With the next question it starts afresh and is told the talk.
    if r.is_err() {
        *k = None;
    }
    r
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::wire::Wire;
    pub static STAND_IN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    /// Speaks as both programs do, and does what the words of the question say.
    const PROGRAM: &str = r#"
import sys, json
a = sys.argv[1:]
say = lambda v: (sys.stdout.write(json.dumps(v) + "\n"), sys.stdout.flush())
def hear():
    l = sys.stdin.readline()
    if not l: sys.exit(0)
    return json.loads(l)
if a[:2] == ["auth", "status"]:
    say({"loggedIn": True, "email": "me@example.com", "subscriptionType": "pro"}); sys.exit(0)
if a[:2] == ["login", "status"]: sys.exit(1)
n = 0
def words(c): return c if isinstance(c, str) else " ".join(p.get("text", "") for p in c)
if "app-server" in a:
    def back(q, r): say({"id": q["id"], "result": r})
    while True:
        q = hear(); m = q.get("method")
        if m == "initialize": back(q, {})
        elif m == "account/read": back(q, {"account": {"type": "chatgpt"}})
        elif m == "thread/start":
            if "baseInstructions" not in q["params"]: say({"id": q["id"], "error": {"code": 1, "message": "isolated dynamic tools need instructions"}})
            else: tools = [t["name"] for t in q["params"]["dynamicTools"]]; back(q, {"thread": {"id": "t1"}})
        elif m == "turn/start":
            n += 1; back(q, {"turn": {"id": "u%d" % n}}); t = words(q["params"]["input"])
            if "own shell" in t: say({"method": "item/started", "params": {"item": {"type": "commandExecution"}}}); continue
            if "limit" in t: say({"method": "turn/completed", "params": {"turn": {"status": "failed", "error": {"message": "You hit your usage limit."}}}}); continue
            if "tool" in t:
                say({"id": 900, "method": "item/tool/call", "params": {"tool": tools[0], "arguments": {"a": 1}}})
                got, more = "", ""
                while True:
                    r = hear()
                    if r.get("method") == "turn/steer": more = words(r["params"]["input"])
                    elif r.get("id") == 900: got = words(r["result"]["contentItems"]); break
                t = got + "/" + more
            say({"method": "item/agentMessage/delta", "params": {"delta": "%d: " % n}}); say({"method": "item/agentMessage/delta", "params": {"delta": t}})
            say({"method": "turn/completed", "params": {"turn": {"status": "completed"}}})
system = open(a[a.index("--system-prompt-file") + 1], encoding="utf-8").read()
def ask(m, i):
    say({"type": "control_request", "request_id": "r%d" % i, "request": {"subtype": "mcp_message", "message": {"id": i, "method": m[0], "params": m[1]}}})
def res(r): return r["response"]["response"]["mcp_response"]["result"]
hear(); ask(("tools/list", {}), 1); tools = [t["name"] for t in res(hear())["tools"]]
while True:
    q = hear()
    if q["type"] != "user": continue
    n += 1; t = words(q["message"]["content"])
    if "limit" in t: say({"type": "result", "is_error": True, "result": "You've reached your usage limit"}); continue
    if "gone" in t: sys.stderr.write("Please run /login\n"); sys.exit(1)
    if "two tools" in t:
        ask(("tools/call", {"name": tools[0], "arguments": {"a": 1}}), 7); ask(("tools/call", {"name": tools[0], "arguments": {"a": 2}}), 8)
        t = "+".join(res(hear())["content"][0]["text"] for _ in (1, 2))
    elif "tool" in t:
        ask(("tools/call", {"name": tools[0], "arguments": {"a": 1}}), 9)
        r = hear(); more = ""
        if r["type"] == "user": more = words(r["message"]["content"]); r = hear()
        t = " ".join(p.get("text", p["type"]) for p in res(r)["content"]) + "/" + more
    if "who" in t: t = system
    say({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": "%d: " % n}}}); say({"type": "stream_event", "event": {"delta": {"type": "text_delta", "text": t}}})
    say({"type": "result", "is_error": False, "result": t})
"#;
    fn stand_in() {
        STAND_IN.get_or_init(|| {
            let d = std::env::temp_dir().join(format!("ronin-login-{}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("program.py"), PROGRAM).unwrap();
            // As npm lays its programs down.
            let (n, t) = if cfg!(windows) { ("program.cmd", "@python \"%~dp0program.py\" %*\r\n") } else { ("program", "#!/bin/sh\nexec python3 \"$(dirname \"$0\")/program.py\" \"$@\"\n") };
            std::fs::write(d.join(n), t).unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(d.join(n), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            d.join(n)
        });
    }
    struct Talk(Wire, Mind, Vec<Value>);
    impl Talk {
        fn new(w: Who) -> Talk {
            stand_in();
            Talk(Wire::new(Stop::default(), Box::new(|_| None), true), w.mind(&[]), vec![])
        }
        fn go(&mut self, m: Value, quiet: bool) -> Result<Reply, Trouble> {
            self.2.push(m);
            let mut heard = String::new();
            let a = Ask { system: "You are \"the\" one.\nBe kind.", talk: &self.2, tools: &[&crate::wire::READY], quiet, words: 100, effort: "none", patience: 0, ponder: 0.0 };
            let r = self.0.say(&self.1, &a, &mut |c| heard += c)?;
            assert_eq!(heard, r.text);
            let mut m = json!({"role": "assistant", "content": r.text});
            if !r.calls.is_empty() {
                m["tool_calls"] = r.calls.iter().map(|c| json!({"id": c.id, "function": {"name": c.name, "arguments": c.args}})).collect();
            }
            self.2.push(m);
            Ok(r)
        }
        fn ask(&mut self, t: &str) -> Result<Reply, Trouble> {
            self.go(json!({"role": "user", "content": t}), false)
        }
        fn result(&mut self, r: &Reply, t: &str) -> Value {
            json!({"role": "tool", "tool_call_id": r.calls[0].id, "content": t})
        }
    }
    #[test]
    fn a_pasted_code_reaches_the_program() {
        let mut c = Command::new("python3");
        if cfg!(windows) {
            c = Command::new("python");
        }
        c.args(["-c", "print('ready', flush=True); print('got ' + input())"]);
        let (tx, rx) = channel();
        let r = ask(c, Duration::from_secs(20), &Stop::default(), Some(&rx), &mut |l| {
            if l == "ready" {
                tx.send("ab#cd".to_string()).unwrap()
            }
        });
        assert_eq!(r.unwrap().1, "ready\ngot ab#cd\n");
    }
    #[test]
    fn both_logins_talk_and_use_tools() {
        for w in [Claude, ChatGpt] {
            let mut t = Talk::new(w);
            assert_eq!(t.ask("hello").unwrap().text, "1: hello");
            // The same program goes on, and hears only what is new.
            assert_eq!(t.ask("again").unwrap().text, "2: again");
            let r = t.ask("use a tool").unwrap();
            assert_eq!((r.calls.len(), r.calls[0].name.as_str(), r.calls[0].args.as_str()), (1, "ready", r#"{"a":1}"#));
            let m = t.result(&r, "It rains.");
            t.2.push(m);
            assert_eq!(t.go(json!({"role": "user", "content": "in Rome"}), false).unwrap().text, "3: It rains./in Rome");
            // With the tools off it is told so, and nothing comes out.
            let r = t.go(json!({"role": "user", "content": "a tool"}), true).unwrap();
            assert!(r.calls.is_empty() && r.text.contains("tools are off"), "{r:?}");
            // The talk was changed behind its back, so a new one begins and is told it.
            t.2 = vec![json!({"role": "user", "content": "a"}), json!({"role": "assistant", "content": "b"})];
            assert_eq!(t.ask("c").unwrap().text, "1: [Earlier in this talk]\nUser: a\nYou: b\n[New]\nc");
        }
    }
    #[test]
    fn a_job_begun_elsewhere_goes_on() {
        let mut t = Talk::new(Claude);
        t.2 = vec![
            json!({"role": "user", "content": "do it"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "x", "function": {"name": "ready", "arguments": "{}"}}]}),
        ];
        assert_eq!(t.go(json!({"role": "tool", "tool_call_id": "x", "content": "Done."}), false).unwrap().text, "1: [Earlier in this talk]\nUser: do it\n(You used ready {})\n(Result: Done.)\n[New]\nGo on with this job from here.");
    }
    #[test]
    fn claude_can_want_two_at_once_and_sees_pictures() {
        let mut t = Talk::new(Claude);
        let r = t.ask("two tools").unwrap();
        let m = t.result(&r, "one");
        let r = t.go(m, false).unwrap();
        assert_eq!(r.calls[0].args, r#"{"a":2}"#);
        let m = t.result(&r, "two");
        assert_eq!(t.go(m, false).unwrap().text, "1: one+two");
        let r = t.ask("tool").unwrap();
        let m = t.result(&r, "Look.");
        t.2.push(m);
        assert_eq!(t.go(json!({"role": "user", "content": [{"type": "text", "text": "The picture:"}, {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,AAAA"}}]}), false).unwrap().text, "2: Look. image/The picture:");
        assert_eq!(t.ask("who").unwrap().text, "3: You are \"the\" one.\nBe kind.");
        // The instructions are gone from the disk. Those of the tests beside this one are there for a moment.
        let left = || std::fs::read_dir(config::dir()).unwrap().flatten().map(|f| f.file_name()).filter(|f| f.to_string_lossy().starts_with(&format!("words-{}-", std::process::id()))).collect::<std::collections::HashSet<_>>();
        let first = left();
        let t0 = Instant::now();
        while !first.is_disjoint(&left()) {
            assert!(t0.elapsed().as_secs() < 20, "They stayed.");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    #[test]
    fn refusals_let_the_next_one_in() {
        let mut t = Talk::new(Claude);
        for (ask, say) in [("limit", "reached the limit"), ("gone", "signed out")] {
            let e = t.ask(ask).unwrap_err();
            assert!(e.pass_on() && e.say().contains(say), "{e:?}");
            t.2.clear();
        }
        let mut t = Talk::new(ChatGpt);
        for (ask, say) in [("limit", "reached the limit"), ("own shell", "tool of its own")] {
            let e = t.ask(ask).unwrap_err();
            assert!(e.pass_on() && e.say().contains(say), "{e:?}");
            t.2.clear();
        }
        assert_eq!(signed_in(&Claude.mind(&[])).unwrap(), (true, "me@example.com, pro".into()));
        assert!(!signed_in(&ChatGpt.mind(&[])).unwrap().0);
    }
    #[test]
    fn a_stop_is_quick() {
        let mut t = Talk::new(Claude);
        let r = t.ask("tool").unwrap();
        t.0.stop.store(true, SeqCst);
        let (m, t0) = (t.result(&r, "x"), Instant::now());
        assert!(matches!(t.go(m, false), Err(Trouble::Stopped)) && t0.elapsed().as_secs() < 3);
    }
    #[test]
    fn a_second_account_has_its_own_place() {
        let a = Claude.mind(&[]);
        let b = Claude.mind(std::slice::from_ref(&a));
        let c = ChatGpt.mind(&[a.clone(), b.clone()]);
        assert_eq!((a.name.as_str(), b.name.as_str(), c.name.as_str()), ("Claude", "Claude 2", "ChatGPT"));
        assert!(folder(&a).is_none() && folder(&c).is_none() && folder(&b).unwrap().starts_with(homes()));
        assert!(!crate::quirks::mine(&a) && !crate::quirks::mine(&b));
        let l = config::Config::from(&json!({"minds": [{"name": b.name, "url": b.url, "model": b.model, "kind": b.kind}, {"name": c.name, "url": c.url, "model": "", "kind": c.kind}]}));
        assert_eq!(l.minds, [b, c]);
    }
}
