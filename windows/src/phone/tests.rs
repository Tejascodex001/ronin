use super::*;
use std::io::{BufRead, BufReader};

#[derive(Default)]
struct Fake {
    view: Mutex<Snapshot>,
    orders: Mutex<Vec<Order>>,
    picks: Mutex<Vec<Option<String>>>,
}
impl Host for Fake {
    fn snapshot(&self) -> Snapshot {
        lock(&self.view).clone()
    }
    fn send(&self, o: Order) {
        if matches!(&o,Order::Ask(t) if t=="panic") {
            panic!("host failed");
        }
        lock(&self.orders).push(o);
    }
    fn pick(&self, _: u64, id: Option<String>) {
        lock(&self.picks).push(id);
    }
}
struct Test {
    p: Arc<Phone>,
    host: Arc<Fake>,
    at: SocketAddr,
    dir: PathBuf,
}
impl Drop for Test {
    fn drop(&mut self) {
        self.p.stop();
        let _ = fs::remove_dir_all(&self.dir);
    }
}
type Stream = BufReader<TcpStream>;
fn event(r: &mut Stream) -> Value {
    let mut line = String::new();
    assert!(r.read_line(&mut line).unwrap() > 0);
    serde_json::from_str(&line).unwrap()
}
impl Test {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("ronin-phone-{}", hex(&random::<12>().unwrap())));
        let host = Arc::new(Fake::default());
        let p = Phone::listen(host.clone(), &dir, 0).unwrap();
        let at = p.addresses()[0];
        Self { p, host, at, dir }
    }
    fn socket(&self) -> TcpStream {
        let c = TcpStream::connect(self.at).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        c
    }
    fn raw(&self, data: &[u8]) -> Vec<u8> {
        let mut c = self.socket();
        let _ = c.write_all(data);
        let _ = c.shutdown(Shutdown::Write);
        let mut out = vec![];
        if let Err(e) = c.read_to_end(&mut out) {
            assert!(matches!(e.kind(), std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted), "{e}");
        }
        out
    }
    fn get(&self, path: &str) -> Vec<u8> {
        self.raw(format!("GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", self.at).as_bytes())
    }
    fn post(&self, path: &str, key: &str, j: Value, page: bool, status: u16) -> Value {
        let b = j.to_string();
        let mut h = format!("POST {path} HTTP/1.1\r\nHost: {}\r\nConnection: Keep-Alive\r\nContent-Length: {}\r\n", self.at, b.len());
        if !key.is_empty() {
            h += &format!("Authorization: Bearer {key}\r\n");
        }
        if page {
            h += &format!("Origin: http://{}\r\nContent-Type: text/plain;charset=UTF-8\r\n", self.at);
        } else {
            h += "Content-Type: application/x-www-form-urlencoded\r\n";
        }
        let r = String::from_utf8(self.raw(format!("{h}\r\n{b}").as_bytes())).unwrap();
        assert!(r.starts_with(&format!("HTTP/1.1 {status} ")), "{r}");
        assert!(r.contains(http::SAFE));
        let (head, body) = r.split_once("\r\n\r\n").unwrap();
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        let v: Value = serde_json::from_str(body).unwrap();
        assert!(status == 200 || v["error"].is_string());
        v
    }
    fn pair(&self, page: bool) -> String {
        let code = self.p.new_code().unwrap();
        assert_eq!(code.len(), 12);
        let said = format!("{}-{}-{}", &code[..4], &code[4..8], &code[8..]).to_lowercase();
        let j = self.post("/pair", "", json!({"code":said,"name":"  Test\nPhone "}), page, 200);
        assert!(j["mac"].is_string());
        assert!(!self.p.pairing());
        self.post("/pair", "", json!({"code":code}), page, 403);
        field(&j, "key").into()
    }
    fn follow(&self, key: &str) -> Stream {
        let mut c = self.socket();
        write!(c, "GET /events HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {key}\r\n\r\n", self.at).unwrap();
        let mut r = BufReader::new(c);
        let mut h = String::new();
        while !h.ends_with("\r\n\r\n") {
            assert!(r.read_line(&mut h).unwrap() > 0);
        }
        assert_eq!(h, format!("HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\n{}Connection: close\r\n\r\n", http::SAFE));
        r
    }
}

#[test]
fn android_and_page() {
    assert_eq!(proof("example", "0123456789abcdef|127.0.0.1:12345"), "5d6e2261d3cecd67f787b529faf8a708ba43a23bdfe5294757494f1c8ae2d636");
    let mut t = Test::new();
    let key = t.pair(false);
    let (id, secret) = key.split_once('.').unwrap();
    assert_eq!((id.len(), secret.len()), (16, 64));
    assert_eq!(t.p.devices()[0].name, "TestPhone");
    assert!(!fs::read_to_string(&t.p.file).unwrap().contains(secret));
    t.p.stop();
    t.p = Phone::listen(t.host.clone(), &t.dir, 0).unwrap();
    t.at = t.p.addresses()[0];
    let nonce = "0123456789abcdef".repeat(3);
    let hello = t.post("/hello", "", json!({"id":id,"nonce":nonce}), false, 200);
    assert_eq!(hello["proof"], proof(secret, &format!("{nonce}|{}", t.at)));
    t.post("/hello", "", json!({"id":id,"nonce":"short"}), false, 404);
    let web = t.pair(true);
    let mut a = t.follow(&key);
    let mut b = t.follow(&web);
    let start = event(&mut a);
    assert_eq!(start, event(&mut b));
    assert_eq!(start["past"], json!([]));
    assert_eq!(start["mac"], hello["mac"]);
    let say = json!({"key":"0123456789abcdef01234567","do":"say","text":" Hello ","about":""});
    for _ in 0..2 {
        t.post("/do", &web, say.clone(), true, 200);
    }
    assert_eq!(lock(&t.host.orders).len(), 1);
    assert!(matches!(&lock(&t.host.orders)[0],Order::Ask(s) if s=="Hello"));
    *lock(&t.host.view) = Snapshot {
        turn: 1,
        you: "Hello".into(),
        busy: true,
        mood: "asking".into(),
        steps: vec!["Testing".into(); 35],
        ask: Some((7, "Continue?".into(), "a".repeat(6010))),
        ..Default::default()
    };
    t.p.changed();
    let q = event(&mut a);
    assert_eq!(q, event(&mut b));
    assert_eq!(q["now"]["steps"].as_array().unwrap().len(), 30);
    assert!(q.get("past").is_none() && q["busy"] == true && field(&q["ask"], "detail").contains("10 more"));
    let about = &q["ask"]["id"];
    for action in ["yes", "no", "say", "pick"] {
        t.post("/do", &web, json!({"key":"abcdefgh","do":action,"about":"old","text":"hello"}), true, 409);
    }
    for (i, action) in ["yes", "no", "stop"].iter().enumerate() {
        let msg =
            json!({"key":format!("00000000-0000-4000-8000-00000000000{i}"),"do":action,"about":if i==2 {json!("")} else {about.clone()}});
        for _ in 0..2 {
            t.post("/do", &key, msg.clone(), false, 200);
        }
        let mut page = json!({"key":format!("0123456789abcdef0123456{i}"),"do":action});
        if i < 2 {
            page["about"] = about.clone();
        }
        t.post("/do", &web, page, true, 200);
    }
    assert!(matches!(
        &lock(&t.host.orders)[1..],
        [
            Order::Reply { id: 7, yes: true },
            Order::Reply { id: 7, yes: true },
            Order::Reply { id: 7, yes: false },
            Order::Reply { id: 7, yes: false },
            Order::Stop,
            Order::Stop
        ]
    ));
    *lock(&t.host.view) = Snapshot {
        turn: 2,
        choice: Some(Choice {
            id: 8,
            title: "Choose".into(),
            detail: String::new(),
            options: vec![("a".into(), "First".into(), "".into())],
        }),
        ..Default::default()
    };
    t.p.changed();
    let choice = event(&mut b);
    let about = &choice["choice"]["id"];
    assert_eq!(choice["choice"]["options"][0]["id"], "a");
    for (i, id) in [json!("bad"), json!("a"), Value::Null].iter().enumerate() {
        t.post("/do", &web, json!({"do":"pick","id":id,"about":about,"key":format!("abcdefgh{i}")}), true, if i == 0 { 400 } else { 200 });
    }
    assert_eq!(*lock(&t.host.picks), [Some("a".into()), None]);
    assert_eq!(event(&mut t.follow(&web))["past"][0]["you"], "Hello");
    t.p.clear();
    assert_eq!(event(&mut b)["past"], json!([]));
    t.p.forget(id).unwrap();
    t.post("/hello", "", json!({"id":id,"nonce":nonce}), false, 404);
    t.post("/do", &key, say, false, 401);
    assert!(t.get("/events").starts_with(b"HTTP/1.1 401"));
}

fn proof(secret: &str, data: &str) -> String {
    use super::auth::*;
    let hash = digest(None, secret.as_bytes()).unwrap();
    hex(&digest(Some(&hash), data.as_bytes()).unwrap())
}

#[test]
fn assets() {
    let t = Test::new();
    let page = || String::from_utf8(t.get("/")).unwrap();
    let html = page();
    let nonce = html.split("script-src 'nonce-").nth(1).unwrap().split('\'').next().unwrap();
    assert_eq!(nonce.len(), 32);
    assert_eq!(html.matches(&format!("nonce=\"{nonce}\"")).count(), 2);
    assert!(!page().contains(nonce));
    assert!(!html.contains("HAS_APP") && html.contains(http::SAFE));
    assert!(t.get("/icon.png").windows(8).any(|b| b == b"\x89PNG\r\n\x1a\n"));
    let manifest = String::from_utf8(t.get("/app.json")).unwrap();
    assert!(manifest.contains("application/manifest+json") && manifest.contains("/icon.png"));
    let apk = t.get("/ronin.apk");
    assert!(if html.contains("hasApp = true") { apk.starts_with(b"HTTP/1.1 200") } else { apk.starts_with(b"HTTP/1.1 404") });
    assert!(t.get("/unknown").starts_with(b"HTTP/1.1 404"));
}

#[test]
fn lockout_expiry_and_limits() {
    let t = Test::new();
    let wrong = || t.post("/pair", "", json!({"code":"wrong"}), false, 403);
    let good = t.p.new_code().unwrap();
    for _ in 0..6 {
        wrong();
    }
    assert!(t.p.pairing());
    wrong();
    assert!(!t.p.pairing());
    t.post("/pair", "", json!({"code":good}), false, 403);
    let late = t.p.new_code().unwrap();
    lock(&t.p.state).code.as_mut().unwrap().until = Instant::now();
    t.post("/pair", "", json!({"code":late}), false, 403);
    let key = t.pair(false);
    for (i, (len, status)) in [(0, 400), (8001, 400), (8000, 200)].into_iter().enumerate() {
        t.post("/do", &key, json!({"key":format!("abcdefgh{i}"),"do":"say","text":"x".repeat(len)}), true, status);
    }
    for len in [7, 65] {
        t.post("/do", &key, json!({"key":"x".repeat(len),"do":"stop"}), true, 400);
    }
    t.post("/do", &key, json!({"key":"abcdefgh","do":"settings"}), true, 400);
    let mut streams: Vec<_> = (0..4)
        .map(|_| {
            let mut r = t.follow(&key);
            event(&mut r);
            r
        })
        .collect();
    assert_eq!(streams[0].read(&mut [0]).unwrap(), 0);
    lock(&t.p.state).devices[0].seen = 0;
    t.post("/do", &key, json!({"key":"abcdefgh","do":"stop"}), true, 401);
    assert!(t.p.devices().is_empty());
    for _ in 0..12 {
        t.pair(false);
    }
    t.post("/pair", "", json!({"code":t.p.new_code().unwrap()}), false, 403);
    assert_eq!(t.p.devices().len(), 12);
}

#[test]
fn bad_requests() {
    let t = Test::new();
    for h in [
        "Host: example.invalid".to_string(),
        format!("Host: {}\r\nOrigin: null", t.at),
        format!("Host: {}\r\nOrigin: http://example.invalid", t.at),
    ] {
        assert!(t.raw(format!("GET / HTTP/1.1\r\n{h}\r\n\r\n").as_bytes()).starts_with(b"HTTP/1.1 403"));
    }
    for h in [
        "Host: x",
        "Content-Length: -1",
        "Content-Length: +2",
        "Content-Length: 32769",
        "Content-Length: 1\r\ncontent-length: 1",
        "Transfer-Encoding: chunked",
        "Transfer-Encoding : chunked",
        "Content-Length: 0\r\n Transfer-Encoding: chunked",
        "X: a\nX: b",
        "X: a\0",
        "X: a\rb",
    ] {
        assert!(t.raw(format!("POST /pair HTTP/1.1\r\nHost: {}\r\n{h}\r\n\r\n", t.at).as_bytes()).starts_with(b"HTTP/1.1 400"));
    }
    for raw in [
        b"GET / HTTP/1.1\r\nX: \xff\r\n\r\n".as_slice(),
        b"POST /pair HTTP/1.1\r\nContent-Length: 1\r\n\r\n\xff",
        b"POST /pair HTTP/1.1\r\nContent-Length: 0\r\n\r\nGET / HTTP/1.1\r\n\r\n",
        &[b'a'; 8196],
    ] {
        assert!(t.raw(raw).starts_with(b"HTTP/1.1 400"));
    }
    let deep = "[".repeat(16000) + &"]".repeat(16000);
    assert!(t
        .raw(format!("POST /do HTTP/1.1\r\nHost: {}\r\nContent-Length: 32000\r\n\r\n{deep}", t.at).as_bytes())
        .starts_with(b"HTTP/1.1 401"));
    let mut c = t.socket();
    write!(c, "GET /app.json HTTP/1.1\r\nHo").unwrap();
    write!(c, "st: {}\r\n\r\n", t.at).unwrap();
    assert!(eventual_ok(c));
    let key = t.pair(false);
    let panic = json!({"key":"abcdefgh","do":"say","text":"panic"});
    let _ = t.raw(
        format!(
            "POST /do HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {key}\r\nContent-Length: {}\r\n\r\n{panic}",
            t.at,
            panic.to_string().len()
        )
        .as_bytes(),
    );
    t.post("/do", &key, json!({"key":"abcdefgh","do":"stop"}), false, 200);
}
fn eventual_ok(mut c: TcpStream) -> bool {
    let mut r = String::new();
    c.read_to_string(&mut r).unwrap();
    r.starts_with("HTTP/1.1 200")
}

#[test]
fn slow_connections() {
    let t = Test::new();
    let sockets: Vec<_> = (0..40).map(|_| t.socket()).collect();
    let until = Instant::now() + Duration::from_secs(3);
    while lock(&t.p.state).lines.len() < 40 {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(t.get("/").is_empty());
    t.p.stop();
    drop(sockets);
    assert!(TcpListener::bind(t.at).is_ok());
}

#[test]
fn fuzz_requests() {
    let t = Test::new();
    let mut x = 761u32;
    let mut next = || {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        x as usize
    };
    let good = format!("POST /pair HTTP/1.1\r\nHost: {}\r\nContent-Length: 2\r\n\r\n{{}}", t.at);
    for i in 0..3000 {
        let mut data = good.as_bytes().to_vec();
        for _ in 0..=i % 8 {
            let k = next() % data.len();
            data[k] = (next() >> 16) as u8;
        }
        if i % 3 == 0 {
            data.truncate(next() % data.len());
        }
        let r = t.raw(&data);
        assert!(r.is_empty() || r.starts_with(b"HTTP/1.1 "));
    }
    assert!(t.get("/app.json").starts_with(b"HTTP/1.1 200"));
}
/// The page is the one of the Mac, only that it says PC. Where only the Windows part is fetched there is nothing to compare with.
#[test]
fn both_apps_show_the_same_page() {
    if let Ok(mac) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../app/remote/phone.html")) {
        assert_eq!(include_str!("phone.html").replace('\r', ""), mac.replace('\r', "").replace("Mac", "PC"));
    }
}
