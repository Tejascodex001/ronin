use super::*;
use std::collections::HashMap;

pub(super) const SAFE: &str =
    "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n";
const PAGE: &str = include_str!("../../../app/remote/phone.html");
const MANIFEST: &str = r##"{"name":"Ronin","short_name":"Ronin","display":"standalone","start_url":"/","background_color":"#140C0F","theme_color":"#140C0F","icons":[{"src":"/icon.png","sizes":"512x512","type":"image/png"}]}"##;
const BAD: (u16, &str) = (400, "I didn't understand that.");
const MISSING: (u16, &str) = (404, "Nothing here.");
const LOST: (u16, &str) = (401, "This phone isn't connected any more.");

// Both clients send flat objects. Keep deeply nested JSON off the worker stack.
fn shallow(bytes: &[u8]) -> bool {
    let mut depth = 0u8;
    let mut quoted = false;
    let mut it = bytes.iter();
    while let Some(b) = it.next() {
        match *b {
            b'\\' if quoted => {
                it.next();
            }
            b'"' => quoted = !quoted,
            b'[' | b'{' if !quoted => {
                depth += 1;
                if depth > 8 {
                    return false;
                }
            }
            b']' | b'}' if !quoted => depth = depth.saturating_sub(1),
            _ => (),
        }
    }
    true
}

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}
fn token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_|`~".contains(&b)
}
impl Request {
    fn read(mut c: &TcpStream) -> Option<Self> {
        let end = Instant::now() + Duration::from_secs(12);
        let mut data = vec![];
        let mut buf = [0; 4096];
        let mut more = |data: &mut Vec<u8>| {
            c.set_read_timeout(Some(end.checked_duration_since(Instant::now())?)).ok()?;
            let n = c.read(&mut buf).ok()?;
            if n == 0 {
                return None;
            }
            data.extend_from_slice(&buf[..n]);
            Some(())
        };
        let mut from = 0;
        let cut = loop {
            more(&mut data)?;
            if let Some(i) = data[from..].windows(4).position(|b| b == b"\r\n\r\n") {
                break from + i;
            }
            if data.len() > 8195 {
                return None;
            }
            from = data.len().saturating_sub(3);
        };
        if cut > 8192 {
            return None;
        }
        let mut lines = std::str::from_utf8(&data[..cut]).ok()?.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let method = first.next()?.to_owned();
        let path = first.next()?;
        if method.is_empty()
            || !method.bytes().all(token)
            || !path.starts_with('/')
            || !path.bytes().all(|b| b.is_ascii_graphic())
            || !matches!(first.next()?, "HTTP/1.0" | "HTTP/1.1")
            || first.next().is_some()
        {
            return None;
        }
        let path = path.split('?').next()?.to_owned();
        let mut headers = HashMap::new();
        for line in lines {
            let (k, v) = line.split_once(':')?;
            if k.is_empty()
                || !k.bytes().all(token)
                || v.bytes().any(|b| b.is_ascii_control() && b != 9)
                || headers.insert(k.to_ascii_lowercase(), v.trim_matches([' ', '\t']).to_owned()).is_some()
            {
                return None;
            }
        }
        if headers.contains_key("transfer-encoding") {
            return None;
        }
        let len = headers.get("content-length").map(String::as_str).unwrap_or("0");
        if !len.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let len = len.parse::<usize>().ok()?;
        if len > 32768 || cut + 4 + len > 40960 {
            return None;
        }
        let mut body = data.split_off(cut + 4);
        while body.len() < len {
            more(&mut body)?;
        }
        if body.len() != len || std::str::from_utf8(&body).is_err() {
            return None;
        }
        Some(Self { method, path, headers, body })
    }
    fn header(&self, k: &str) -> &str {
        self.headers.get(k).map(String::as_str).unwrap_or("")
    }
}
fn header(mut c: &TcpStream, status: u16, kind: &str, len: u64, extra: &str) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Internal Server Error",
    };
    c.write_all(
        format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {len}\r\n{SAFE}{extra}Connection: close\r\n\r\n")
            .as_bytes(),
    )
}
fn body(mut c: &TcpStream, status: u16, kind: &str, data: &[u8], extra: &str) -> io::Result<()> {
    header(c, status, kind, data.len() as u64, extra)?;
    c.write_all(data)
}
fn answer(c: &TcpStream, a: Answer) -> io::Result<()> {
    let (status, j) = match a {
        Ok(j) => (200, j),
        Err((n, msg)) => (n, json!({"error":msg})),
    };
    body(c, status, "application/json", &serde_json::to_vec(&j)?, "")
}

impl Phone {
    pub(super) fn serve(&self, l: &Line) -> io::Result<()> {
        let mut c = &l.socket;
        c.set_write_timeout(Some(Duration::from_secs(12)))?;
        let Some(q) = Request::read(c) else {
            return answer(c, Err(BAD));
        };
        let at = l.at.to_string();
        if q.header("host") != at || q.headers.get("origin").is_some_and(|o| o != &format!("http://{at}")) {
            return answer(c, Err((403, "Wrong address.")));
        }
        let apk = || std::env::current_exe().ok().map(|p| p.with_file_name("ronin.apk"));
        let route = (q.method.as_str(), q.path.as_str());
        match route {
            ("GET", "/") => {
                let nonce = hex(&random::<16>()?);
                let has = apk().is_some_and(|p| p.is_file());
                let page = PAGE.replace("On the Mac, open Ronin's Settings, Phone, and press", "On the PC, right-click Ronin's icon beside the clock, open Phone, and click").replace("Mac", "PC").replace("NONCE", &nonce).replace("HAS_APP", if has { "true" } else { "false" });
                let rules = format!("Content-Security-Policy: default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; connect-src 'self'; img-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n");
                return body(c, 200, "text/html; charset=utf-8", page.as_bytes(), &rules);
            }
            ("GET", "/icon.png") => return body(c, 200, "image/png", include_bytes!("phone.png"), ""),
            ("GET", "/app.json") => return body(c, 200, "application/manifest+json", MANIFEST.as_bytes(), ""),
            ("GET", "/ronin.apk") => {
                let Some(f) = apk().and_then(|p| fs::File::open(p).ok()) else {
                    return answer(c, Err(MISSING));
                };
                let size = f.metadata()?.len();
                header(c, 200, "application/vnd.android.package-archive", size, "")?;
                return io::copy(&mut f.take(size), &mut c).map(|_| ());
            }
            ("POST", "/pair" | "/hello" | "/do") | ("GET", "/events") => (),
            _ => return answer(c, Err(MISSING)),
        }
        let j = if shallow(&q.body) { serde_json::from_slice(&q.body).unwrap_or(Value::Null) } else { Value::Null };
        let mut s = lock(&self.state);
        if s.stopped || l.closed.load(SeqCst) {
            return Ok(());
        }
        let result = match q.path.as_str() {
            "/pair" => self.pair(&mut s, &j),
            "/hello" => self.hello(&s, &j, l.at),
            _ => {
                let Some(id) = self.owner(&mut s, q.header("authorization")) else {
                    drop(s);
                    return answer(c, Err(LOST));
                };
                if q.path == "/events" {
                    for old in s
                        .lines
                        .iter()
                        .rev()
                        .filter(|x| x.streaming.load(SeqCst) && x.device.get() == Some(&id) && !x.closed.load(SeqCst))
                        .skip(2)
                    {
                        old.close();
                    }
                    let _ = l.device.set(id);
                    l.streaming.store(true, SeqCst);
                    let after = s.published;
                    s.dirty = true;
                    self.signal.notify_all();
                    drop(s);
                    return self.events(l, after);
                }
                let _ = l.device.set(id.clone());
                drop(s);
                return answer(c, self.act(l, &id, &j));
            }
        };
        drop(s);
        answer(c, result)
    }
}
