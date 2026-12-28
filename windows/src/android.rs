//! Try out an Android app. A real phone must be named and agreed to, even if it is the only device.
mod screen;
use crate::{
    commands,
    hidden::ws::b64_decode,
    paths,
    reader::{self, Reader},
    text::{first, has, Args},
    tools::{Hands, NO},
    wire::Stop,
};
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{atomic::Ordering::SeqCst, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

type Answer<T> = Result<T, String>;
#[derive(Default)]
pub struct Session(Arc<Mutex<Option<Phone>>>);
struct Device {
    adb: PathBuf,
    serial: String,
    name: String,
    real: bool,
    mine: Option<(Child, commands::Tree)>,
}
struct Phone {
    device: Device,
    eyes: Reader,
    stop: Stop,
    app: String,
    launch: String,
    own: bool,
    turned: bool,
    calls: usize,
    problems: Vec<String>,
    shown: Vec<String>,
    last: Instant,
    before: Vec<(String, String)>,
    since: f64,
}

pub fn sdk() -> Option<PathBuf> {
    [
        env::var_os("ANDROID_HOME").map(PathBuf::from),
        env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
        env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Android/Sdk")),
        env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Android/android-sdk")),
    ]
        .into_iter()
        .flatten()
        .find(|p| p.is_absolute() && p.join("platform-tools/adb.exe").is_file())
}
fn plain(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase()
}
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
fn install_error(t: &str) -> String {
    let why = [
        (
            "INSTALL_FAILED_UPDATE_INCOMPATIBLE",
            "The app is already installed, signed with another key. Android then wants the old one removed first, with its data. I don't remove apps I didn't install.",
        ),
        ("INSTALL_FAILED_VERSION_DOWNGRADE", "A newer version is on the phone already."),
        ("INSTALL_FAILED_NO_MATCHING_ABIS", "The app isn't built for the kind of processor the phone has."),
        ("INSTALL_FAILED_OLDER_SDK", "The app needs a newer Android."),
        ("INSTALL_FAILED_INSUFFICIENT_STORAGE", "The phone is full."),
        ("INSTALL_PARSE_FAILED_NO_CERTIFICATES", "The .apk isn't signed. Build the debug version."),
    ]
    .into_iter()
    .find(|(code, _)| t.contains(code))
    .map_or("", |(_, why)| why);
    format!("The app didn't install. {why}\n{}", crate::text::last(t, 400))
}
fn wait(stop: &Stop, ms: u64) -> Answer<()> {
    for _ in 0..ms.div_ceil(50) {
        if stop.load(SeqCst) {
            return Err("Stopped by the user.".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}
impl Device {
    fn command(&self) -> Command {
        let mut c = Command::new(&self.adb);
        c.args(["-s", &self.serial]);
        c
    }
    fn run(&self, words: &[&str], seconds: u64) -> Answer<String> {
        let mut c = self.command();
        c.args(words);
        commands::answer(c, seconds).ok_or_else(|| format!("{} doesn't answer.", self.name))
    }
    fn shell(&self, s: &str) -> Answer<String> {
        self.run(&["shell", s], 40)
    }
    fn find(root: &Path, on: &str, want: &str, skip: &[String], h: &Hands) -> Answer<Self> {
        let adb = root.join("platform-tools/adb.exe");
        let mut c = Command::new(&adb);
        c.arg("devices");
        let devices = commands::answer(c, 20).ok_or("Android didn't answer.")?;
        let mut phones = vec![];
        let mut running = vec![];
        let mut up = vec![];
        for (serial, state) in devices.lines().filter_map(|l| l.split_once('\t')) {
            if state.trim() != "device" {
                continue;
            }
            let real = !has(serial, "^emulator-[0-9]+$");
            let mut d = Device { adb: adb.clone(), serial: serial.into(), name: serial.into(), real, mine: None };
            let name = if real { d.shell("getprop ro.product.model") } else { d.run(&["emu", "avd", "name"], 5) };
            if let Ok(n) = name {
                d.name = n.lines().next().unwrap_or(serial).trim().into()
            }
            if real {
                phones.push(d);
                continue;
            }
            running.push(d.name.clone());
            if !skip.contains(&d.serial) && (on.is_empty() || d.fits(on)) {
                up.push(d)
            }
        }
        if on.is_empty() && up.len() > 1 && want.contains('.') {
            let query = format!("pm path {}", quote(want));
            if let Some(i) = up.iter().position(|d| d.shell(&query).is_ok_and(|s| s.contains("package:"))) {
                return Ok(up.remove(i));
            }
        }
        if !up.is_empty() {
            return Ok(up.remove(0));
        }
        let emulator = root.join("emulator/emulator.exe");
        let mut c = Command::new(&emulator);
        c.arg("-list-avds");
        let list = commands::answer(c, 15).unwrap_or_default();
        let mut names: Vec<_> = list.lines().map(str::trim).filter(|n| has(n, "^[a-z0-9_.-]+$") && !running.iter().any(|s| s == n)).collect();
        let home = env::var_os("ANDROID_AVD_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| env::var_os("ANDROID_USER_HOME").map(PathBuf::from).unwrap_or_else(|| paths::home().join(".android")).join("avd"));
        names.sort_by_cached_key(|n| {
            let file = home.join(format!("{n}.ini"));
            let text = fs::read_to_string(&file).unwrap_or_default();
            let version = text.lines().find_map(|l| l.strip_prefix("target=android-")?.parse::<u32>().ok()).unwrap_or(0);
            std::cmp::Reverse((plain(n) == plain(on), version, file.metadata().and_then(|m| m.modified()).ok()))
        });
        if let Some(n) = names.iter().find(|n| on.is_empty() || !plain(on).is_empty() && plain(n).contains(&plain(on))) {
            h.front.step(&format!("Starting the emulator {n}"));
            let port = (5580..=5680).step_by(2).find(|&p| (p..=p + 1).all(|q| TcpListener::bind(("127.0.0.1", q)).is_ok())).ok_or("There is no room for another emulator.")?;
            let mut c = Command::new(emulator);
            c.env("ANDROID_HOME", root)
                .args(["-avd", n, "-port", &port.to_string(), "-no-window", "-no-audio", "-no-boot-anim", "-no-snapshot-save"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let mut d = Device { adb, serial: format!("emulator-{port}"), name: n.to_string(), real: false, mine: Some(commands::begin(&mut c)?) };
            let end = Instant::now() + Duration::from_secs(180);
            while Instant::now() < end && d.mine.as_mut().unwrap().1.alive() {
                wait(&h.stop, 500)?;
                if d.run(&["shell", "getprop sys.boot_completed"], 5).is_ok_and(|s| s.trim() == "1")
                    && d.run(&["emu", "avd", "name"], 5).is_ok_and(|s| s.lines().next() == Some(*n))
                {
                    return Ok(d);
                }
            }
            return Err(format!("The emulator {n} didn't start."));
        }
        if let Some(d) = phones.iter().position(|d| d.fits(on)).map(|i| phones.remove(i)) {
            if !h.front.confirm("Use your real phone?", &format!("{} is a real phone, not an emulator. I would open apps on it, tap and type there.", d.name), true) {
                return Err(NO.into());
            }
            return Ok(d);
        }
        let real = if phones.is_empty() {
            String::new()
        } else {
            format!(
                " A real phone is plugged in too ({}). It is only used when the user wants that and device names it.",
                phones.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ")
            )
        };
        Err(if on.is_empty() {
            format!("No Android emulator is set up on this PC. Make one in Android Studio, Device Manager.{real}")
        } else {
            format!("There is no emulator \"{on}\". There are: {}.{real}", names.join(", "))
        })
    }
    fn fits(&self, on: &str) -> bool {
        !on.is_empty() && (on == self.serial || !plain(on).is_empty() && plain(&self.name).contains(&plain(on)))
    }
    fn wake(self, h: &Hands) -> Answer<Phone> {
        let dir = reader::temp()?;
        let there = format!("/data/local/tmp/{}.dex", dir.file_name().unwrap().to_string_lossy());
        let file = dir.join("reader.dex");
        let pushed = fs::write(&file, dex()?).map_err(|e| e.to_string()).and_then(|_| self.run(&["push", &file.to_string_lossy(), &there], 20));
        let _ = fs::remove_dir_all(dir);
        pushed?;
        let mut eyes = Reader::start(self.command().args(["shell", "-T", &format!("CLASSPATH={there} app_process / Reader")]), false)?;
        let ready = eyes.ask("", 20, &h.stop)?;
        if !ready["ready"].is_number() {
            return Err(if has(ready["error"].as_str().unwrap_or(""), "UiAutomationManager.register|already registered") {
                format!("Another test tool is using {} right now.", self.name)
            } else {
                format!("I can't read the screen of {}. It needs Android 8 or newer.", self.name)
            });
        }
        let mut before = vec![];
        let _ = self.shell("input keyevent 224; wm dismiss-keyguard");
        for key in ["system accelerometer_rotation", "system user_rotation", "secure show_ime_with_hard_keyboard"] {
            if self.real && key.starts_with("secure") {
                continue;
            }
            if let Ok(s) = self.shell(&format!("settings get {key}")) {
                if has(s.trim(), "^(null|[0-9]+)$") {
                    before.push((key.into(), s.trim().into()));
                    if key.starts_with("secure") {
                        let _ = self.shell("settings put secure show_ime_with_hard_keyboard 1");
                    }
                }
            }
        }
        Ok(Phone {
            device: self,
            eyes,
            stop: h.stop.clone(),
            app: String::new(),
            launch: String::new(),
            own: false,
            turned: false,
            calls: 0,
            problems: vec![],
            shown: vec![],
            last: Instant::now(),
            before,
            since: ready["now"].as_f64().unwrap_or(0.),
        })
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        if let Some((mut child, tree)) = self.mine.take() {
            if tree.alive() && self.run(&["emu", "avd", "name"], 5).is_ok_and(|s| s.lines().next() == Some(self.name.as_str())) {
                let _ = self.run(&["emu", "kill"], 5);
                for _ in 0..40 {
                    if !tree.alive() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(250))
                }
            }
            if tree.alive() {
                tree.end()
            }
            let _ = child.wait();
        }
    }
}
impl Drop for Phone {
    fn drop(&mut self) {
        let _ = self.eyes.child.kill();
        let restore = self
            .before
            .iter()
            .filter(|(k, _)| self.turned || k.starts_with("secure"))
            .map(|(k, v)| if v == "null" { format!("settings delete {k}") } else { format!("settings put {k} {v}") })
            .collect::<Vec<_>>();
        if !restore.is_empty() {
            let _ = self.device.run(&["shell", &restore.join("; ")], 5);
        }
    }
}
fn dex() -> Answer<Vec<u8>> {
    let data = b64_decode(include_str!(concat!(env!("OUT_DIR"), "/reader.txt")))?;
    let mut out = vec![];
    flate2::read::DeflateDecoder::new(&data[..]).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn apk(want: &str) -> Answer<Option<PathBuf>> {
    if !want.contains(['/', '\\']) && !want.starts_with('~') && !has(want, r"\.(apk|aab|app|ipa)$") {
        return Ok(None);
    }
    let p = paths::path(want);
    if !paths::may_change(&p) || !paths::under(&paths::real(&p), &paths::real(&paths::home())) {
        return Err("I can only install apps from the user's own folders.".into());
    }
    if !p.exists() {
        return Err("That file isn't there.".into());
    }
    if p.is_dir() {
        let mut folders = vec![p];
        let mut best = None;
        while let Some(dir) = folders.pop() {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let f = e.path();
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.starts_with('.') || matches!(n.as_str(), "node_modules" | "pods") || f.is_symlink() {
                    continue;
                }
                if f.is_dir() && paths::real(&f) == paths::tidy(&f) {
                    folders.push(f)
                } else if n.ends_with(".apk") && !n.contains("androidtest") && !n.contains("unsigned") && paths::may_change(&f) {
                    if let Ok(t) = e.metadata().and_then(|m| m.modified()) {
                        best = best.max(Some((t, f)))
                    }
                }
            }
        }
        return best
            .map(|(_, p)| Some(p))
            .ok_or_else(|| "There is no built app in that folder yet. Build it first, for example with gradlew.bat assembleDebug, and give the .apk.".into());
    }
    if has(want, r"\.aab$") {
        return Err("An .aab is only for the store. Build an .apk, for example with gradlew.bat assembleDebug.".into());
    }
    if !has(want, r"\.apk$") {
        return Err("Give an .apk file.".into());
    }
    Ok(Some(p))
}

fn pick<'a>(apps: &'a [Value], want: &str) -> Answer<&'a Value> {
    let q = want.to_lowercase();
    for level in 0..4 {
        let mut found = vec![];
        for a in apps {
            let (Some(id), Some(name), Some(_)) = (a[0].as_str(), a[2].as_str(), a[1].as_str()) else { continue };
            let name = name.to_lowercase();
            if match level {
                0 => id.eq_ignore_ascii_case(want),
                1 => name == q,
                2 => name.starts_with(&q),
                _ => name.contains(&q) || id.to_lowercase().contains(&q),
            } {
                found.push(a)
            }
        }
        if let Some(a) = found.first() {
            if found.iter().all(|b| b[0] == a[0]) {
                return Ok(a);
            }
            return Err(format!(
                "\"{want}\" fits several apps: {}. Give the part in brackets.",
                found.iter().take(8).map(|a| format!("{} ({})", a[2], a[0])).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    Err(format!(
        "There is no app \"{want}\" on the phone. Give the .apk file to install it. Installed: {}",
        apps.iter().filter_map(|a| a[2].as_str()).take(40).collect::<Vec<_>>().join(", ")
    ))
}

impl Phone {
    fn ask(&mut self, s: &str) -> Answer<Value> {
        let v = self.eyes.ask(s, 45, &self.stop)?;
        if let Some(e) = v["error"].as_str() {
            return Err(format!("{} refused that: {}", self.device.name, first(e, 200)));
        }
        Ok(v)
    }
    fn open(&mut self, h: &Hands, want: &str, file: Option<&Path>) -> Answer<String> {
        let mut said = String::new();
        let mut id = want.to_string();
        if let Some(p) = file {
            if !h.front.confirm(&format!("Install this app on {}?", self.device.name), &p.to_string_lossy(), false) {
                return Err(NO.into());
            }
            let name = p.file_name().unwrap().to_string_lossy();
            h.front.step(&format!("Installing {name}"));
            let before = self.device.shell("pm list packages -f")?;
            let mut c = self.device.command();
            c.args(["install", "--no-incremental", "-r", "-t"]).arg(p);
            let r = commands::output(c, 300, &h.stop).ok_or("Installation stopped. Check whether the app was installed before trying again.")?;
            if !r.lines().any(|l| l.trim() == "Success") {
                return Err(install_error(&r));
            }
            let after = self.device.shell("pm list packages -f")?;
            let added = after.lines().filter(|l| !before.lines().any(|old| old == *l)).filter_map(|l| l.rsplit_once('=').map(|(_, id)| id)).collect::<Vec<_>>();
            if added.len() != 1 {
                return Err("It was installed, but I can't tell its name. Give app as the name on its icon.".into());
            }
            id = added[0].into();
            said = format!("Installed {name}. ");
        }
        let apps = self.ask("apps")?;
        let app = pick(apps["apps"].as_array().ok_or("I can't read the installed apps.")?, &id)?;
        let name = app[2].as_str().unwrap();
        h.front.step(&format!("Testing {name}"));
        let id = app[0].as_str().unwrap();
        let launch = format!("-a android.intent.action.MAIN -c android.intent.category.LAUNCHER -f 0x10200000 -n {}", quote(&format!("{id}/{}", app[1].as_str().unwrap())));
        let r = self.device.shell(&format!("am start -W -S {launch}"))?;
        if r.contains("Error") {
            return Err(format!("{name} didn't open: {}", first(&r, 300)));
        }
        self.launch = launch;
        if self.app != id {
            self.calls = 0;
            self.problems.clear()
        }
        self.app = id.into();
        self.own = file.and_then(paths::project).is_some();
        self.shown.clear();
        self.ask("quiet\t250\t8000\t600")?;
        Ok(format!("{said}Opened {name} ({id}) on {}.\n", self.device.name))
    }
}

pub fn work(h: &mut Hands, a: &Args) -> Answer<String> {
    let session = h.android.0.clone();
    let mut slot = session.try_lock().map_err(|_| "Another job is using the phone right now.")?;
    let mut want = a.text("app");
    let on = a.text("device");
    if !on.is_empty() && slot.as_ref().is_some_and(|p| !p.device.fits(&on)) && want.is_empty() {
        want = slot.as_ref().unwrap().app.clone()
    }
    let mut said = String::new();
    if !want.is_empty() {
        let file = apk(&want)?;
        if !slot.as_mut().is_some_and(|p| (on.is_empty() && !p.device.real || p.device.fits(&on)) && matches!(p.eyes.child.try_wait(), Ok(None))) {
            *slot = None;
            let root = sdk().ok_or("The Android SDK isn't on this PC. It comes with Android Studio.")?;
            let mut busy = vec![];
            loop {
                let d = match Device::find(&root, &on, if file.is_none() { &want } else { "" }, &busy, h) {
                    Ok(d) => d,
                    Err(_) if !busy.is_empty() => return Err("Another test tool is using the emulator right now, and there is no other emulator.".into()),
                    Err(e) => return Err(e),
                };
                let serial = d.serial.clone();
                let skip = d.mine.is_none() && on.is_empty();
                match d.wake(h) {
                    Ok(p) => {
                        *slot = Some(p);
                        break;
                    }
                    Err(e) if skip && e.starts_with("Another test tool") => busy.push(serial),
                    Err(e) => return Err(e),
                }
            }
            let weak = Arc::downgrade(&session);
            thread::spawn(move || {
                let mut left = Duration::from_secs(900);
                loop {
                    thread::sleep(left);
                    let Some(s) = weak.upgrade() else { break };
                    let Ok(mut lock) = s.lock() else { break };
                    let Some(p) = lock.as_ref() else { break };
                    left = Duration::from_secs(900).saturating_sub(p.last.elapsed());
                    if left.is_zero() {
                        *lock = None;
                        break;
                    }
                }
            });
        }
        let p = slot.as_mut().unwrap();
        match p.open(h, &want, file.as_deref()) {
            Ok(t) => said = t,
            Err(e) => {
                p.app.clear();
                return Err(e);
            }
        }
    }
    let p = slot.as_mut().filter(|p| !p.app.is_empty()).ok_or("Give the app to test: its name, or the full path of an .apk file.")?;
    p.last = Instant::now();
    h.talk.saw_outside = true;
    h.talk.saw_private |= p.own;
    let steps: Vec<_> = a.list("steps").into_iter().map(Args).collect();
    if !p.own && h.talk.saw_private {
        let typed = steps.iter().filter(|s| sensitive(s)).map(|s| format!("{}: {}", s.text("name"), first(&(s.body("text") + &s.body("keys")), 200))).collect::<Vec<_>>();
        if !typed.is_empty() && !h.front.confirm("Type this into the app?", &format!("In {} on {}:\n{}", p.app, p.device.name, typed.join("\n")), true) {
            return Err(NO.into());
        }
    }
    if steps.len() > 25 {
        said.push_str("(Only the first 25 steps.)\n")
    }
    if !steps.is_empty() {
        said.push_str("Steps:\n")
    }
    for (i, s) in steps.iter().take(25).enumerate() {
        match p.step(s) {
            Ok(t) => said.push_str(&format!("{}. {t}\n", i + 1)),
            Err(e) => {
                said.push_str(&format!("{}. {e}\n", i + 1));
                if i + 1 < steps.len().min(25) {
                    said.push_str(&format!("Stopped there; {} steps not done.\n", steps.len().min(25) - i - 1))
                }
                break;
            }
        }
    }
    p.last = Instant::now();
    said.push_str(&p.report()?);
    if a.yes("picture") {
        if h.eyes {
            h.picture = p.ask("shot")?["jpeg"].as_str().and_then(|s| b64_decode(s).ok())
        } else {
            said.push_str("\n(No picture: you can't see pictures.)")
        }
    }
    Ok(said)
}
fn sensitive(s: &Args) -> bool {
    match s.text("do").to_lowercase().as_str() {
        "type" | "select" => s.body("text").chars().count() > 3,
        "press" => [s.text("keys"), s.text("text")].iter().any(|s| s.chars().count() == 1),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reader_and_names() {
        assert!(dex().unwrap().starts_with(b"dex\n"));
        let apps = [json!(["local.one", "Main", "Shop"]), json!(["local.two", "Main", "Shopping"])];
        assert!(pick(&apps, "sho").is_err());
        assert_eq!(pick(&apps, "shop").unwrap()[0], "local.one");
        assert_eq!(pick(&apps, "local.two").unwrap()[2], "Shopping");
        assert_eq!(quote("a'b"), "'a'\\''b'");
        assert!(sensitive(&Args(json!({"do":"type","text":"abcd"}))));
        assert!(!sensitive(&Args(json!({"do":"type","text":"abc"}))));
        assert!(sensitive(&Args(json!({"do":"press","keys":"x"}))));
    }
    #[test]
    #[cfg(unix)]
    fn real_only_when_named_and_agreed() {
        let root = reader::temp().unwrap();
        reader::tests::program(&root.join("platform-tools/adb.exe"), r#"case "$1" in devices) printf 'usb\tdevice\n';; *) echo handset;; esac"#);
        let (h, q) = reader::tests::hands(false);
        assert!(Device::find(&root, "", "", &[], &h).err().unwrap().contains("real phone"));
        assert!(q.0.lock().unwrap().is_empty());
        assert_eq!(Device::find(&root, "handset", "", &[], &h).err().unwrap(), NO);
        assert_eq!(*q.0.lock().unwrap(), ["Use your real phone?"]);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[cfg(unix)]
    fn look_then_tap_on_the_same_device() {
        let root = reader::temp().unwrap();
        reader::tests::program(
            &root.join("platform-tools/adb.exe"),
            r#"
if [ "$1" = devices ]; then printf 'emulator-5580\tdevice\n'; exit; fi
[ "$1" = -s ] && [ "$2" = emulator-5580 ] || exit 1
if [ "$3" = emu ]; then echo tablet; exit; fi
if [ "$3" = install ]; then
    [ "$4" = --no-incremental ] && [ "$5" = -r ] && [ "$6" = -t ] && [ -f "$7" ] || exit 1
    echo package:/data/app/base.apk=local.shop > "$0.list"
    echo Success
    exit
fi
if [ "$4" = "pm list packages -f" ]; then [ ! -f "$0.list" ] || cat "$0.list"; exit 0; fi
[ "$4" = -T ] || exit 0
echo '{"ready":33}'
while read -r cmd args; do
case "$cmd" in
apps) echo '{"apps":[["local.shop","Main","Shop"]]}' ;;
tree) echo '{"windows":[{"type":1,"pkg":"local.shop","box":[0,0,300,400],"nodes":[[0,"Button","Add","","","","","","ncv",[10,20,30,60],"",0]]}]}' ;;
tap) echo '{"ok":true,"up":true}' ;;
*) echo '{}' ;;
esac
done"#,
        );
        let (mut h, q) = reader::tests::hands(false);
        let mut p = Device::find(&root, "", "", &[], &h).unwrap().wake(&h).unwrap();
        let apk = root.join("test app.apk");
        fs::write(&apk, []).unwrap();
        let (yes, asked) = reader::tests::hands(true);
        assert!(p.open(&yes, "", Some(&apk)).unwrap().contains("Installed test app.apk. Opened Shop"));
        assert_eq!(*asked.0.lock().unwrap(), ["Install this app on tablet?"]);
        assert!(p.open(&h, "Shop", None).unwrap().contains("Opened Shop"));
        *h.android.0.lock().unwrap() = Some(p);
        assert!(work(&mut h, &Args(json!({}))).unwrap().contains("1. Button Add"));
        let r = work(&mut h, &Args(json!({"steps":[{"do":"click","number":1},{"do":"click","number":2},{"do":"back"}]}))).unwrap();
        assert!(r.contains("Clicked") && r.contains("1 steps not done"), "{r}");
        h.talk.saw_private = true;
        assert_eq!(work(&mut h, &Args(json!({"steps":[{"do":"type","text":"private"}]}))).unwrap_err(), NO);
        assert_eq!(*q.0.lock().unwrap(), ["Type this into the app?"]);
        h.forget();
        fs::remove_dir_all(root).unwrap();
    }
}
