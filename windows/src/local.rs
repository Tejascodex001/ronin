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
pub const URL: &str = "http://127.0.0.1/ronin";
/// Quiet for so long, and its memory goes back to the rest of the computer.
const QUIET: u64 = 600;
pub const BUILD: &str = "b13747";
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
    beside("brain")
}
/// A folder for what is large and stays on this computer.
pub fn beside(name: &str) -> PathBuf {
    if let Some(t) = crate::config::trial() {
        return t.join(name);
    }
    match std::env::var_os("LOCALAPPDATA") {
        Some(a) if cfg!(windows) => PathBuf::from(a).join("Ronin").join(name),
        _ => crate::config::dir().join(name),
    }
}
fn engine() -> PathBuf {
    dir().join(format!("engine-{BUILD}"))
}
pub fn server() -> PathBuf {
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
// The packed 2B server uses about 2 GiB resident, half a GiB more than the lean one, which answered as fast on a
// PC with two threads (bench/lowend.py). So up to 8 GiB he is always lean; above, when less than 3 GiB are free.
fn thrifty(total: u64, free: u64) -> bool {
    total != 0 && (total <= 8 * GB || free < 3 * GB)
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
    Mind { name: "This PC".into(), url: URL.into(), model: kind().unwrap_or(&KINDS[1]).model.into(), kind: "openai".into(), ..Default::default() }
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
// The installer, remover and server all share the same files, even across instances.
fn exclusive() -> Res<std::fs::File> {
    std::fs::create_dir_all(dir()).map_err(|e| format!("I can't make the folder for it: {e}"))?;
    let lock = std::fs::File::options().create(true).write(true).truncate(false)
        .open(dir().with_extension("lock")).map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| "Another Ronin is using the brain on this PC.")?;
    Ok(lock)
}
/// Fetches what is missing and gets it ready. What is here already is not fetched again.
pub fn get(stop: &Stop, tell: &mut dyn FnMut(String)) -> Res<()> {
    let k = kind().ok_or("This PC has too little memory for a brain of its own (it needs 4 GB).")?;
    if !engine_here() {
        tell("Getting the engine".into());
        get_engine(stop)?;
    }
    let _lock = exclusive()?;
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
pub fn engine_here() -> bool {
    server().is_file()
}
/// The program that runs model files: for the brain here, and for the quick model.
pub fn get_engine(stop: &Stop) -> Res<()> {
    if !engine_here() {
        let _lock = exclusive()?;
        unpack(&ENGINE, &engine(), stop)?;
    }
    Ok(())
}
pub fn unpack(from: &fetch::File, to: &std::path::Path, stop: &Stop) -> Res<()> {
    let (zip, new) = (to.with_extension("zip"), to.with_extension("new"));
    fetch::get(from, &zip, stop, &mut |_| {})?;
    let _ = std::fs::remove_dir_all(&new);
    // Every file for a processor stays: the engine picks the one that suits this computer.
    fetch::unzip(&zip, &new, &|n| {
        let n = n.to_lowercase();
        n == "llama-server.exe" || n.starts_with("license") || n.ends_with(".dll") && !["llama-cli", "llama-bench", "llama-batched", "llama-perplexity", "llama-quantize", "llama-completion", "llama-fit", "ggml-rpc"].iter().any(|x| n.starts_with(x))
    })?;
    let _ = std::fs::remove_dir_all(to);
    std::fs::rename(&new, to).map_err(|e| format!("I can't put the engine in its place: {e}"))?;
    let _ = std::fs::remove_file(&zip);
    Ok(())
}
/// Takes all of it off the computer.
pub fn remove() -> Res<()> {
    end();
    if !dir().try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let _lock = exclusive()?;
    // The engine stays when the quick model needs it.
    let c = crate::config::Config::load().small;
    if crate::sense::here() || c.from == "file" {
        for k in &KINDS {
            match std::fs::remove_file(k.path()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("I can't remove all of it: {e}")),
                _ => {}
            }
        }
        let _ = std::fs::remove_dir_all(dir().join("read"));
        return Ok(());
    }
    match std::fs::remove_dir_all(dir()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("I can't remove all of it: {e}")),
        _ => Ok(()),
    }
}

struct Live {
    served: Served,
    _lock: std::fs::File,
    url: String,
    key: String,
    used: Instant,
    /// What the server has read and still knows: a mark for the tools, then one for each message.
    held: Vec<u64>,
}
// The server has one slot. Preparing it and reading its answer are one operation.
pub(crate) static SLOT: Mutex<()> = Mutex::new(());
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
pub(crate) fn secret() -> String {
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
            // Only publish a complete slot. A crash during save leaves an ignored temporary file.
            let temp = format!("{name}.part");
            let saved = self.post(a, "/slots/0?action=save", &json!({"filename": temp}));
            if saved.is_ok_and(|r| r["n_saved"].as_u64() > Some(0)
                && std::fs::metadata(d.join(&temp)).is_ok_and(|f| f.len() > 0 && Some(f.len()) == r["n_written"].as_u64())) {
                let _ = std::fs::rename(d.join(&temp), d.join(name));
            }
            let _ = std::fs::remove_file(d.join(temp));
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
    if stop.load(SeqCst) {
        return Err(Trouble::Stopped);
    }
    if g.as_mut().is_some_and(|l| !l.served.alive()) {
        *g = None;
    }
    let a = wire::agent(stop, 0);
    if g.is_none() {
        *g = Some(start(stop, &a, tell)?);
        watch(g.as_ref().unwrap().key.clone());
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
    let Ok(_slot) = SLOT.try_lock() else { return };
    if door(stop, None, &|_| {}).is_err() {
        return;
    }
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
/// How the sums are shared out on this computer. Reading is sums, so every core helps. Writing waits for the memory, and one core that is
/// busy elsewhere holds up all others: on a computer with much to do, four wrote 14 times as fast as eight.
pub fn sums() -> Vec<String> {
    let pc = crate::pc::now();
    let cores = pc.cores.clamp(1, 8);
    let mut l: Vec<String> = ["--device", "none", "-ngl", "0", "-t", &cores.min(4).to_string(), "-tb", &cores.to_string()].map(String::from).into();
    if thrifty(pc.memory, pc.free) {
        l.push("--no-repack".into());
    }
    l
}
fn start(stop: &Stop, a: &ureq::Agent, tell: &dyn Fn(&str)) -> Result<Live, Trouble> {
    if !installed() {
        return Err(gone("The brain on this PC isn't here yet. Get it in Settings."));
    }
    let _lock = exclusive().map_err(gone)?;
    let k = kind().ok_or_else(|| gone("The brain on this PC isn't here yet. Get it in Settings."))?;
    tell("Waking up the brain on this PC");
    let read = dir().join("read");
    let _ = std::fs::create_dir_all(&read);
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| gone(format!("The brain on this PC found no free port: {e}")))?.port();
    let (url, key) = (format!("http://127.0.0.1:{port}/v1"), secret());
    let port_text = port.to_string();
    let (model, slots) = (k.path().to_string_lossy().into_owned(), read.to_string_lossy().into_owned());
    let mut args: Vec<String> = [
        "-m", &model, "-a", k.model, "--host", "127.0.0.1", "--port", &port_text, "-c", ROOM, "-np", "1",
        // Small bites, so a stop is heard soon; few snapshots, no second store in memory.
        "-ub", "256", "-ctxcp", "4", "-cram", "0", "--no-ui", "--reasoning", "off", "--offline", "--slot-save-path", &slots,
    ].map(String::from).into();
    args.extend(sums());
    if let Some(x) = std::env::var("RONIN_BRAIN_ARGS").ok().filter(|_| crate::config::testing()) {
        args.extend(x.split_whitespace().map(String::from));
    }
    let served = Served::start(&server(), &args, &[("LLAMA_API_KEY", &key)]).map_err(gone)?;
    let mut l = Live { served, _lock, url, key, used: Instant::now(), held: vec![] };
    let t = Instant::now();
    let health = l.url.replace("/v1", "/health");
    loop {
        if stop.load(SeqCst) {
            return Err(Trouble::Stopped);
        }
        if a.get(&health).config().timeout_global(Some(Duration::from_secs(5))).build().call().is_ok_and(|r| r.status().is_success()) {
            if !l.served.listens(port) {
                return Err(gone("Another program answered on the local brain’s port. Try again."));
            }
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
fn watch(key: String) {
    let quiet = std::env::var("RONIN_QUIET").ok().filter(|_| crate::config::testing()).and_then(|q| q.parse().ok()).unwrap_or(QUIET);
    let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || loop {
        std::thread::sleep(Duration::from_secs(quiet.clamp(1, 30)));
        let Ok(_slot) = SLOT.try_lock() else { continue };
        let Ok(mut g) = LIVE.lock() else { return };
        let Some(l) = g.as_mut() else { return };
        if l.key != key {
            return;
        }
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
    fn memory_limits() {
        for (total, always, known) in [(0, false, false), (1, true, true), (8 * GB - 1, true, true),
            (8 * GB, true, true), (8 * GB + 1, false, true), (u64::MAX, false, true)] {
            for (free, low) in [(0, true), (3 * GB - 1, true), (3 * GB, false), (3 * GB + 1, false), (u64::MAX, false)] {
                assert_eq!(thrifty(total, free), always || known && low, "{total} {free}");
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

#[test]
fn review_stopped_before_start() {
    let stop = Stop::default();
    stop.store(true, SeqCst);
    assert!(matches!(door(&stop, None, &|_| {}), Err(Trouble::Stopped)));
}

#[test]
fn review_saved_state() {
    use std::io::{BufRead, BufReader, Write};
    // Give this test its own trial directory without changing the environment of other tests.
    if std::env::var_os("RONIN_TEST_SLOTS").is_none() {
        let root = std::env::temp_dir().join(format!("ronin-slots-{}", secret()));
        std::fs::create_dir(&root).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "local::review_saved_state", "--nocapture"])
            .env("RONIN_TEST_SLOTS", "1").env("RONIN_TRIAL", &root)
            .env_remove("ALL_PROXY").env_remove("all_proxy").env_remove("http_proxy").env_remove("HTTP_PROXY")
            .env("NO_PROXY", "*").status().unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(status.success());
        return;
    }
    assert!(crate::config::trial().is_some_and(|d| d.parent() == Some(std::env::temp_dir().as_path()) && d.file_name().unwrap().to_string_lossy().starts_with("ronin-slots-")));
    let d = dir().join("read");
    std::fs::create_dir_all(&d).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let folder = d.clone();
    let server = std::thread::spawn(move || {
        for body in [r#"{"prompt":"prefixQQRONINQQ"}"#, "{}", "{"] {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut reader = BufReader::new(&stream);
            let mut length = 0;
            for line in reader.by_ref().lines().map(Result::unwrap) {
                if line.is_empty() { break; }
                if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                    length = n.parse().unwrap();
                }
            }
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            if let Some(name) = request["filename"].as_str() {
                std::fs::write(folder.join(name), b"partial").unwrap();
            }
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let served = Served::start(&std::env::current_exe().unwrap(), &["--help".into()], &[]).unwrap();
    let _lock = exclusive().unwrap();
    let mut live = Live { served, _lock, url, key: secret(), used: Instant::now(), held: vec![] };
    live.instructions(&wire::agent(&Stop::default(), 0), &json!({}), &[], &|_| {}).unwrap();
    server.join().unwrap();
    assert!(exclusive().is_err());
    assert!(remove().is_err(), "a second process can remove a running engine");
    assert_eq!(std::fs::read_dir(d).unwrap().count(), 0);
}

#[test]
fn review_wrong_process() {
    // A healthy reply from a different listener cannot establish ownership of the port.
    let mut served = Served::start(&std::env::current_exe().unwrap(), &["--help".into()], &[]).unwrap();
    let start = Instant::now();
    while served.alive() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!served.listens(1234));
}
