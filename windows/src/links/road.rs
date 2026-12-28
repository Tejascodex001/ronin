//! The line to a service on the net. A sign-in travels over it, so it goes to the service's own address and nowhere else.
use super::Snag;
use crate::text::{first, has, swap};
use crate::wire::{agent_with, Stop};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::time::Duration;
use url::{Host, Url};

/// No answer may be longer.
pub const CAP: u64 = 4_000_000;

/// Text from a service is outside text. Hidden signs that could turn a line around or hide words are taken out before anyone reads it.
pub fn clean(s: &str, most: usize) -> String {
    let hidden = |c: char| c.is_control() && c != '\n' && c != '\t' || matches!(c as u32, 0xad | 0x600..=0x605 | 0x61c | 0x6dd | 0x70f | 0x180e | 0x200b..=0x200f | 0x202a..=0x202e | 0x2060..=0x206f | 0xfeff | 0xfff9..=0xfffb | 0xe000..=0xf8ff | 0xe0000..=0xe0fff | 0xf0000..=0x10ffff);
    let t: String = s.chars().take(most * 2).filter(|c| !hidden(*c)).collect();
    let t = t.trim();
    if t.chars().count() > most { format!("{}…", first(t, most)) } else { t.to_string() }
}
pub fn line(s: &str, most: usize) -> String {
    clean(&swap(s, r"\s+", " "), most)
}
fn local(u: &Url) -> bool {
    match u.host() {
        Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(i)) => i.is_loopback(),
        Some(Host::Ipv6(i)) => i.is_loopback(),
        None => false,
    }
}
/// https, or a server on this PC.
pub fn fine(u: &Url) -> bool {
    u.host_str().is_some_and(|h| !h.is_empty()) && u.username().is_empty() && u.password().is_none() && u.fragment().is_none() && (u.scheme() == "https" || u.scheme() == "http" && local(u))
}
/// An address that a server names. One on the internet has no business sending us to this PC or the home network.
pub fn fine_by(u: &Url, by: &Url) -> bool {
    let inside = match u.host() {
        Some(Host::Domain(d)) => local(u) || has(d, r"\.local$"),
        Some(Host::Ipv4(i)) => crate::web::private(i.into()),
        Some(Host::Ipv6(i)) => crate::web::private(i.into()),
        None => true,
    };
    fine(u) && (local(by) || !inside)
}
pub fn same(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme() && a.host() == b.host() && a.port_or_known_default() == b.port_or_known_default()
}

#[derive(Clone)]
pub struct Ask {
    pub how: &'static str,
    pub url: Url,
    pub head: Vec<(String, String)>,
    pub body: Vec<u8>,
}
#[derive(Default)]
pub struct Reply {
    pub status: u16,
    head: Vec<(String, String)>,
    pub body: Vec<u8>,
}
impl Reply {
    pub fn head(&self, k: &str) -> &str {
        self.head.iter().find(|h| h.0.eq_ignore_ascii_case(k)).map_or("", |h| &h.1)
    }
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }
    pub fn text(&self) -> String {
        line(&String::from_utf8_lossy(&self.body[..self.body.len().min(2000)]), 200)
    }
}
/// Keeps its lines open between two calls, for as long as the same stop sign holds.
pub struct Road {
    agent: ureq::Agent,
    pub stop: Stop,
}
impl Road {
    pub fn new(stop: &Stop) -> Road {
        Road { agent: agent_with(stop, 5, ureq::unversioned::resolver::DefaultResolver::default()), stop: stop.clone() }
    }
    fn trouble(&self, u: &Url, seconds: u64, e: &ureq::Error) -> Snag {
        if self.stop.load(std::sync::atomic::Ordering::SeqCst) {
            return Snag::Stopped;
        }
        let slow = matches!(e, ureq::Error::Timeout(_)) || matches!(e, ureq::Error::Io(i) if i.kind() == std::io::ErrorKind::TimedOut);
        Snag::Text(if slow { late(seconds) } else { format!("I can't reach {}: {}", u.host_str().unwrap_or("it"), line(&e.to_string(), 160)) })
    }
    /// A detour is followed only once, only on the same server, and only when it keeps the request as it is. Everything else could carry a sign-in away.
    fn begin(&self, a: &Ask, seconds: u64) -> Result<(ureq::Body, Reply, Url), Snag> {
        if !fine(&a.url) {
            return Err(Snag::Text("The address must start with https://.".into()));
        }
        let mut u = a.url.clone();
        for turn in 0..2 {
            let mut q = ureq::http::Request::builder().method(a.how).uri(u.as_str());
            for (k, v) in &a.head {
                q = q.header(k, v);
            }
            let q = q.body(a.body.clone()).map_err(|_| Snag::Text("That can't be sent.".into()))?;
            let q = self.agent.configure_request(q).max_redirects(0).timeout_global(Some(Duration::from_secs(seconds))).build();
            let r = self.agent.run(q).map_err(|e| self.trouble(&u, seconds, &e))?;
            let (p, body) = r.into_parts();
            let r = Reply { status: p.status.as_u16(), head: p.headers.iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect(), body: vec![] };
            if !(300..400).contains(&r.status) {
                return Ok((body, r, u));
            }
            match u.join(r.head("location")).ok().filter(|n| turn == 0 && [307, 308].contains(&r.status) && fine(n) && same(&a.url, n)) {
                Some(n) => u = n,
                None => break,
            }
        }
        Err(Snag::Text("It tried to send me on to another address. I don't follow that, because your sign-in could end up there.".into()))
    }
    fn rest(&self, mut from: impl Read, u: &Url, cap: u64, seconds: u64) -> Result<Vec<u8>, Snag> {
        let mut b = vec![];
        from.by_ref().take(cap + 1).read_to_end(&mut b).map_err(|e| self.cut(u, seconds, e))?;
        if b.len() as u64 > cap { Err(big()) } else { Ok(b) }
    }
    fn cut(&self, u: &Url, seconds: u64, e: std::io::Error) -> Snag {
        // ureq hides its own errors in these.
        if e.get_ref().is_some_and(|i| i.to_string().contains("timeout")) {
            return self.trouble(u, seconds, &ureq::Error::Io(std::io::ErrorKind::TimedOut.into()));
        }
        self.trouble(u, seconds, &ureq::Error::Io(e))
    }
    /// One small answer, such as a sign-in document.
    pub fn fetch(&self, a: &Ask, seconds: u64) -> Result<Reply, Snag> {
        let (mut b, mut r, u) = self.begin(a, seconds)?;
        r.body = self.rest(b.as_reader(), &u, 400_000, seconds)?;
        Ok(r)
    }
    /// One message and its answer, sent as JSON or as a stream of events. `heard` gets everything else the service says meanwhile.
    /// Leaving closes the stream, which is also how a service hears that it was cut off.
    pub fn ask(&self, a: &Ask, id: i64, seconds: u64, heard: &mut dyn FnMut(Value)) -> Result<(Reply, Option<Value>), Snag> {
        let (mut b, mut r, u) = self.begin(a, seconds)?;
        let mine = |m: &Value| m["method"].is_null() && m["id"] == id;
        if !(r.head("content-type").to_lowercase().contains("text/event-stream") && r.status < 300) {
            r.body = self.rest(b.as_reader(), &u, CAP, seconds)?;
            let j = r.json();
            let m = match j {
                Value::Array(l) => l.into_iter().find(mine),
                m if mine(&m) || !m["error"].is_null() && !m["jsonrpc"].is_null() => Some(m),
                _ => None,
            };
            return Ok((r, m));
        }
        let mut from = BufReader::new(b.as_reader().take(CAP));
        let (mut line, mut data, mut all) = (vec![], vec![], 0u64);
        loop {
            line.clear();
            let n = from.read_until(b'\n', &mut line).map_err(|e| self.cut(&u, seconds, e))? as u64;
            all += n;
            if all >= CAP {
                return Err(big());
            }
            if n == 0 {
                return Err(Snag::Text("It hung up before it answered.".into()));
            }
            while line.last().is_some_and(|c| [b'\n', b'\r'].contains(c)) {
                line.pop();
            }
            if line.is_empty() {
                if let Ok(m) = serde_json::from_slice::<Value>(&data) {
                    if mine(&m) {
                        return Ok((r, Some(m)));
                    }
                    heard(m);
                }
                data.clear();
            } else if let Some(d) = line.strip_prefix(b"data:") {
                if !data.is_empty() {
                    data.push(b'\n');
                }
                data.extend_from_slice(d);
            }
        }
    }
}
pub fn big() -> Snag {
    Snag::Text("The answer is too big. Ask for less at once.".into())
}
pub fn late(seconds: u64) -> String {
    format!("It took longer than {seconds} second{}, so I stopped waiting.", if seconds == 1 { "" } else { "s" })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_a_sign_in_may_go_to() {
        let u = |s: &str| Url::parse(s).unwrap();
        for s in ["https://mcp.notion.com/mcp", "http://127.0.0.1:80/mcp", "http://localhost/x"] {
            assert!(fine(&u(s)), "{s}");
        }
        for s in ["http://example.com/mcp", "https://me:pw@example.com/mcp", "ftp://example.com", "https://example.com/mcp#x", "file:///etc/passwd", "http://127.0.0.1.example.com/"] {
            assert!(!fine(&u(s)), "{s}");
        }
        let (net, home) = (u("https://a.example/mcp"), u("http://127.0.0.1:9/mcp"));
        for s in ["https://192.168.1.4/", "https://localhost/", "https://printer.local/", "https://[fd00::1]/", "https://10.0.0.1/x"] {
            assert!(!fine_by(&u(s), &net) && fine_by(&u(s), &home), "{s}");
        }
        assert!(same(&u("https://a.example/1"), &u("https://A.example:443/2")) && !same(&u("https://a.example"), &u("https://a.example:8443")));
        assert_eq!(clean("a\u{202e}b\u{200b}\u{1b}[31m\u{e0041} c\n", 50), "ab[31m c");
        assert_eq!(line(" a \n\n b ", 50), "a b");
        assert_eq!(clean("abcdef", 3), "abc…");
    }
}
