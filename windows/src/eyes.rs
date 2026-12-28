//! Finds the spot for "the brush tool in the bar on the left" in a picture of a window. Most brains see a picture but miss by a hand's width when they point; this small model is made for pointing and hits within a few pixels.
//! It runs on this PC only. It says where, never whether: every rule about what may be clicked stays in `screen`.
use crate::{desk::Res, fetch, helper::Helper, local, text::{first, swap}, trail, wire::Stop};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Holo 3.1 4B by H Company, Apache-2.0. Measured with app/bench/eyes. Pinned: another file under this name is never used.
const FILES: [(&str, fetch::File); 2] = [
    ("model.gguf", fetch::File { url: "https://huggingface.co/mradermacher/Holo-3.1-4B-GGUF/resolve/72283b3ae666b79a6408dfa69d8b38643dac7fa8/Holo-3.1-4B.Q4_K_M.gguf", size: 3_066_386_464, sha256: "cfdd26e8e9ee34de0c052ea68fb5c61dd8f34986fa3e1b631e2bab6ab1b44ac9" }),
    ("eyes.gguf", fetch::File { url: "https://huggingface.co/mradermacher/Holo-3.1-4B-GGUF/resolve/72283b3ae666b79a6408dfa69d8b38643dac7fa8/Holo-3.1-4B.mmproj-Q8_0.gguf", size: 366_895_424, sha256: "5118fd0455a94250a52ef741d5c3c836a6187e0ca18f851caf4abd746769aeac" }),
];
/// The same engine as for the other models, with the part for graphics cards of every make.
#[cfg(not(target_arch = "aarch64"))]
const ENGINE: fetch::File = fetch::File { url: "https://github.com/ggml-org/llama.cpp/releases/download/b13747/llama-b13747-bin-win-vulkan-x64.zip", size: 31_199_959, sha256: "d59fc922d5e0a133ea489d1167b1887c5b1e890160aa5a9b499b4d7e013b6b62" };
#[cfg(target_arch = "aarch64")]
const ENGINE: fetch::File = fetch::File { url: "https://github.com/ggml-org/llama.cpp/releases/download/b13747/llama-b13747-bin-win-vulkan-arm64.zip", size: 20_387_296, sha256: "6b469075668f117caf99a4b8da85cbc298edd4d264589c4497f662701ec46748" };

/// What the settings hear: how far the download is, and how it ended.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Getting(f64),
    /// No words when you left it off.
    Got(Res<()>),
}
fn home() -> PathBuf {
    local::beside("eyes")
}
fn file(n: &str) -> PathBuf {
    std::env::var_os("RONIN_EYES").filter(|_| crate::config::testing()).map_or_else(home, PathBuf::from).join(n)
}
fn engine() -> PathBuf {
    home().join(format!("engine-{}", local::BUILD))
}
fn server() -> PathBuf {
    engine().join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" })
}
pub fn here() -> bool {
    FILES.iter().all(|(n, f)| std::fs::metadata(file(n)).is_ok_and(|m| m.len() == f.size))
}
pub fn ready() -> bool {
    #[cfg(test)]
    if PRETEND.with_borrow(|p| p.is_some()) {
        return true;
    }
    !cfg!(test) && here() && server().is_file()
}

// The helper.

/// It takes about four gigabytes while it runs, so after two quiet minutes it goes and gives them back.
static HELPER: Helper = Helper::new(120);
/// The graphics card can't do it, so the processor does.
static PLAIN: AtomicBool = AtomicBool::new(false);
static READING: Mutex<Option<(Vec<u8>, Stop, std::thread::JoinHandle<()>)>> = Mutex::new(None);

/// Answers with the word that stands for the picture in a question.
fn up(stop: &Stop) -> Option<String> {
    if !HELPER.on() {
        // A PC that is short of memory gets slow for everything else: then he does without.
        let pc = crate::pc::now();
        if pc.memory > 0 && pc.free < FILES.iter().map(|f| f.1.size).sum() {
            trail::add("  the eyes stay shut: the PC is short of memory");
            return None;
        }
    }
    loop {
        let plain = PLAIN.load(SeqCst);
        let mut a: Vec<String> = ["--mmproj", &file("eyes.gguf").to_string_lossy(), "-b", "2048", "-ub", "2048", "-c", "8192", "-cms", "0", "-ctxcp", "4", "-cram", "0"].map(String::from).into();
        a.extend(if plain { local::sums() } else { ["-ngl", "99"].map(String::from).into() });
        match HELPER.start(&server(), &file("model.gguf"), a) {
            Ok(()) if HELPER.awake(120.0, stop) => {
                let m = HELPER.send("/props", None, 5.0, stop).1["media_marker"].as_str().map_or("<__media__>".into(), String::from);
                return Some(m);
            }
            Err(e) => trail::add(&format!("  the eyes didn't start: {e}")),
            _ => {}
        }
        HELPER.quit();
        if plain || stop.load(SeqCst) {
            return None;
        }
        trail::add("  the graphics card can't run the eyes, so the processor does");
        PLAIN.store(true, SeqCst);
    }
}
pub fn quit() {
    if let Some(r) = READING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        r.1.store(true, SeqCst)
    }
    HELPER.quit()
}
/// `q` makes the question from the word for the picture.
fn send(q: &dyn Fn(&str) -> Value, stop: &Stop) -> Option<Value> {
    for _ in 0..2 {
        let (code, v) = HELPER.send("/completion", Some(&q(&up(stop)?)), 180.0, stop);
        if code == 200 {
            return Some(v);
        }
        // A card may start well and still give up at the first picture.
        if stop.load(SeqCst) || HELPER.on() || PLAIN.swap(true, SeqCst) {
            return None;
        }
    }
    None
}
fn prompt(m: &str, more: &str, pic: &[u8]) -> Value {
    json!({"prompt_string": format!("<|im_start|>user\n{m}This is a window on a computer.\n{more}"), "multimodal_data": [crate::brain::base64(pic)]})
}
/// Reads a picture while the brain still thinks about it. The question then takes far less time.
pub fn ahead(pic: &[u8]) {
    if cfg!(test) || !ready() {
        return;
    }
    let mut g = READING.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_some_and(|r| r.0 == pic) {
        return;
    }
    if let Some(r) = g.take() {
        r.1.store(true, SeqCst)
    }
    let (stop, p) = (Stop::default(), pic.to_vec());
    let halt = stop.clone();
    if let Ok(t) = std::thread::Builder::new().stack_size(1 << 20).spawn(move || drop(send(&|m| json!({"prompt": prompt(m, "", &p), "n_predict": 0, "cache_prompt": true}), &halt))) {
        *g = Some((pic.to_vec(), stop, t))
    }
}
/// Where it is, counted from 0 to 1 across and down. None when the eyes don't work.
pub fn find(what: &str, pic: &[u8], stop: &Stop) -> Option<(f64, f64)> {
    #[cfg(test)]
    if let Some(p) = PRETEND.with_borrow(|p| *p) {
        return p(what);
    }
    if !ready() {
        return None;
    }
    ahead(pic);
    while READING.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|r| !r.2.is_finished()) {
        if stop.load(SeqCst) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let t = Instant::now();
    // What is asked for is one line of plain words: nothing in it can pass for the end of the question.
    let ask = swap(&swap(what, r"<\|[^>]*>|\s+", " "), "^ | $", "");
    let ask = first(&ask, 200);
    let int = json!({"type": "integer", "minimum": 0, "maximum": 1000});
    let more = format!("Where do you click for: {ask}? Answer with the middle of it as JSON {{\"x\": .., \"y\": ..}}, from 0 to 1000 on both axes, (0,0) is the top left and (1000,1000) the bottom right.<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n");
    let r = send(&|m| json!({"prompt": prompt(m, &more, pic), "n_predict": 40, "temperature": 0, "cache_prompt": true, "json_schema": {"type": "object", "properties": {"x": int, "y": int}, "required": ["x", "y"], "additionalProperties": false}}), stop);
    let o: Value = r.and_then(|r| serde_json::from_str(r["content"].as_str()?).ok()).unwrap_or_default();
    let Some((x, y)) = o["x"].as_f64().zip(o["y"].as_f64()) else {
        trail::add("  the eyes gave no answer");
        return None;
    };
    trail::add(&format!("  the eyes: \"{ask}\" is at {x}, {y} of 1000, in {} ms", t.elapsed().as_millis()));
    Some(((x / 1000.0).min(0.999), (y / 1000.0).min(0.999)))
}
#[cfg(test)]
thread_local! {
    pub static PRETEND: std::cell::RefCell<Option<fn(&str) -> Option<(f64, f64)>>> = const { std::cell::RefCell::new(None) };
}

// Getting it.

pub fn get(stop: &Stop, tell: &dyn Fn(f64)) -> Res<()> {
    std::fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    if !server().is_file() {
        local::unpack(&ENGINE, &engine(), stop)?;
    }
    let all: u64 = FILES.iter().map(|f| f.1.size).sum();
    let (mut had, mut last) = (0, Instant::now() - Duration::from_secs(9));
    for (n, f) in &FILES {
        fetch::get(f, &file(n), stop, &mut |x| {
            if last.elapsed().as_millis() > 400 {
                last = Instant::now();
                tell((had + x) as f64 / all as f64);
            }
        })?;
        had += f.size;
    }
    Ok(())
}
pub fn remove() {
    quit();
    let _ = std::fs::remove_dir_all(home());
}
