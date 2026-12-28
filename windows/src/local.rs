//! The brain that runs on this computer: which model fits it, fetching it once, starting it only when it is needed, and ending it when it is not.
//! Reading the instructions takes such a model far longer than answering. So what it has read is kept in a file, and is back in a moment
//! after every start and whenever a new talk begins; only the new words are read.
use crate::{config::Mind, desk::Res, fetch, served::Served, wire::{self, Stop, Trouble}};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Never the real address: the port and the key are new with every start.
const URL: &str = "http://127.0.0.1/ronin";
/// Quiet for so long, and its memory goes back to the rest of the computer.
const QUIET: u64 = 600;
const BUILD: &str = "b13747";
/// Room for the instructions, a job and an answer (see SMALL in brain.rs).
const ROOM: &str = "8192";

struct Kind {
    model: &'static str,
    /// Bytes of memory and real cores the computer must have.
    needs: (u64, usize),
    file: fetch::File,
}
const GB: u64 = 1 << 30;
/// The better one first. Smaller models were tried and picked the wrong tool too often.
const KINDS: [Kind; 2] = [
    Kind {
        model: "ronin-4b",
        needs: (11 * GB, 4),
        file: fetch::File {
            url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
            size: 2_740_937_888,
            sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        },
    },
    Kind {
        model: "ronin-2b",
        needs: (7 * GB / 2, 1),
        file: fetch::File {
            url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf",
            size: 1_280_835_840,
            sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
        },
    },
];
#[cfg(not(target_arch = "aarch64"))]
const ENGINE: fetch::File = fetch::File {
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13747/llama-b13747-bin-win-cpu-x64.zip",
    size: 27_795_074,
    sha256: "35421f4353be56745c2e6465d765b7551fcab62389ef39ce38bd83eceea3e19c",
};
#[cfg(target_arch = "aarch64")]
const ENGINE: fetch::File = fetch::File {
    url: "https://github.com/ggml-org/llama.cpp/releases/download/b13747/llama-b13747-bin-win-cpu-arm64.zip",
    size: 15_617_678,
    sha256: "adb8c55b985bbaf6d78d0263281c1f30640c262a0a15384c0df8adb8f44aa971",
};

fn dir() -> PathBuf {
    if let Some(t) = crate::config::trial() {
        return t.join("brain");
    }
    match std::env::var_os("LOCALAPPDATA") {
        Some(a) if cfg!(windows) => PathBuf::from(a).join("Ronin").join("brain"),
        _ => crate::config::dir().join("brain"),
    }
}
fn engine() -> PathBuf {
    dir().join(format!("engine-{BUILD}"))
}
fn server() -> PathBuf {
    engine().join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" })
}
impl Kind {
    fn path(&self) -> PathBuf {
        dir().join(format!("{}.gguf", self.model))
    }
    fn here(&self) -> bool {
        std::fs::metadata(self.path()).is_ok_and(|m| m.len() == self.file.size)
    }
}
/// The place in KINDS of the best model this much memory and this many cores can carry.
pub(crate) fn choose(memory: u64, cores: usize) -> Option<usize> {
    KINDS.iter().position(|k| memory >= k.needs.0 && cores >= k.needs.1)
}
fn kind() -> Option<&'static Kind> {
    if let Some(k) = KINDS.iter().find(|k| k.here()) {
        return Some(k);
    }
    if let Some(w) = std::env::var("RONIN_BRAIN").ok().filter(|_| crate::config::testing()) {
        return KINDS.iter().find(|k| k.model == w);
    }
    let p = crate::pc::now();
    choose(p.memory, p.cores).map(|i| &KINDS[i])
}
pub fn mind() -> Mind {
    Mind { name: "This PC".into(), url: URL.into(), model: kind().unwrap_or(&KINDS[1]).model.into(), kind: "openai".into() }
}
pub fn ours(m: &Mind) -> bool {
    m.url == URL
}
pub fn installed() -> bool {
    server().is_file() && KINDS.iter().any(Kind::here)
}
/// What getting it would mean on this computer, or why it can't be.
pub fn offer() -> Res<String> {
    let k = kind().ok_or("This PC has too little memory for a brain of its own (it needs 4 GB).")?;
    let have = if server().is_file() { 0 } else { ENGINE.size };
    Ok(format!("{:.1} GB", (k.file.size + have) as f64 / 1e9))
}
/// Fetches what is missing and gets it ready. What is here already is not fetched again.
pub fn get(stop: &Stop, tell: &mut dyn FnMut(String)) -> Res<()> {
    let k = kind().ok_or("This PC has too little memory for a brain of its own (it needs 4 GB).")?;
    std::fs::create_dir_all(dir()).map_err(|e| format!("I can't make the folder for it: {e}"))?;
    if !server().is_file() {
        tell("Getting the engine".into());
        let (zip, new) = (dir().join("engine.zip"), dir().join("engine.new"));
        fetch::get(&ENGINE, &zip, stop, &mut |_| {})?;
        let _ = std::fs::remove_dir_all(&new);
        // Every file for a processor stays: the engine picks the one that suits this computer.
        fetch::unzip(&zip, &new, &|n| {
            let n = n.to_lowercase();
            n == "llama-server.exe" || n.starts_with("license") || n.ends_with(".dll") && !["llama-cli", "llama-bench", "llama-batched", "llama-perplexity", "llama-quantize", "llama-completion", "llama-fit", "ggml-rpc"].iter().any(|x| n.starts_with(x))
        })?;
        let _ = std::fs::remove_dir_all(engine());
        std::fs::rename(&new, engine()).map_err(|e| format!("I can't put the engine in its place: {e}"))?;
        let _ = std::fs::remove_file(&zip);
    }
    if !k.here() {
        let all = k.file.size as f64;
        let mut last = Instant::now() - Duration::from_secs(9);
        fetch::get(&k.file, &k.path(), stop, &mut |n| {
            if last.elapsed().as_millis() > 400 {
                last = Instant::now();
                tell(format!("Getting the brain: {} % of {:.1} GB", (n as f64 / all * 100.0) as u32, all / 1e9));
            }
        })?;
    }
    Ok(())
}
/// Takes all of it off the computer.
pub fn remove() -> Res<()> {
    end();
    match std::fs::remove_dir_all(dir()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("I can't remove all of it: {e}")),
        _ => Ok(()),
    }
}

struct Live {
    served: Served,
    url: String,
    key: String,
    used: Instant,
    /// What the server has read and still knows: a mark for the tools, then one for each message.
    held: Vec<u64>,
}
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

pub fn end() {
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
/// Private bytes and working set of the server, when it runs.
pub fn memory() -> Option<(u64, u64)> {
    LIVE.lock().ok()?.as_ref().map(|l| l.served.memory())
}
fn mark(v: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.to_string().hash(&mut h);
    h.finish()
}
fn marks(b: &Value) -> Vec<u64> {
    std::iter::once(mark(&b["tools"])).chain(b["messages"].as_array().into_iter().flatten().map(mark)).collect()
}
/// Whether the new question only adds to what the server knows. Then it goes on from there; otherwise it would read all of it again.
pub(crate) fn adds(held: &[u64], new: &[u64]) -> bool {
    held.len() > 1 && held.len() < new.len() && held.iter().zip(new).all(|(a, b)| a == b)
}
fn secret() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Each starts from random numbers of the system.
    (0..2).map(|_| format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish())).collect()
}
fn gone(t: impl Into<String>) -> Trouble {
    Trouble::Own(t.into())
}
impl Live {
    fn post(&self, a: &ureq::Agent, path: &str, b: &Value) -> Result<Value, Trouble> {
        let root = self.url.trim_end_matches("/v1");
        let stop = Stop::default();
        let r = a.post(format!("{root}{path}")).header("content-type", "application/json").header("authorization", format!("Bearer {}", self.key)).send(b.to_string()).map_err(|e| wire::line(&e, &stop))?;
        let ok = r.status().is_success();
        let mut t = vec![];
        r.into_body().into_reader().take(8_000_000).read_to_end(&mut t).map_err(|e| Trouble::Line("", e.to_string()))?;
        if ok { Ok(serde_json::from_slice(&t).unwrap_or_default()) } else { Err(gone(format!("The brain on this PC refused: {}", crate::text::first(&String::from_utf8_lossy(&t), 200)))) }
    }
    /// Everything the server would read before the next words of the user, as one text.
    fn before(&self, a: &ureq::Agent, b: &Value, talk: &[Value]) -> Result<String, Trouble> {
        const HERE: &str = "QQRONINQQ";
        let mut m = talk.to_vec();
        m.push(json!({"role": "user", "content": HERE}));
        let r = self.post(a, "/apply-template", &json!({"messages": m, "tools": b["tools"]}))?;
        let p = r["prompt"].as_str().unwrap_or("");
        p.rfind(HERE).map(|i| p[..i].to_string()).ok_or_else(|| gone("The brain on this PC didn't take its instructions."))
    }
    fn read(&self, a: &ureq::Agent, p: &str) -> Result<(), Trouble> {
        self.post(a, "/completion", &json!({"prompt": p, "n_predict": 0, "cache_prompt": true})).map(|_| ())
    }
    /// Puts the server where this question goes on from: at once when it only adds to the last one, otherwise from the file.
    fn settle(&mut self, a: &ureq::Agent, b: &Value, tell: &dyn Fn(&str)) -> Result<(), Trouble> {
        let new = marks(b);
        if !adds(&self.held, &new) {
            self.held.clear();
            let talk = b["messages"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            // Only our own instructions are worth a file, not a question without them.
            if talk.first().is_some_and(|m| m["role"] == "system") && b["tools"].as_array().is_some_and(|t| t.len() > 1) {
                self.instructions(a, b, &talk[..1], tell)?;
            }
        }
        self.held = new;
        Ok(())
    }
    fn instructions(&mut self, a: &ureq::Agent, b: &Value, system: &[Value], tell: &dyn Fn(&str)) -> Result<(), Trouble> {
        let p = self.before(a, b, system)?;
        let name = format!("read-{:016x}.bin", mark(&json!([p, BUILD, ROOM, kind().map(|k| k.file.sha256)])));
        let d = dir().join("read");
        if d.join(&name).is_file() {
            if self.post(a, "/slots/0?action=restore", &json!({"filename": name})).is_ok_and(|r| r["n_restored"].as_u64() > Some(0)) {
                return Ok(());
            }
            let _ = std::fs::remove_file(d.join(&name));
        }
        tell("Reading my instructions, only this once");
        self.read(a, &p)?;
        // What was read for older instructions is of no use any more.
        for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let _ = std::fs::remove_file(f.path());
        }
        // Without the file it only takes longer the next time.
        if crate::pc::now().disk_free > GB || !cfg!(windows) {
            let _ = self.post(a, "/slots/0?action=save", &json!({"filename": name}));
        }
        Ok(())
    }
}
/// The real address and key of the brain on this computer, started if need be. With a question, it is made ready for just that one.
pub fn door(stop: &Stop, ask: Option<&Value>, tell: &dyn Fn(&str)) -> Result<(String, String), Trouble> {
    // Somebody else may be starting it right now; a stop must work while waiting for that too.
    let (t, mut told) = (Instant::now(), false);
    let mut g = loop {
        match LIVE.try_lock() {
            Ok(g) => break g,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(_) if stop.load(SeqCst) => return Err(Trouble::Stopped),
            Err(_) => {
                if !told && t.elapsed().as_millis() > 400 {
                    told = true;
                    tell("The brain on this PC is still getting ready");
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    if g.as_mut().is_some_and(|l| !l.served.alive()) {
        *g = None;
    }
    let a = wire::agent(stop, 0);
    if g.is_none() {
        *g = Some(start(stop, &a, tell)?);
        watch();
    }
    let l = g.as_mut().expect("just started");
    l.used = Instant::now();
    if let Some(b) = ask {
        l.settle(&a, b, tell).map_err(|e| if stop.load(SeqCst) { Trouble::Stopped } else { e })?;
        l.used = Instant::now();
    }
    Ok((l.url.clone(), l.key.clone()))
}
/// Reads the instructions and the talk so far, while nobody waits.
pub fn warm(stop: &Stop, b: &Value) {
    let _ = door(stop, None, &|_| {});
    let Ok(mut g) = LIVE.lock() else { return };
    let (Some(l), a) = (g.as_mut(), wire::agent(stop, 0)) else { return };
    let (talk, new) = (b["messages"].as_array().cloned().unwrap_or_default(), marks(b));
    if l.held == new || l.settle(&a, b, &|_| {}).is_err() {
        return;
    }
    if talk.len() > 1 {
        l.held.clear();
        if l.before(&a, b, &talk).and_then(|p| l.read(&a, &p)).is_err() {
            return;
        }
    }
    l.held = new;
    l.used = Instant::now();
}
fn start(stop: &Stop, a: &ureq::Agent, tell: &dyn Fn(&str)) -> Result<Live, Trouble> {
    if !installed() {
        return Err(gone("The brain on this PC isn't here yet. Get it in Settings."));
    }
    let k = kind().ok_or_else(|| gone("The brain on this PC isn't here yet. Get it in Settings."))?;
    tell("Waking up the brain on this PC");
    let read = dir().join("read");
    let _ = std::fs::create_dir_all(&read);
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| gone(format!("The brain on this PC found no free port: {e}")))?.port();
    let (url, key) = (format!("http://127.0.0.1:{port}/v1"), secret());
    // Reading is sums, so every core helps. Writing waits for the memory, and one core that is busy elsewhere holds up
    // all others: on a computer with much to do, four wrote 14 times as fast as eight.
    let cores = crate::pc::now().cores.clamp(1, 8);
    let (cores, few) = (cores.to_string(), cores.min(4).to_string());
    let port = port.to_string();
    let (model, slots) = (k.path().to_string_lossy().into_owned(), read.to_string_lossy().into_owned());
    let mut args: Vec<String> = [
        "-m", &model, "-a", k.model, "--host", "127.0.0.1", "--port", &port, "--device", "none", "-ngl", "0", "-t", &few, "-tb", &cores, "-c", ROOM, "-np", "1",
        // Small bites, so a stop is heard soon; few snapshots, no second store in memory.
        "-ub", "256", "-ctxcp", "4", "-cram", "0", "--no-ui", "--reasoning", "off", "--offline", "--slot-save-path", &slots,
    ].map(String::from).into();
    if let Some(x) = std::env::var("RONIN_BRAIN_ARGS").ok().filter(|_| crate::config::testing()) {
        args.extend(x.split_whitespace().map(String::from));
    }
    let served = Served::start(&server(), &args, &[("LLAMA_API_KEY", &key)]).map_err(gone)?;
    let mut l = Live { served, url, key, used: Instant::now(), held: vec![] };
    let t = Instant::now();
    let health = l.url.replace("/v1", "/health");
    loop {
        if stop.load(SeqCst) {
            return Err(Trouble::Stopped);
        }
        if a.get(&health).config().timeout_global(Some(Duration::from_secs(5))).build().call().is_ok_and(|r| r.status().is_success()) {
            return Ok(l);
        }
        if !l.served.alive() {
            return Err(gone(format!("The brain on this PC didn't start. {}", l.served.words())));
        }
        // An old hard disk may need minutes for two gigabytes.
        if t.elapsed().as_secs() > 300 {
            return Err(gone("The brain on this PC took too long to start."));
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}
/// One thread that sleeps, only while the server runs.
fn watch() {
    let quiet = std::env::var("RONIN_QUIET").ok().filter(|_| crate::config::testing()).and_then(|q| q.parse().ok()).unwrap_or(QUIET);
    let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(quiet.clamp(1, 30)));
        let Ok(mut g) = LIVE.lock() else { return };
        let Some(l) = g.as_mut() else { return };
        if !l.served.alive() {
            *g = None;
            return;
        }
        if l.used.elapsed().as_secs() < quiet {
            continue;
        }
        let a = wire::agent(&Stop::default(), 0);
        let slots = a.get(l.url.replace("/v1", "/slots")).header("authorization", format!("Bearer {}", l.key)).config().timeout_global(Some(Duration::from_secs(5))).build().call();
        let busy = slots.ok().and_then(|r| r.into_body().read_to_string().ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some_and(|v| v.as_array().into_iter().flatten().any(|s| s["is_processing"] == true));
        if busy {
            l.used = Instant::now();
            continue;
        }
        *g = None;
        return;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// All of them: every held list and every new one over three marks, up to four long. `adds` must say yes exactly when
    /// the new one is longer and begins with the held one, and the held one has both the tools and the instructions.
    #[test]
    fn adds_is_right_for_every_short_list() {
        let mut all: Vec<Vec<u64>> = vec![vec![]];
        let mut from = 0;
        for _ in 0..4 {
            let to = all.len();
            for i in from..to {
                for x in 0..3 {
                    let mut l = all[i].clone();
                    l.push(x);
                    all.push(l);
                }
            }
            from = to;
        }
        assert_eq!(all.len(), 1 + 3 + 9 + 27 + 81);
        for h in &all {
            for n in &all {
                assert_eq!(adds(h, n), h.len() >= 2 && n.len() > h.len() && n.starts_with(h), "{h:?} {n:?}");
            }
        }
    }
    #[test]
    fn a_model_that_fits() {
        assert_eq!((choose(16 * GB, 8), choose(16 * GB, 2), choose(8 * GB, 8), choose(4 * GB, 2), choose(2 * GB, 8)), (Some(0), Some(1), Some(1), Some(1), None));
        // More memory or cores never leads to a smaller model.
        for m in 0..40u64 {
            for c in 0..12 {
                let r = |x: Option<usize>| x.map_or(9, |i| i);
                assert!(r(choose((m + 1) * GB / 2, c)) <= r(choose(m * GB / 2, c)) && r(choose(m * GB / 2, c + 1)) <= r(choose(m * GB / 2, c)));
            }
        }
        for k in &KINDS {
            assert!(k.file.size < k.needs.0 / 2 && k.file.sha256.len() == 64);
        }
    }
    #[test]
    fn stays_here() {
        let m = mind();
        assert!(ours(&m) && crate::quirks::here(&m) && crate::brain::slim(&m));
        assert_ne!(secret(), secret());
    }
}
