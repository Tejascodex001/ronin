//! The phone sees the panel and can answer only the question it saw.
use crate::engine::Order;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Condvar, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
pub(crate) mod auth;
mod http;
mod mirror;
mod net;
pub use auth::Device;
pub use mirror::{link, reach, spaced, Mirror};
pub(crate) use auth::{digest, hex, random};

pub trait Host: Send + Sync {
    fn snapshot(&self) -> Snapshot;
    fn send(&self, order: Order);
    fn pick(&self, _question: u64, _option: Option<String>) {}
}

#[derive(Default, Clone)]
pub struct Snapshot {
    pub turn: u64,
    pub you: String,
    pub reply: String,
    pub by: String,
    pub steps: Vec<String>,
    pub hits: Vec<String>,
    pub mood: String,
    pub busy: bool,
    pub locked: bool,
    pub overdrive: bool,
    pub ask: Option<(u64, String, String)>,
    pub choice: Option<Choice>,
}
#[derive(Clone)]
pub struct Choice {
    pub id: u64,
    pub title: String,
    pub detail: String,
    /// Each option has an id, a title and a note.
    pub options: Vec<(String, String, String)>,
}

pub struct Phone {
    host: Arc<dyn Host>,
    file: PathBuf,
    name: String,
    session: String,
    state: Mutex<State>,
    signal: Condvar,
    wake: UdpSocket,
    threads: Mutex<Vec<thread::JoinHandle<()>>>,
    recent: Mutex<Vec<String>>,
}
#[derive(Default)]
struct State {
    addresses: Vec<SocketAddr>,
    stopped: bool,
    lines: Vec<Arc<Line>>,
    devices: Vec<Device>,
    code: Option<auth::Code>,
    dirty: bool,
    published: u64,
    current: Value,
    past: Vec<Value>,
    version: u64,
    reset: u64,
}
struct Line {
    socket: TcpStream,
    at: SocketAddr,
    device: OnceLock<String>,
    streaming: AtomicBool,
    closed: AtomicBool,
}
impl Line {
    fn close(&self) {
        self.closed.store(true, SeqCst);
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
fn worker() -> thread::Builder {
    thread::Builder::new().stack_size(256 * 1024)
}
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
type Answer = Result<Value, (u16, &'static str)>;
fn failed(_: io::Error) -> (u16, &'static str) {
    (500, "I couldn't finish that.")
}
fn field<'a>(j: &'a Value, key: &str) -> &'a str {
    j[key].as_str().unwrap_or("")
}

impl Phone {
    pub fn start(host: Arc<dyn Host>, folder: &Path) -> Result<Arc<Self>, String> {
        Self::listen(host, folder, 47610).map_err(|e| e.to_string())
    }
    fn listen(host: Arc<dyn Host>, folder: &Path, port: u16) -> io::Result<Arc<Self>> {
        fs::create_dir_all(folder)?;
        let file = folder.join("remote.json");
        let devices = auth::load(&file)?;
        let wake = UdpSocket::bind(("127.0.0.1", 0))?;
        wake.connect(wake.local_addr()?)?;
        let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
        let p = Arc::new(Self {
            host,
            file,
            name,
            session: hex(&random::<16>()?),
            wake,
            state: Mutex::new(State { devices, dirty: true, ..State::default() }),
            signal: Condvar::new(),
            threads: Mutex::default(),
            recent: Mutex::default(),
        });
        let listener = net::start(p.clone(), port)?;
        lock(&p.threads).push(listener);
        let me = p.clone();
        match worker().spawn(move || me.publish()) {
            Ok(t) => lock(&p.threads).push(t),
            Err(e) => {
                p.stop();
                return Err(e);
            }
        }
        Ok(p)
    }
    pub fn addresses(&self) -> Vec<SocketAddr> {
        lock(&self.state).addresses.clone()
    }
    pub fn changed(&self) {
        let mut s = lock(&self.state);
        if !s.dirty {
            s.dirty = true;
            self.signal.notify_all();
        }
    }
    pub fn clear(&self) {
        let mut s = lock(&self.state);
        s.reset += 1;
        s.current = Value::Null;
        s.past.clear();
        s.dirty = true;
        self.signal.notify_all();
    }
    pub fn stop(&self) {
        {
            let mut s = lock(&self.state);
            s.stopped = true;
            s.code = None;
            for l in &s.lines {
                l.close();
            }
            self.signal.notify_all();
        }
        let _ = self.wake.send(&[1]);
        for t in lock(&self.threads).drain(..) {
            let _ = t.join();
        }
        lock(&self.state).addresses.clear();
    }
    fn take(self: &Arc<Self>, c: TcpStream, at: SocketAddr) {
        let mut s = lock(&self.state);
        if s.stopped || s.lines.len() >= 40 {
            return;
        }
        let line =
            Arc::new(Line { socket: c, at, closed: AtomicBool::new(false), device: OnceLock::new(), streaming: AtomicBool::new(false) });
        s.lines.push(line.clone());
        let p = self.clone();
        if worker()
            .spawn(move || {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.serve(&line)));
                lock(&p.state).lines.retain(|l| !Arc::ptr_eq(l, &line));
            })
            .is_err()
        {
            s.lines.pop();
        }
    }
    fn question(&self, id: u64) -> String {
        format!("{}-{id}", self.session)
    }
    fn act(&self, line: &Line, device: &str, j: &Value) -> Answer {
        let bad = (400, "That isn't a message I know.");
        let old = (409, "That question is gone. Look at what he asks now.");
        let key = field(j, "key");
        if !(8..=64).contains(&key.chars().count()) {
            return Err(bad);
        }
        let key = format!("{device}{key}");
        let mut recent = lock(&self.recent);
        if recent.contains(&key) {
            return Ok(json!({}));
        }
        let action = field(j, "do");
        let about = field(j, "about");
        let view = if action == "stop" { Snapshot::default() } else { self.host.snapshot() };
        let open = view.ask.as_ref().map(|a| a.0).or_else(|| view.choice.as_ref().map(|c| c.id));
        if line.closed.load(SeqCst) {
            return Err((401, "This phone isn't connected any more."));
        }
        match action {
            "say" => {
                let t = field(j, "text").trim();
                if t.is_empty() {
                    return Err((400, "There was no text."));
                }
                if t.chars().count() > 8000 {
                    return Err((400, "That is too long. 8000 letters at most."));
                }
                if open.is_some_and(|id| self.question(id) != about) {
                    return Err(old);
                }
                self.host.send(Order::Ask(t.into()));
            }
            "stop" => self.host.send(Order::Stop),
            "yes" | "no" => {
                let (id, _, _) = view.ask.ok_or(old)?;
                if self.question(id) != about {
                    return Err(old);
                }
                self.host.send(Order::Reply { id, yes: action == "yes" });
            }
            "pick" => {
                let c = view.choice.ok_or(old)?;
                if self.question(c.id) != about {
                    return Err(old);
                }
                let id = j["id"].as_str();
                if id.is_some_and(|x| !c.options.iter().any(|o| o.0 == x)) {
                    return Err((400, "That isn't in the list."));
                }
                self.host.pick(c.id, id.map(str::to_owned));
            }
            _ => return Err(bad),
        }
        recent.push(key);
        if recent.len() > 200 {
            recent.drain(..100);
        }
        self.changed();
        Ok(json!({}))
    }

    fn render(&self, v: Snapshot) -> Value {
        let mut reply: String = v.reply.chars().take(20_000).collect();
        if !v.busy && !v.you.is_empty() && reply.is_empty() && v.hits.is_empty() {
            reply = "Stopped.".into();
        }
        let steps: Vec<String> = v.steps.iter().skip(v.steps.len().saturating_sub(30)).map(|s| s.chars().take(200).collect()).collect();
        let now = json!({"n":v.turn,"you":v.you,"reply":reply,"by":v.by,"steps":steps,"hits":&v.hits[..v.hits.len().min(8)]});
        let mut j = json!({"now":now,"mood":v.mood,"busy":v.busy,"locked":v.locked,"overdrive":v.overdrive});
        if let Some((id, title, mut detail)) = v.ask {
            let n = detail.chars().count();
            if n > 6000 {
                detail = format!(
                    "{}…\n\n({} more characters. Read the rest on the computer before you say Yes.)",
                    detail.chars().take(6000).collect::<String>(),
                    n - 6000
                );
            }
            j["ask"] = json!({"id":self.question(id),"title":title,"detail":detail});
        }
        if let Some(c) = v.choice {
            let options: Vec<_> = c.options.iter().take(80).map(|(id, t, n)| json!({"id":id,"title":t,"note":n})).collect();
            j["choice"] = json!({"id":self.question(c.id),"title":c.title,"detail":c.detail,"options":options});
        }
        j
    }
    fn publish(&self) {
        let mut s = lock(&self.state);
        loop {
            s = self.signal.wait_while(s, |s| !s.stopped && !s.dirty).unwrap_or_else(|e| e.into_inner());
            if s.stopped {
                return;
            }
            s.dirty = false;
            let reset = s.reset;
            drop(s);
            let view = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.render(self.host.snapshot())));
            s = lock(&self.state);
            if s.reset != reset {
                continue;
            }
            s.published += 1;
            self.signal.notify_all();
            if let Ok(j) = view {
                if s.current != j {
                    let old = std::mem::replace(&mut s.current, j);
                    if old.is_null() {
                        s.reset += 1;
                    }
                    if old["now"]["n"].as_u64().unwrap_or(0) > 0 && old["now"]["n"] != s.current["now"]["n"] {
                        s.past.push(old["now"].clone());
                        if s.past.len() > 20 {
                            s.past.remove(0);
                        }
                    }
                    s.version += 1;
                }
            }
            s = self.signal.wait_timeout_while(s, Duration::from_millis(120), |s| !s.stopped).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
    fn events(&self, l: &Line, after: u64) -> io::Result<()> {
        let mut c = &l.socket;
        write!(c, "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\n{}Connection: close\r\n\r\n", http::SAFE)?;
        let (mut version, mut reset) = (0, 0);
        loop {
            let (s, _) = self
                .signal
                .wait_timeout_while(lock(&self.state), Duration::from_secs(15), |s| {
                    !l.closed.load(SeqCst) && (s.version == version || s.current.is_null() || s.published == after)
                })
                .unwrap_or_else(|e| e.into_inner());
            if l.closed.load(SeqCst) {
                return Ok(());
            }
            if version == s.version || s.current.is_null() {
                drop(s);
                c.write_all(b"\n")?;
                continue;
            }
            let mut j = s.current.clone();
            if reset != s.reset {
                j["past"] = json!(s.past);
                j["mac"] = json!(self.name);
            }
            (version, reset) = (s.version, s.reset);
            drop(s);
            let mut data = serde_json::to_vec(&j)?;
            data.push(10);
            c.write_all(&data)?;
        }
    }
}

#[cfg(test)]
mod tests;
