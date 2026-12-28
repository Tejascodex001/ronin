//! Ronin without a window: for the tests and for trying things out by hand.
//! `--said TEXT` is what you said, `--tool NAME JSON` does one thing as a brain would.
use crate::config::{self, Config};
use crate::fake::{TestDesk, TestShell};
use crate::text::{first, Args};
use crate::tools::{self, Front, Hands, Maker};
use crate::desk::Shell;
use crate::brain::Brain;
use crate::wire::Wire;
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) struct Lines {
    pub(crate) yes: bool,
}
impl Front for Lines {
    fn step(&self, t: &str) {
        println!("  step: {t}");
    }
    fn words(&self, _: &str) {}
    fn quiet(&self, t: &str) {
        println!("  app: {t}");
    }
    fn confirm(&self, title: &str, detail: &str, _: bool) -> bool {
        println!("  asks: {title} | {} -> {}", detail.replace('\n', " "), if self.yes { "yes" } else { "refused in test mode" });
        self.yes
    }
    fn choose(&self, title: &str, _: &str, options: &[(String, String)]) -> Option<usize> {
        println!("  asks: {title} | {} -> {}", options.iter().map(|o| format!("{} {}", o.0, o.1)).collect::<Vec<_>>().join(" | "), if self.yes { "the first" } else { "none in test mode" });
        self.yes.then_some(0)
    }
    fn command(&self, detail: &str) -> bool {
        // In a trial nothing can go wrong with it: it runs in a folder made for that.
        let ok = self.yes || config::trial().is_some();
        println!("  command: {} -> {}", detail.replace('\n', " "), if ok { "yes" } else { "refused in test mode" });
        ok
    }
}
fn real() -> bool {
    cfg!(windows) && config::trial().is_none()
}
pub fn shell() -> Arc<dyn Shell> {
    #[cfg(windows)]
    if real() {
        return Arc::new(crate::win::WinShell::new());
    }
    Arc::new(TestShell::default())
}
pub fn desk() -> Maker {
    Arc::new(|_stop| {
        #[cfg(windows)]
        if real() {
            return Ok(Box::new(crate::win::WinDesk::new(_stop.clone())));
        }
        Ok(Box::new(TestDesk::default()))
    })
}
/// True when there was something to do.
pub fn run() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |n: &str| args.iter().any(|a| a == n);
    let value = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    if !["--said", "--tool", "--guard", "--ask", "--ask-many", "--quick", "--check", "--show-config", "--get-brain", "--drop-brain", "--quick-model", "--eyes", "--get-hearing", "--hear", "--local-prompt", "--connect", "--again", "--disconnect", "--allow", "--tools"].iter().any(|n| has(n)) {
        return false;
    }
    config::test();
    // What the brain on this PC is told, for bench/lowend.py.
    if has("--local-prompt") {
        let m = crate::local::mind();
        let tools: Vec<_> = crate::brain::kit(&m, &Config::default()).iter().map(|t| t.openai()).collect();
        println!("{}", json!({"system": crate::brain::system(&m), "tools": tools}));
        return true;
    }
    if has("--drop-brain") {
        println!("{:?}", crate::local::remove());
    }
    // The quick model with the sentences whose meaning is known. With a folder that has it, nothing is fetched.
    if has("--quick-model") {
        println!("{:?}", crate::sense::get(&Default::default(), &|x| println!("  step: {:.0} %", x * 100.0)));
        let (right, wrong) = crate::sense::exam(&config::Small { from: "ours".into(), ..Default::default() }, &|t| println!("{t}"));
        println!("quick model: {right} of 94 right, {wrong} done wrong");
        return true;
    }
    // Where things are in a picture: --eyes <picture> <words> <words>…
    if let Some(p) = value("--eyes") {
        let b = std::fs::read(&p).unwrap_or_default();
        if !crate::eyes::ready() {
            println!("getting them: {:?}", crate::eyes::get(&Default::default(), &|_| {}));
        }
        crate::eyes::ahead(&b);
        for w in args.iter().skip_while(|a| **a != p).skip(1) {
            let t = std::time::Instant::now();
            println!("{w}: {:?} of {:?} after {:.1?}", crate::eyes::find(w, &b, &Default::default()), crate::sight::size(&b), t.elapsed());
        }
        crate::eyes::quit();
        return true;
    }
    if has("--get-hearing") {
        println!("{} {:?}", crate::ear::size(), crate::ear::get(&Default::default(), &mut |t| println!("  step: {t}")));
    }
    // A sound file in place of the microphone: whole, as if a key was held, or with --live cut at its pauses.
    if let Some(f) = value("--hear") {
        let names: Vec<String> = value("--names").map_or(vec![], |n| n.split(',').map(String::from).collect());
        let mut ear = |s: &[i16]| crate::ear::hear(s, &names, &Default::default());
        match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| crate::ear::unwav(&b)) {
            Err(e) => println!("{e}"),
            Ok(sound) => {
                let (tx, rx) = std::sync::mpsc::channel();
                let live = has("--live");
                std::thread::spawn(move || {
                    for c in sound.chunks(800).chain(vec![&[0i16; 800][..]; if live { 40 } else { 0 }]) {
                        let _ = tx.send(c.to_vec());
                        if live {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                        }
                    }
                });
                let t = std::time::Instant::now();
                let tell = |h| println!("{:.2}s {h:?}", t.elapsed().as_secs_f32());
                if live { crate::ear::listen(&rx, &mut ear, &tell) } else { crate::ear::held(&rx, &mut ear, &tell) }
            }
        }
        crate::ear::end();
        return true;
    }
    if has("--get-brain") {
        let t = std::time::Instant::now();
        println!("{:?}", crate::local::offer());
        let got = crate::local::get(&Default::default(), &mut |t| println!("  step: {t}"));
        if got.is_ok() {
            crate::brain::first_read(&Default::default());
            crate::local::end();
        }
        println!("{got:?}  ({:.1?})", t.elapsed());
    }
    for i in (0..args.len()).filter(|&i| args[i] == "--guard" && i + 1 < args.len()) {
        let c = &args[i + 1];
        println!("{} {c}", match crate::guard::verdict(c) { crate::guard::Verdict::Block(_) => "BLOCK", crate::guard::Verdict::Ask(_) => "ASKS ", _ if crate::guard::reads(c) => "LOOKS", _ => "RUNS " });
    }
    let mut h = Hands::new(Default::default(), shell(), Arc::new(Lines { yes: has("--yes") }), Config::default(), desk());
    if let Some(s) = value("--said") {
        h.hear(&s);
    }
    crate::links::pace(value("--rest").and_then(|n| n.parse().ok()), value("--wait").and_then(|n| n.parse().ok()));
    // The connected services, against the pretend ones of bench/links.py.
    for (i, x) in args.iter().enumerate() {
        use crate::links;
        let v = args.get(i + 1).map_or("", String::as_str);
        let said = match x.as_str() {
            "--connect" => links::add(&links::Wish::from(&serde_json::from_str(v).unwrap_or_default()), &h.shell, &h.stop).map(|i| format!("connected: {} at {}, {}", i.name, i.place, i.can())).map_err(|e| e.to_string()),
            "--again" => links::again(&links::id(v), &h.shell, &h.stop).map(|_| "signed in again".into()).map_err(|e| e.to_string()),
            "--disconnect" => links::remove(&links::id(v), &h.shell),
            "--allow" => {
                links::allow(&links::id(v));
                Ok("allowed".into())
            }
            "--tools" => Ok(format!("tools: {}", crate::brain::kit(&Default::default(), &Config::default()).iter().map(|t| t.name).collect::<Vec<_>>().join(" "))),
            _ => continue,
        };
        println!("{}", said.unwrap_or_else(|e| format!("trouble: {e}")));
    }
    if let Some(n) = value("--stop-after").and_then(|n| n.parse().ok()) {
        let stop = h.stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(n));
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
        });
    }
    let cut = value("--cut").and_then(|c| c.parse().ok()).unwrap_or(400);
    for i in (0..args.len()).filter(|&i| args[i] == "--tool" && i + 2 < args.len()) {
        let Ok(v) = serde_json::from_str(&args[i + 2]) else {
            println!("{} -> not JSON", args[i + 1]);
            continue;
        };
        let r = tools::call(&mut h, &args[i + 1], &Args(v));
        println!("{} -> {}", args[i + 1], first(&r, cut));
    }
    for i in (0..args.len()).filter(|&i| args[i] == "--quick" && i + 1 < args.len()) {
        let t = std::time::Instant::now();
        h.hear(&args[i + 1]);
        let r = crate::quick::act(&mut h, &args[i + 1]).unwrap_or("not a quick one".into());
        println!("{} -> {}  ({:.2?})", args[i + 1], first(&r, 200), t.elapsed());
    }
    if !["--ask", "--ask-many", "--check", "--show-config"].iter().any(|n| has(n)) {
        if let Some(n) = value("--stay").and_then(|n| n.parse().ok()) {
            std::thread::sleep(std::time::Duration::from_secs_f64(n));
        }
        crate::links::quit();
        return true;
    }
    let read = |n: &str| value(n).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok());
    // Without a list of brains in the test, the ones from the settings.
    let mut c = read("--config").map_or_else(|| if has("--minds") { Config::default() } else { Config::used() }, |v| Config::from(&v));
    // The keys of the test are named by its brains' ids, ours by their names.
    let mut keys = std::collections::HashMap::new();
    if let Some(l) = read("--minds") {
        let k = read("--keys").unwrap_or_default();
        for m in l.as_array().into_iter().flatten() {
            if m["kind"] == "anthropic" && m["locked"] != true {
                keys.insert(m["name"].as_str().unwrap_or("").to_string(), "none".to_string());
            }
            if let Some(v) = k[m["id"].as_str().unwrap_or("")].as_str() {
                keys.insert(m["name"].as_str().unwrap_or("").to_string(), v.to_string());
            }
        }
        c.minds.extend(Config::from(&json!({"minds": l})).minds);
    }
    if has("--local") {
        c.minds.insert(0, crate::local::mind());
    }
    if has("--show-config") {
        println!("{}", serde_json::to_string_pretty(&c.json()).unwrap_or_default());
    }
    let keep = shell();
    let test = has("--keys");
    let mut wire = Wire::new(h.stop.clone(), Box::new(move |n| if test { keys.get(n).cloned() } else { keep.key(n) }), config::trial().is_some() || has("--minds"));
    wire.note = Box::new(|t| {
        println!("{t}");
        if let Some((n, _)) = t.trim().split_once(" stumbled, trying again") {
            println!("  app: The line to {n} is bad, trying again");
        }
    });
    if let Some(d) = std::env::var_os("RONIN_DUMP") {
        wire.dump = Some(Box::new(move |b| {
            let n = serde_json::from_str::<Value>(b).ok().and_then(|v| v["messages"].as_array().map(Vec::len)).unwrap_or(0);
            let _ = std::fs::write(std::path::Path::new(&d).join(format!("{n}.json")), b);
        }));
    }
    let wire = Arc::new(wire);
    if has("--check") {
        for m in &c.minds {
            println!("check {}: {}", m.name, wire.check(m).1);
        }
    }
    h.config = c;
    let mut b = Brain::new(h, wire, Default::default());
    if has("--wake") {
        b.wake();
    }
    let mut ask = |q: &str| {
        let t = std::time::Instant::now();
        println!("YOU: {q}");
        let a = b.answer(q);
        println!("RONIN ({}): {}\n  ({:.2}s)", a.by, a.text, t.elapsed().as_secs_f64());
        if let Some((p, w)) = crate::local::memory() {
            println!("  local brain: {} MB of its own, {} MB in memory", p >> 20, w >> 20);
        }
    };
    for i in (0..args.len()).filter(|&i| args[i] == "--ask" && i + 1 < args.len()) {
        ask(&args[i + 1]);
    }
    if has("--ask-many") {
        use std::io::{BufRead, Write};
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let q = line.trim();
            if q.is_empty() {
                continue;
            }
            ask(q);
            println!("---END---");
            let _ = std::io::stdout().flush();
        }
    }
    crate::local::end();
    true
}
