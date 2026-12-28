//! A browser of his own, out of sight, without your sign-ins: Edge, which every Windows has, or Chrome.
//! One runs for all jobs, and ends with its last page. Each page has its own cookies and its own way out (see wall.rs).
mod keys;
pub(crate) mod launch;
mod site;
mod tester;
mod wall;
pub(crate) mod ws;

pub use site::site;
pub use tester::{page, Tester};

use crate::wire::Stop;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use url::Url;
use wall::Wall;
use ws::Ws;

/// The page's own mistakes are heard before its first line runs. The same scripts as on the Mac.
const RECORDER: &str = include_str!("recorder.js");
/// Finds and reads things, in a world of its own next to the page's code.
const HANDS: &str = include_str!("hands.js");
const STOPPED: &str = "Stopped by the user.";
/// More messages than this in a row, and the page is let go.
const MESSAGES: usize = 25;

/// Is there one on this PC?
#[cfg(test)]
pub fn there() -> bool {
    launch::browser().is_some()
}
struct Browser {
    proc: Mutex<launch::Proc>,
    port: u16,
    path: String,
}
fn browser(stop: &Stop) -> Result<Arc<Browser>, String> {
    static ONE: Mutex<Weak<Browser>> = Mutex::new(Weak::new());
    let mut one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(b) = one.upgrade().filter(|b| b.proc.lock().unwrap().alive()) {
        return Ok(b);
    }
    let exe = launch::browser().ok_or("There is no Microsoft Edge or Google Chrome on this PC.")?;
    let profile = launch::make_profile()?;
    let mut proc = launch::spawn(&exe, &profile).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&profile);
    })?;
    // The first start on a slow disk takes its time.
    let (port, path) = launch::wait_active_port(&mut proc, stop, Duration::from_secs(40))?;
    let b = Arc::new(Browser { proc: Mutex::new(proc), port, path });
    *one = Arc::downgrade(&b);
    Ok(b)
}

/// Where a page may go by itself. `Err` holds the note for it, empty when there is none.
/// A browser started for the first time on a slow disk needs a while for its first page.
const FIRST: Duration = Duration::from_secs(40);
type Way = fn(&Page, &Url, bool) -> Result<(), String>;
pub struct Page {
    ws: Ws,
    stop: Stop,
    next: u64,
    session: String,
    target: String,
    context: String,
    frame: String,
    /// The world our scripts live in, for as long as this document lives.
    world: Option<i64>,
    /// The request the shown document came with.
    doc: String,
    agent: String,
    loading: bool,
    messages: usize,
    gone: bool,
    /// The address a form is about to be sent to.
    form: String,
    /// The page opened it in a new window. There is only one here.
    follow: Option<String>,
    way: Way,
    pub notes: Vec<(String, usize)>,
    /// Requests without an answer yet.
    pub open: usize,
    pub failed: String,
    pub status: u16,
    pub phone: bool,
    pub url: Option<Url>,
    /// A page file may use what is in this folder.
    pub root: Option<PathBuf>,
    wall: Wall,
    /// The last one to go ends it.
    _browser: Arc<Browser>,
}
impl Page {
    pub fn new(stop: &Stop, phone: bool, way: Way) -> Result<Page, String> {
        let b = browser(stop)?;
        let wall = Wall::new(b.port)?;
        let ws = Ws::connect(b.port, &b.path, stop, FIRST)?;
        let mut p = Page {
            ws, stop: stop.clone(), next: 0, session: String::new(), target: String::new(), context: String::new(), frame: String::new(), world: None, doc: String::new(), agent: String::new(),
            loading: false, messages: 0, gone: false, form: String::new(), follow: None, way, notes: vec![], open: 0, failed: String::new(), status: 0, phone, url: None, root: None, wall, _browser: b,
        };
        p.begin()?;
        Ok(p)
    }
    fn begin(&mut self) -> Result<(), String> {
        const S: Duration = FIRST;
        let word = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
        self.agent = word(&self.call("Browser.getVersion", json!({}), S)?, "userAgent").replace("Headless", "");
        let way = format!("127.0.0.1:{}", self.wall.port);
        self.context = word(&self.call("Target.createBrowserContext", json!({"disposeOnDetach": true, "proxyServer": way, "proxyBypassList": "<-loopback>"}), S)?, "browserContextId");
        let _ = self.call("Browser.setDownloadBehavior", json!({"behavior": "deny", "browserContextId": self.context, "eventsEnabled": true}), S);
        self.target = word(&self.call("Target.createTarget", json!({"url": "about:blank", "browserContextId": self.context, "width": 1280, "height": 800}), S)?, "targetId");
        self.session = word(&self.call("Target.attachToTarget", json!({"targetId": self.target, "flatten": true}), S)?, "sessionId");
        if self.session.is_empty() {
            return Err("The hidden browser could not open a page.".into());
        }
        self.frame = word(&self.call("Page.getFrameTree", json!({}), S)?["frameTree"]["frame"], "id");
        let recorder = format!("(()=>{{const b=window.__roninSay;delete window.__roninSay;if(window!==window.top||!b)return;const webkit={{messageHandlers:{{ronin:{{postMessage:m=>b(JSON.stringify(m))}}}}}};{RECORDER}}})()");
        for (m, a) in [
            ("Page.enable", json!({})),
            ("Runtime.enable", json!({})),
            ("Network.enable", json!({"maxTotalBufferSize": 0, "maxResourceBufferSize": 0})),
            // What was just changed must be seen.
            ("Network.setCacheDisabled", json!({"cacheDisabled": true})),
            ("Runtime.addBinding", json!({"name": "__roninSay"})),
            ("Page.addScriptToEvaluateOnNewDocument", json!({"source": recorder})),
            ("Page.addScriptToEvaluateOnNewDocument", json!({"source": format!("if(window===window.top){{{HANDS}}}"), "worldName": "ronin"})),
            ("Page.setInterceptFileChooserDialog", json!({"enabled": true})),
            // New windows and workers are held until it is clear what to do with them.
            ("Target.setAutoAttach", json!({"autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true})),
            ("Emulation.setFocusEmulationEnabled", json!({"enabled": true})),
            ("Emulation.setScrollbarsHidden", json!({"hidden": true})),
            ("Fetch.enable", json!({"patterns": [{"urlPattern": "*", "resourceType": "Document"}, {"urlPattern": "file://*"}]})),
        ] {
            self.call(m, a, S)?;
        }
        self.shape(self.phone)
    }
    pub fn shape(&mut self, phone: bool) -> Result<(), String> {
        self.phone = phone;
        const S: Duration = FIRST;
        let (w, h) = if phone { (390, 844) } else { (1280, 800) };
        self.call("Emulation.setDeviceMetricsOverride", json!({"width": w, "height": h, "deviceScaleFactor": if phone { 2 } else { 1 }, "mobile": false}), S)?;
        self.call("Emulation.setTouchEmulationEnabled", json!({"enabled": phone}), S)?;
        let a = if phone { crate::text::swap(&self.agent, r"\([^)]*\)", "(Linux; Android 16; Pixel 9)").replacen("Safari/", "Mobile Safari/", 1) } else { self.agent.clone() };
        // Only the first brackets hold the system.
        let a = if phone { a.replacen("AppleWebKit/537.36 (Linux; Android 16; Pixel 9)", "AppleWebKit/537.36 (KHTML, like Gecko)", 1) } else { a };
        self.call("Emulation.setUserAgentOverride", json!({"userAgent": a}), S).map(|_| ())
    }
    pub fn halted(&self) -> bool {
        self.stop.load(SeqCst)
    }
    /// The rules of its way out.
    pub fn rules(&self) -> &wall::Rules {
        &self.wall.rules
    }
    pub fn note(&mut self, t: String) {
        let t = crate::text::first(&t, 500).to_string();
        if let Some(n) = self.notes.iter_mut().find(|n| n.0 == t) {
            n.1 += 1;
        } else if self.notes.len() < 60 {
            self.notes.push((t, 1));
        }
    }
    /// The notes so far, each once.
    pub fn told(&self) -> Vec<String> {
        self.notes.iter().map(|(t, n)| if *n > 1 { format!("{t} ({n} times)") } else { t.clone() }).collect()
    }
    /// Opens an address that is allowed already. `failed` says why it did not come.
    pub fn visit(&mut self, u: &Url, home: bool, root: Option<PathBuf>) -> Result<(), String> {
        (self.failed, self.status, self.open, self.root) = (String::new(), 0, 0, root);
        self.rules().home.store(home, SeqCst);
        let s = Duration::from_secs(30);
        // A server on this PC signs its own papers. Nobody else gets away with that.
        self.call("Security.setIgnoreCertificateErrors", json!({"ignore": home}), s)?;
        self.loading = true;
        match self.call("Page.navigate", json!({"url": u.as_str()}), s) {
            Ok(r) => {
                if let Some(e) = r["errorText"].as_str().filter(|e| !e.is_empty() && *e != "net::ERR_ABORTED") {
                    self.fail(e, Some(u));
                }
            }
            Err(e) if self.halted() => return Err(e),
            Err(_) => self.failed = "no answer from that address.".into(),
        }
        self.settle(30)?;
        if self.failed.is_empty() && self.url.as_ref().is_none_or(|u| u.scheme() == "about") {
            self.failed = "no answer from that address.".into();
        }
        Ok(())
    }
    fn fail(&mut self, e: &str, u: Option<&Url>) {
        let place = u.or(self.url.as_ref()).and_then(|u| Some((u.host_str()?.to_lowercase(), u.port_or_known_default()?)));
        self.failed = match place.and_then(|(h, p)| self.rules().why(&h, p)) {
            Some(w) => w,
            None if e.contains("CERT") => format!("its certificate is not right ({e})."),
            None if e.contains("FILE_NOT_FOUND") => "that file isn't there.".into(),
            None => format!("{}.", e.trim_start_matches("net::")),
        };
    }
    pub fn reload(&mut self) -> Result<(), String> {
        (self.failed, self.status, self.open, self.loading) = (String::new(), 0, 0, true);
        self.call("Page.reload", json!({"ignoreCache": true}), Duration::from_secs(20))?;
        self.settle(20)
    }
    /// False when there is no page before this one.
    pub fn back(&mut self) -> Result<bool, String> {
        let s = Duration::from_secs(10);
        let h = self.call("Page.getNavigationHistory", json!({}), s)?;
        let before = h["currentIndex"].as_u64().filter(|i| *i > 0).map(|i| &h["entries"][i as usize - 1]).filter(|e| e["url"] != "about:blank");
        let Some(id) = before.map(|e| e["id"].clone()) else { return Ok(false) };
        self.loading = true;
        self.call("Page.navigateToHistoryEntry", json!({"entryId": id}), s)?;
        // From the browser's memory it comes without a word about loading.
        self.pump(Duration::from_millis(400))?;
        self.loading = false;
        self.settle(15)?;
        Ok(true)
    }
    /// Waits until the page is loaded and stops changing.
    pub fn settle(&mut self, most: u64) -> Result<(), String> {
        let t0 = Instant::now();
        self.pump(Duration::from_millis(150))?;
        // A clock or an animation never stops changing: then two seconds are enough.
        let mut ready: Option<Instant> = None;
        while t0.elapsed().as_secs() < most && self.failed.is_empty() && self.messages <= MESSAGES {
            if let Some(u) = self.follow.take() {
                self.loading = true;
                let _ = self.call("Page.navigate", json!({"url": u}), Duration::from_secs(20));
                ready = None;
            }
            if self.loading {
                ready = None;
            } else {
                let waits = self.open > 0;
                if ready.get_or_insert_with(Instant::now).elapsed().as_secs() > if waits { 5 } else { 2 } {
                    break;
                }
                if self.ask(&[], "return __ronin.quiet()").and_then(|q| q.as_f64()).is_some_and(|q| q > if waits { 2500.0 } else { 300.0 }) {
                    break;
                }
            }
            self.pump(Duration::from_millis(80))?;
        }
        if self.halted() { Err(STOPPED.into()) } else { Ok(()) }
    }
    /// Runs our own script next to the page. None while a new page is on its way, or when it can't be read.
    pub fn ask(&mut self, args: &[(&str, Value)], js: &str) -> Option<Value> {
        let world = self.world.filter(|_| self.messages <= MESSAGES)?;
        let names = args.iter().map(|a| a.0).collect::<Vec<_>>().join(",");
        let args: Vec<Value> = args.iter().map(|a| json!({"value": a.1})).collect();
        let r = self.call("Runtime.callFunctionOn", json!({"functionDeclaration": format!("function({names}){{{js}}}"), "executionContextId": world, "arguments": args, "returnByValue": true}), Duration::from_secs(12)).ok()?;
        if r["exceptionDetails"].is_null() { Some(r["result"]["value"].clone()) } else { None }
    }
    pub fn click(&mut self, x: f64, y: f64) -> Result<(), String> {
        for (what, n) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 1)] {
            let b = if n == 1 { "left" } else { "none" };
            // A page that is busy with the click for long is still a page.
            self.soft("Input.dispatchMouseEvent", json!({"type": what, "x": x, "y": y, "button": b, "buttons": (what == "mousePressed") as u8, "clickCount": n}))?;
        }
        Ok(())
    }
    pub fn key(&mut self, name: &str) -> Result<(), String> {
        let k = keys::parse(name)?;
        for down in [true, false] {
            let mut e = json!({"type": if !down { "keyUp" } else if k.text.is_some() { "keyDown" } else { "rawKeyDown" }, "key": k.key, "code": k.code, "windowsVirtualKeyCode": k.vk, "nativeVirtualKeyCode": k.vk, "modifiers": k.modifiers});
            if let Some(t) = k.text.as_ref().filter(|_| down) {
                e["text"] = json!(t);
            }
            self.soft("Input.dispatchKeyEvent", e)?;
        }
        Ok(())
    }
    /// What the window shows, as PNG.
    pub fn picture(&mut self) -> Option<Vec<u8>> {
        let r = self.call("Page.captureScreenshot", json!({"format": "png"}), Duration::from_secs(20)).ok()?;
        ws::b64_decode(r["data"].as_str()?).ok()
    }
    fn send(&mut self, method: &str, params: Value, session: Option<&str>) -> Result<u64, String> {
        self.next += 1;
        let mut m = json!({"id": self.next, "method": method, "params": params});
        let s = session.unwrap_or(&self.session);
        // What is for the whole browser goes without the page's name.
        if !s.is_empty() && !method.starts_with("Browser.") && (!method.starts_with("Target.") || method == "Target.setAutoAttach") {
            m["sessionId"] = json!(s);
        }
        self.ws.send_text(&m.to_string())?;
        Ok(self.next)
    }
    /// Goes on when no answer comes. The page may be busy, or gone.
    fn soft(&mut self, method: &str, params: Value) -> Result<(), String> {
        match self.call(method, params, Duration::from_secs(8)) {
            Err(e) if self.halted() => Err(e),
            _ => Ok(()),
        }
    }
    fn call(&mut self, method: &str, params: Value, most: Duration) -> Result<Value, String> {
        let id = self.send(method, params, None)?;
        let end = Instant::now() + most;
        loop {
            let Some(v) = self.hear(end)? else { return Err(format!("The hidden browser took too long to answer ({method}).")) };
            if v["id"].as_u64() == Some(id) {
                return match v["error"]["message"].as_str() {
                    Some(e) => Err(format!("The hidden browser refused: {e} ({method}).")),
                    None => Ok(v["result"].clone()),
                };
            }
        }
    }
    /// Listens for a while.
    pub fn pump(&mut self, t: Duration) -> Result<(), String> {
        let end = Instant::now() + t;
        while self.hear(end)?.is_some() {}
        Ok(())
    }
    /// The next message. What happened on the page is taken care of here.
    fn hear(&mut self, end: Instant) -> Result<Option<Value>, String> {
        let Some(t) = self.ws.recv_text(&self.stop, end)? else { return Ok(None) };
        let v: Value = serde_json::from_str(&t).unwrap_or_default();
        if let Some(m) = v["method"].as_str() {
            self.event(m, &v["params"], v["sessionId"].as_str().unwrap_or("") == self.session);
        }
        Ok(Some(v))
    }
    fn event(&mut self, method: &str, p: &Value, mine: bool) {
        let w = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let main = p["frameId"].as_str() == Some(&self.frame);
        match method {
            "Target.attachedToTarget" => {
                let (i, s) = (&p["targetInfo"], w("sessionId"));
                if i["targetId"].as_str() == Some(&self.target) {
                    return;
                }
                if i["type"] == "page" {
                    let _ = self.send("Target.closeTarget", json!({"targetId": i["targetId"]}), None);
                } else {
                    let _ = self.send("Runtime.runIfWaitingForDebugger", json!({}), Some(&s));
                }
            }
            "Browser.downloadWillBegin" => self.note(format!("The page started a download: {}. Not saved here.", w("suggestedFilename"))),
            _ if !mine => {}
            "Inspector.targetCrashed" => {
                self.gone = true;
                self.failed = "the page crashed or used too much memory.".into();
            }
            "Runtime.bindingCalled" if w("name") == "__roninSay" => {
                let Ok(Value::Array(l)) = serde_json::from_str(&w("payload")) else { return };
                let l: Vec<&str> = l.iter().filter_map(Value::as_str).collect();
                match l[..] {
                    ["+", _] => self.open += 1,
                    ["-", _] => self.open = self.open.saturating_sub(1),
                    [k, t] => self.note(format!("{k}: {t}")),
                    _ => {}
                }
            }
            "Runtime.executionContextCreated" => {
                let c = &p["context"];
                if c["name"] == "ronin" && c["auxData"]["frameId"].as_str() == Some(&self.frame) {
                    self.world = c["id"].as_i64();
                }
            }
            "Runtime.executionContextsCleared" => self.world = None,
            "Runtime.executionContextDestroyed" if p["executionContextId"].as_i64() == self.world => self.world = None,
            "Page.frameStartedLoading" if main => (self.loading, self.open) = (true, 0),
            "Page.frameStoppedLoading" if main => self.loading = false,
            "Page.frameNavigated" if p["frame"]["id"].as_str() == Some(&self.frame) => {
                self.url = Url::parse(p["frame"]["unreachableUrl"].as_str().or(p["frame"]["url"].as_str()).unwrap_or("")).ok();
            }
            "Page.navigatedWithinDocument" if main => self.url = Url::parse(&w("url")).ok(),
            "Page.frameRequestedNavigation" if main => {
                let to = w("url");
                self.form = if w("reason").starts_with("formSubmission") { to.clone() } else { String::new() };
                let kind = to.split(':').next().unwrap_or("").to_lowercase();
                if !["http", "https", "about", "blob", "data", "file", "javascript"].contains(&kind.as_str()) {
                    self.note(format!("A link opens another app ({}). Not followed here.", crate::text::first(&to, 80)));
                }
            }
            "Page.windowOpen" => {
                let to = w("url");
                self.note(format!("The page opened a new window: {}", crate::text::first(&to, 160)));
                self.follow = Some(to).filter(|t| !t.is_empty() && t != "about:blank");
            }
            "Page.fileChooserOpened" => self.note("The page asked for a file to upload. Not given here.".into()),
            "Page.javascriptDialogOpening" => {
                self.messages += 1;
                let (kind, m, given) = (w("type"), w("message"), w("defaultPrompt"));
                let m = crate::text::first(&m, 300);
                let given = if given.is_empty() { "test".into() } else { given };
                match kind.as_str() {
                    "alert" => self.note(format!("The page showed a message: \"{m}\" (OK pressed)")),
                    "prompt" => self.note(format!("The page asked: \"{m}\" (answered \"{given}\")")),
                    "beforeunload" => {}
                    _ => self.note(format!("The page asked: \"{m}\" (OK pressed)")),
                }
                if self.messages == MESSAGES {
                    self.note("The page never stops showing messages.".into());
                }
                let _ = self.send("Page.handleJavaScriptDialog", json!({"accept": true, "promptText": given}), None);
            }
            "Network.requestWillBeSent" if main && p["type"] == "Document" => self.doc = w("requestId"),
            "Network.responseReceived" if main && p["type"] == "Document" => {
                let r = &p["response"];
                self.status = r["status"].as_u64().unwrap_or(0) as u16;
                // The wall answers in the place of a server that isn't there.
                if let Some(why) = r["headers"].as_object().and_then(|h| h.iter().find(|x| x.0.eq_ignore_ascii_case("x-ronin"))).filter(|_| self.status == 502) {
                    self.failed = why.1.as_str().unwrap_or("no answer.").into();
                }
            }
            "Network.loadingFailed" if p["type"] == "Document" && w("requestId") == self.doc => {
                let e = w("errorText");
                if e != "net::ERR_ABORTED" && p["canceled"] != true {
                    self.fail(&e, None);
                }
            }
            "Fetch.requestPaused" => {
                let ok = match Url::parse(p["request"]["url"].as_str().unwrap_or("")) {
                    Err(_) => false,
                    // A part of a page file, or a frame in a page: the wall and the folder decide.
                    Ok(u) if !main || p["resourceType"] != "Document" => u.scheme() != "file" || self.inside(&u),
                    Ok(u) => {
                        let form = !self.form.is_empty() && Url::parse(&self.form).is_ok_and(|f| f.host() == u.host()) || p["request"]["method"] == "POST";
                        match (self.way)(self, &u, form) {
                            Ok(()) => true,
                            Err(n) => {
                                if !n.is_empty() {
                                    self.note(n);
                                }
                                false
                            }
                        }
                    }
                };
                let _ = if ok { self.send("Fetch.continueRequest", json!({"requestId": p["requestId"]}), None) } else { self.send("Fetch.failRequest", json!({"requestId": p["requestId"], "errorReason": "Aborted"}), None) };
            }
            _ => {}
        }
    }
    /// A file next to the page that was opened, and none that holds keys.
    pub fn inside(&self, u: &Url) -> bool {
        let Ok(p) = u.to_file_path() else { return false };
        let p = crate::paths::real(&crate::paths::tidy(&p));
        self.root.as_ref().is_some_and(|r| crate::paths::under(&p, &crate::paths::real(r))) && !crate::files::closed(&p)
    }
    /// It crashed or never stops showing messages, so nothing can be done with it any more.
    pub fn stuck(&self) -> bool {
        self.messages > MESSAGES || self.gone
    }
    /// Each step may bring messages of its own.
    pub fn calm(&mut self) {
        if !self.stuck() {
            self.messages = 0;
        }
    }
}
/// This page on paper, A4, with numbers at the foot. It can ask nobody for anything.
pub fn paper(html: &str, stop: &Stop) -> Result<Vec<u8>, String> {
    let mut p = Page::new(stop, false, |_, _, _| Err(String::new()))?;
    let s = Duration::from_secs(60);
    p.call("Page.setDocumentContent", json!({"frameId": p.frame, "html": html}), s)?;
    // 2 cm around, as in the Word file.
    let cm = 2.0 / 2.54;
    let foot = "<div style='width:100%;text-align:center;font:9pt Arial,sans-serif;color:#6b7280'>Page <span class=pageNumber></span> of <span class=totalPages></span></div>";
    let r = p.call("Page.printToPDF", json!({"printBackground": true, "paperWidth": 21.0 / 2.54, "paperHeight": 29.7 / 2.54, "marginTop": cm, "marginBottom": cm, "marginLeft": cm, "marginRight": cm, "displayHeaderFooter": true, "headerTemplate": "<span></span>", "footerTemplate": foot}), s)?;
    ws::b64_decode(r["data"].as_str().unwrap_or("")).ok().filter(|b| b.starts_with(b"%PDF-")).ok_or("the hidden browser made no PDF.".into())
}
impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.send("Target.disposeBrowserContext", json!({"browserContextId": self.context}), None);
        self.ws.close();
    }
}
