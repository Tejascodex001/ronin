//! Ronin without a window: for the tests and for trying things out by hand.
//! `--said TEXT` is what you said, `--tool NAME JSON` does one thing as a brain would.
use crate::config::{self, Config};
use crate::fake::{TestDesk, TestShell};
use crate::text::{first, Args};
use crate::tools::{self, Front, Hands, Maker};
use crate::desk::Shell;
use std::sync::Arc;

struct Lines {
    yes: bool,
}
impl Front for Lines {
    fn step(&self, t: &str) {
        println!("  step: {t}");
    }
    fn words(&self, _: &str) {}
    fn confirm(&self, title: &str, detail: &str, _: bool) -> bool {
        println!("  asks: {title} | {} -> {}", detail.replace('\n', " "), if self.yes { "yes" } else { "refused in test mode" });
        self.yes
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
    Box::new(|| {
        #[cfg(windows)]
        if real() {
            return Ok(Box::new(crate::win::WinDesk::new()));
        }
        Ok(Box::new(TestDesk::default()))
    })
}
/// True when there was something to do.
pub fn run() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |n: &str| args.iter().any(|a| a == n);
    let value = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    if !["--said", "--tool", "--guard"].iter().any(|n| has(n)) {
        return false;
    }
    config::test();
    for i in (0..args.len()).filter(|&i| args[i] == "--guard" && i + 1 < args.len()) {
        let c = &args[i + 1];
        println!("{} {c}", match crate::guard::verdict(c) { crate::guard::Verdict::Block(_) => "BLOCK", crate::guard::Verdict::Ask(_) => "ASKS ", _ if crate::guard::reads(c) => "LOOKS", _ => "RUNS " });
    }
    let mut h = Hands::new(Default::default(), shell(), Arc::new(Lines { yes: has("--yes") }), Config::default(), desk());
    if let Some(s) = value("--said") {
        h.hear(&s);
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
    true
}
