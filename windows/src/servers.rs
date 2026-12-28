//! Servers on this PC for trying out websites and apps. Only this PC can reach them unless you say otherwise, and they end with a stop, the talk or Ronin.
use crate::commands::{begin, drain, shell, Tree};
use crate::guard::{self, Verdict};
use crate::text::{groups, has, last, swap, Args};
use crate::tools::{failed, Hands, NO};
use crate::wire::Stop;
use crate::{config, paths};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

struct One {
    command: String,
    folder: PathBuf,
    /// You said that others may reach it.
    network: bool,
    ports: Mutex<Vec<u16>>,
    child: Mutex<Child>,
    tree: Tree,
    log: Arc<Mutex<Vec<u8>>>,
    /// It let others in without a Yes.
    over: AtomicBool,
    /// The job that started it.
    owner: Stop,
}
static ALL: Mutex<Vec<Arc<One>>> = Mutex::new(vec![]);
fn all() -> std::sync::MutexGuard<'static, Vec<Arc<One>>> {
    ALL.lock().unwrap_or_else(|e| e.into_inner())
}
impl One {
    /// What it started counts too: npm may be gone while the server runs.
    fn alive(&self) -> bool {
        matches!(self.child.lock().unwrap().try_wait(), Ok(None)) || self.tree.alive()
    }
    fn code(&self) -> String {
        self.child.lock().unwrap().try_wait().ok().flatten().and_then(|s| s.code()).map_or("unknown".into(), |c| c.to_string())
    }
    fn place(&self) -> String {
        let l: Vec<_> = self.ports.lock().unwrap().iter().map(|p| format!("http://localhost:{p}")).collect();
        if l.is_empty() { String::new() } else { format!(" at {}", l.join(" and ")) }
    }
    fn tail(&self, n: usize) -> String {
        let t = String::from_utf8_lossy(&self.log.lock().unwrap()).replace("\r\n", "\n");
        let t = swap(&t, r"\x1B\[[0-9;?]*[A-Za-z]", "");
        if t.trim().is_empty() { "(It printed nothing.)".into() } else { last(t.trim(), n).to_string() }
    }
    /// Asks the system which ports it really has open, and to whom.
    fn look(&self) {
        let open = self.tree.listens();
        if !self.network && open.iter().any(|p| !p.1) {
            self.over.store(true, SeqCst);
            return;
        }
        let said: Option<u16> = groups(&self.tail(8000), r"(?:localhost|127\.0\.0\.1|\[::1?\]):(\d{2,5})").and_then(|g| g[1].parse().ok());
        if !open.is_empty() {
            let mut l: Vec<u16> = open.iter().map(|p| p.0).collect();
            l.sort_unstable_by_key(|p| (Some(*p) != said, *p));
            l.dedup();
            *self.ports.lock().unwrap() = l;
        }
    }
    fn end(self: &Arc<Self>) {
        self.tree.end();
        let mut c = self.child.lock().unwrap();
        let _ = c.kill();
        let _ = c.wait();
        drop(c);
        // Windows ends what the command started a moment later, and until then its port is still open.
        for _ in 0..40 {
            if !self.tree.alive() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        all().retain(|s| !Arc::ptr_eq(s, self));
    }
}
/// Commands everybody uses to start a server.
pub fn starts(c: &str) -> bool {
    const AT: &str = r"(?:^|[;&|(]|\b(?:npx|bunx|exec|env|time|nohup|start)\s(?:-\S+\s+)*)\s*(?:\w+=\S*\s+)*";
    has(c, &format!(r"{AT}(?:(?:npm|pnpm|yarn|bun)(?:\.cmd)?\s+(?:run\s+)?(?:dev|start|serve|preview)\b|(?:next|nuxt|astro|remix|gatsby|vercel|netlify)\s+(?:dev|start|develop)\b|vite(?:\s+(?:dev|serve|preview|-\S+))*\s*(?:$|[;&|])|(?:serve|http-server|live-server|json-server|uvicorn|gunicorn|hypercorn|waitress-serve)\s|(?:serve|http-server|live-server)\s*$|flask\b.*\brun\b|(?:rails|jekyll|hugo|ng)\s+(?:s|serve|server)\b|streamlit\s+run\b|dotnet\s+watch\b|php\s+(?:-\S+\s+)*-S\b)"))
        || has(c, r"\bpy(?:thon)?[\d.]*(?:\.exe)?\s+(?:-[\w.]+\s+)*(?:-m\s*http\.server|-m\s*(?:uvicorn|flask)\b|\S*manage\.py\s+runserver)")
}
pub fn none() -> bool {
    all().is_empty()
}
/// Is this a page of a server that runs here for him?
pub fn mine(u: &Url) -> bool {
    let p = u.port_or_known_default().unwrap_or(80);
    ["localhost", "127.0.0.1", "[::1]"].contains(&u.host_str().unwrap_or("")) && all().iter().any(|s| s.ports.lock().unwrap().contains(&p))
}
/// Ends the servers of one job, or all of them.
pub fn end(of: Option<&Stop>) {
    let l: Vec<_> = all().iter().filter(|s| of.is_none_or(|o| Arc::ptr_eq(o, &s.owner))).cloned().collect();
    l.iter().for_each(One::end);
}
pub fn server(h: &mut Hands, a: &Args) -> String {
    let port = a.int("port").and_then(|p| u16::try_from(p).ok());
    let pick = || {
        let (c, f) = (a.text("command"), Some(a.text("folder")).filter(|f| !f.is_empty()).map(|f| paths::path(&f)));
        let l = all();
        l.iter().rev().find(|s| port.is_none_or(|p| s.ports.lock().unwrap().contains(&p)) && (c.is_empty() || s.command == c) && f.as_ref().is_none_or(|f| *f == s.folder)).or(l.last().filter(|_| port.is_none())).cloned()
    };
    match a.text("action").to_lowercase().as_str() {
        "start" => start(h, a, port),
        "log" => {
            let Some(s) = pick() else { return "No server is running.".into() };
            h.front.step("Looking at the server");
            s.look();
            if s.over.load(SeqCst) {
                return wide(&s);
            }
            if s.alive() {
                return format!("Running{}: {}\n{}", s.place(), s.command, s.tail(9000));
            }
            let t = format!("It has stopped, exit code {}: {}\n{}", s.code(), s.command, s.tail(9000));
            s.end();
            t
        }
        "stop" => {
            let Some(s) = pick() else { return "No server is running.".into() };
            h.front.step("Stopping the server");
            s.end();
            format!("Stopped: {}.", s.command)
        }
        _ => failed("The action is start, log or stop.".into()),
    }
}
fn wide(s: &Arc<One>) -> String {
    s.end();
    format!("I stopped it, because it let every device on the network in. Set its host to 127.0.0.1 in the command or the code and start it again. Only if the user wants to open it on another device, give network true.\n{}", s.tail(1500))
}
fn start(h: &mut Hands, a: &Args, port: Option<u16>) -> String {
    let c = a.body("command").trim().to_string();
    let network = a.yes("network");
    if c.is_empty() {
        return failed("Give the command that starts the server.".into());
    }
    let dir = paths::path(&a.text("folder"));
    if a.text("folder").is_empty() || !dir.is_dir() || dir == paths::home() {
        return failed("Give the project's folder.".into());
    }
    all().retain(|s| s.alive());
    let old = all().iter().rev().find(|s| s.command == c && s.folder == dir && s.network == network).cloned();
    if let Some(s) = old {
        s.look();
        return format!("It is already running{}. Stop it first if it has to start again.", s.place());
    }
    let why = match guard::verdict(&c) {
        Verdict::Block(w) => return failed(format!("I don't run that: {w}")),
        Verdict::Ask(w) if !w.contains("opens a port") => format!("{w}\n"),
        _ => String::new(),
    };
    if !network && has(&c, r"0\.0\.0\.0|--host(?![=\s]+(?:127|localhost))|\s-H\s+0") {
        return failed("That would let other devices on the network in. Leave the host part out: only this PC needs to reach it. If the user wants to open it on another device, such as their phone, give network true.".into());
    }
    let this = format!("server {}\n{c}{}", paths::key(&dir), if network { "\nnetwork" } else { "" });
    if !h.talk.okayed.contains(&this) || !why.is_empty() {
        let t = format!("{why}{} It stops with this talk.\n\n{c}\n\nIn {}", if network { "Any device on your network could open it while it runs." } else { "Only this PC can reach it." }, paths::short(&dir));
        if !h.must(if network { "Start a server that others can reach?" } else { "Start this server?" }, &t, true) {
            return NO.into();
        }
        h.talk.okayed.insert(this);
    }
    h.front.step("Starting a server");
    let mut p = shell(&c);
    p.current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).env("BROWSER", "none").env("FORCE_COLOR", "0").env("NO_COLOR", "1");
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().starts_with("RONIN_")) {
        p.env_remove(k);
    }
    if let Some(n) = port {
        p.env("PORT", n.to_string());
    }
    if !network {
        p.envs(home());
    }
    let (mut child, tree) = match begin(&mut p) {
        Ok(c) => c,
        Err(e) => return failed(format!("It didn't start ({e}).")),
    };
    let log = Arc::new(Mutex::new(vec![]));
    drain(child.stdout.take().unwrap(), Arc::downgrade(&log));
    drain(child.stderr.take().unwrap(), Arc::downgrade(&log));
    let s = Arc::new(One { command: c, folder: dir, network, ports: Default::default(), child: Mutex::new(child), tree, log, over: Default::default(), owner: h.stop.clone() });
    all().push(s.clone());
    let (t0, most) = (Instant::now(), a.int("seconds").unwrap_or(30).clamp(5, 180) as u64);
    while t0.elapsed().as_secs() < most {
        std::thread::sleep(Duration::from_millis(250));
        if h.stop.load(SeqCst) {
            s.end();
            return "Stopped by the user.".into();
        }
        s.look();
        if s.over.load(SeqCst) {
            return wide(&s);
        }
        if !s.alive() {
            let used = has(&s.tail(9000), "EADDRINUSE|address already in use|10048|only one usage of each socket");
            let t = failed(format!("It stopped right away, exit code {}.{}\n{}", s.code(), if used { " That port is already used by another program: choose another port." } else { "" }, s.tail(6000)));
            s.end();
            return t;
        }
        if !s.ports.lock().unwrap().is_empty() {
            // A second port often comes a moment later.
            std::thread::sleep(Duration::from_millis(400));
            s.look();
            if s.over.load(SeqCst) {
                return wide(&s);
            }
            watch(&s);
            return format!("Running{}. It keeps running while you work; stop it with action stop when you are done.\n{}", s.place(), s.tail(2500));
        }
    }
    watch(&s);
    format!("It is running, but has not opened a port after {most} seconds. Look again with action log.\n{}", s.tail(5000))
}
/// It may open more later on.
fn watch(s: &Arc<One>) {
    let w = Arc::downgrade(s);
    let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(10));
        let Some(s) = w.upgrade() else { return };
        if !s.alive() {
            return;
        }
        s.look();
        if s.over.load(SeqCst) {
            return s.end();
        }
    });
}
/// Most servers let every device in unless told otherwise. These two small files make node and python stay on this PC by default.
fn home() -> Vec<(&'static str, String)> {
    const JS: &str = r#"// Ronin: a server that names no address listens on this PC only.
const net = require('net'), listen = net.Server.prototype.listen, wide = h => !h || h === '0.0.0.0' || h === '::', me = '127.0.0.1';
net.Server.prototype.listen = function (...a) {
  const f = a[0];
  if (a.length === 0) a = [0, me];
  else if (typeof f === 'function') a = [0, me, ...a];
  else if (f && typeof f === 'object') { if (f.port !== undefined && f.fd === undefined && !f._handle && wide(f.host)) a[0] = { ...f, host: me }; }
  else if (f == null || typeof f === 'number' || /^\d+$/.test(f)) { if (typeof a[1] === 'string') { if (wide(a[1])) a[1] = me; } else a.splice(1, 0, me); }
  return listen.apply(this, a);
};
"#;
    const PY: &str = r#"# Ronin: a server that names no address listens on this PC only.
import socket
_bind = socket.socket.bind
def bind(self, address):
    if isinstance(address, tuple) and self.type == socket.SOCK_STREAM and address[0] in ("", "0.0.0.0", "::"):
        address = (("::1" if self.family == socket.AF_INET6 else "127.0.0.1"),) + tuple(address[1:])
    return _bind(self, address)
socket.socket.bind = bind
"#;
    let d = config::dir().join("home");
    let _ = std::fs::create_dir_all(&d);
    for (n, t) in [("local.js", JS), ("sitecustomize.py", PY)] {
        let p = d.join(n);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(t) {
            let _ = std::fs::write(&p, t);
        }
    }
    let d = d.to_string_lossy().into_owned();
    let l = "127.0.0.1".to_string();
    // Node takes a backslash there for an escape.
    vec![("HOST", l.clone()), ("HOSTNAME", l), ("NODE_OPTIONS", format!("--require \"{}/local.js\"", d.replace('\\', "/"))), ("PYTHONPATH", d), ("PYTHONDONTWRITEBYTECODE", "1".into()), ("PYTHONUNBUFFERED", "1".into())]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_starts_a_server() {
        for c in ["npm run dev", "cd app; npm start", "npx serve .", "vite", "python -m http.server 8000", "py -3 -m http.server", "python manage.py runserver", "flask --app x run", "yarn dev", "php -S localhost:80", "dotnet watch"] {
            assert!(starts(c), "{c}");
        }
        for c in ["npm test", "npm run build", "vite build", "echo serve", "python a.py", "git commit -m 'start'", "npm install vite"] {
            assert!(!starts(c), "{c}");
        }
    }
    /// With a real one, if there is a Python.
    #[test]
    fn a_server_for_this_pc_alone() {
        use crate::fake::{TestDesk, TestShell};
        use crate::tools::{call, Front};
        struct Yes;
        impl Front for Yes {
            fn step(&self, _: &str) {}
            fn words(&self, _: &str) {}
            fn confirm(&self, t: &str, d: &str, _: bool) -> bool {
                assert!(t == "Start this server?" && d.contains("Only this PC can reach it"), "{t} {d}");
                true
            }
            fn command(&self, _: &str) -> bool {
                false
            }
        }
        let py = if cfg!(windows) { "python" } else { "python3" };
        if !std::process::Command::new(py).arg("--version").output().is_ok_and(|o| o.status.success()) {
            return;
        }
        let mut h = Hands::new(Default::default(), Arc::new(TestShell::default()), Arc::new(Yes), Default::default(), Arc::new(|_| Ok(Box::new(TestDesk::default()))));
        h.hear("try out my page");
        let d = std::env::temp_dir().join(format!("ronin-server-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("index.html"), "<title>Mine</title><p>Served here</p>").unwrap();
        let free = || std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let (p, dir) = (free(), d.to_string_lossy().into_owned());
        let c = format!("{py} -m http.server {p}");
        let mut go = |v: serde_json::Value| call(&mut h, "local_server", &Args(v));
        let r = go(serde_json::json!({"action": "start", "command": c, "folder": dir}));
        assert!(r.contains(&format!("Running at http://localhost:{p}.")), "{r}");
        let u = Url::parse(&format!("http://localhost:{p}/")).unwrap();
        assert!(mine(&u) && !mine(&Url::parse(&format!("http://example.com:{p}/")).unwrap()));
        assert!(go(serde_json::json!({"action": "start", "command": c, "folder": dir})).contains("already running"));
        assert!(go(serde_json::json!({"action": "log"})).contains("Running at"));
        // One that goes around the two small files lets everybody in, and is ended.
        let q = free();
        let r = go(serde_json::json!({"action": "start", "command": format!("{py} -I -m http.server {q}"), "folder": dir}));
        assert!(r.contains("I stopped it, because it let every device on the network in"), "{r}");
        let shut = |p: u16| (0..20).any(|_| std::net::TcpStream::connect(("127.0.0.1", p)).is_err() || { std::thread::sleep(Duration::from_millis(100)); false });
        assert!(shut(q));
        // One that breaks says why.
        let r = go(serde_json::json!({"action": "start", "command": format!("{py} -c \"raise SystemExit('no such thing')\""), "folder": dir}));
        assert!(r.contains("It stopped right away, exit code 1.") && r.contains("no such thing"), "{r}");
        let r = go(serde_json::json!({"action": "start", "command": format!("{py} -m http.server 1 --bind 0.0.0.0"), "folder": dir}));
        assert!(r.contains("let other devices on the network in"), "{r}");
        assert!(call(&mut h, "run_command", &Args(serde_json::json!({"command": c, "folder": dir}))).contains("use local_server"));
        // The end of the job by a stop is its end too.
        end(Some(&h.stop));
        assert!(!mine(&u) && shut(p));
        let _ = std::fs::remove_dir_all(d);
    }
}
