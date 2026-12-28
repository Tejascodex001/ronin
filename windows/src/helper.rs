//! One program with one model in it, for the quick model and for the sharp eyes. Only this PC can talk to it, and after some quiet minutes it ends and gives its memory back.
use crate::{desk::Res, local, served::Served, wire::{self, Stop}};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering::SeqCst, Mutex, MutexGuard};
use std::time::{Duration, Instant};

struct Live {
    served: Served,
    file: PathBuf,
    port: u16,
    key: String,
    used: Instant,
    up: bool,
}
pub struct Helper {
    live: Mutex<Option<Live>>,
    /// So many seconds without a question.
    quiet: u64,
}
impl Helper {
    pub const fn new(quiet: u64) -> Helper {
        Helper { live: Mutex::new(None), quiet }
    }
    fn live(&self) -> MutexGuard<'_, Option<Live>> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn quit(&self) {
        *self.live() = None;
    }
    pub fn on(&self) -> bool {
        self.live().as_mut().is_some_and(|l| l.served.alive())
    }
    pub fn start(&'static self, exe: &Path, f: &Path, more: Vec<String>) -> Res<()> {
        let mut g = self.live();
        if let Some(l) = g.as_mut().filter(|l| l.file == *f) {
            if l.served.alive() {
                l.used = Instant::now();
                return Ok(());
            }
        }
        *g = None;
        let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
        let key = local::secret();
        let mut a: Vec<String> = ["-m", &f.to_string_lossy(), "--host", "127.0.0.1", "--port", &port.to_string(), "-np", "1", "--offline", "--no-ui", "--no-slots"].map(String::from).into();
        a.extend(more);
        let served = Served::start(exe, &a, &[("LLAMA_API_KEY", &key)])?;
        *g = Some(Live { served, file: f.into(), port, key: key.clone(), used: Instant::now(), up: false });
        let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || loop {
            std::thread::sleep(Duration::from_secs(20));
            let mut g = self.live();
            match g.as_ref() {
                Some(l) if l.key == key && l.used.elapsed().as_secs() < self.quiet => {}
                Some(l) if l.key == key => {
                    *g = None;
                    return;
                }
                _ => return,
            }
        });
        Ok(())
    }
    pub fn awake(&self, wait: f64, stop: &Stop) -> bool {
        let t = Instant::now();
        loop {
            let (port, key) = {
                let mut g = self.live();
                let Some(l) = g.as_mut() else { return false };
                if l.up {
                    return true;
                }
                if !l.served.alive() {
                    return false;
                }
                (l.port, l.key.clone())
            };
            if post(&format!("http://127.0.0.1:{port}/health"), None, &key, 1.0, stop).1["status"] == "ok" {
                let mut g = self.live();
                let Some(l) = g.as_mut().filter(|l| l.key == key) else { return false };
                // Another program could have taken the port.
                l.up = l.served.listens(port);
                return l.up;
            }
            if t.elapsed().as_secs_f64() > wait || stop.load(SeqCst) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    pub fn send(&self, path: &str, b: Option<&Value>, wait: f64, stop: &Stop) -> (u16, Value) {
        let used = || {
            self.live().as_mut().map(|l| {
                l.used = Instant::now();
                (l.port, l.key.clone())
            })
        };
        let Some((port, key)) = used() else { return (0, Value::Null) };
        let r = post(&format!("http://127.0.0.1:{port}{path}"), b, &key, wait, stop);
        used();
        r
    }
}
/// 0 instead of a number: no answer came.
pub fn post(to: &str, b: Option<&Value>, key: &str, wait: f64, stop: &Stop) -> (u16, Value) {
    let a = wire::agent(stop, 0);
    let (auth, wait) = (format!("Bearer {key}"), Some(Duration::from_secs_f64(wait)));
    let r = match b {
        Some(b) => {
            let q = a.post(to).header("content-type", "application/json");
            if key.is_empty() { q } else { q.header("authorization", auth) }.config().timeout_global(wait).build().send(b.to_string())
        }
        None => {
            let q = a.get(to);
            if key.is_empty() { q } else { q.header("authorization", auth) }.config().timeout_global(wait).build().call()
        }
    };
    let Ok(r) = r else { return (0, Value::Null) };
    let code = r.status().as_u16();
    let t = r.into_body().into_with_config().limit(4_000_000).read_to_string();
    t.map_or((0, Value::Null), |t| (code, serde_json::from_str(&t).unwrap_or_default()))
}
