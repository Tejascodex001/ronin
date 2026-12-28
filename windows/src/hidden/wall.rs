//! The only way out for a hidden page. Everything it asks for comes through here, also what a script, a detour or a worker asks for,
//! so a page from the net can't reach this PC or the network around it, whatever name it gives an address.
use crate::web::private;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct Rules {
    /// The page is one of yours: a file, or a server on this PC. Only then may it ask this PC for more.
    pub home: AtomicBool,
    /// Places in your network that you said yes to, as "host:port".
    pub agreed: Mutex<HashSet<String>>,
    /// Why there was no answer from a place.
    why: Mutex<HashMap<String, String>>,
    /// The browser's own door.
    shut: u16,
    over: AtomicBool,
}
impl Rules {
    pub fn why(&self, host: &str, port: u16) -> Option<String> {
        self.why.lock().unwrap().get(&format!("{host}:{port}")).cloned()
    }
    fn dial(&self, host: &str, port: u16) -> Result<TcpStream, String> {
        let (home, place) = (self.home.load(SeqCst), format!("{host}:{port}"));
        let l: Vec<SocketAddr> = (host.trim_matches(['[', ']']), port).to_socket_addrs().map(Iterator::collect).unwrap_or_default();
        if l.is_empty() {
            return Err(format!("there is no site called {host}."));
        }
        let agreed = home && self.agreed.lock().unwrap().contains(&place);
        for a in &l {
            let here = a.ip().is_loopback();
            if here && (!home || port == self.shut) || !here && !agreed && private(a.ip()) {
                return Err(format!("{place} is inside your network, and this page may not go there."));
            }
            // The tests never go out to the net.
            if !here && !agreed && (cfg!(test) || crate::config::trial().is_some()) {
                return Err("no answer.".into());
            }
        }
        // To exactly the addresses that were looked at, so the name can't change its meaning in between.
        l.iter().find_map(|a| TcpStream::connect_timeout(a, Duration::from_secs(8)).ok()).ok_or_else(|| format!("nothing answers at {place}."))
    }
}
/// Does this name lead into your own network? One that leads nowhere does not.
pub fn inside(host: &str, port: u16) -> bool {
    (host.trim_matches(['[', ']']), port).to_socket_addrs().is_ok_and(|mut l| l.any(|a| private(a.ip())))
}
pub struct Wall {
    pub rules: Arc<Rules>,
    pub port: u16,
}
impl Wall {
    pub fn new(shut: u16) -> Result<Wall, String> {
        let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = l.local_addr().map_err(|e| e.to_string())?.port();
        let rules = Arc::new(Rules { shut, ..Default::default() });
        let r = rules.clone();
        thread(move || {
            for c in l.incoming() {
                if r.over.load(SeqCst) {
                    break;
                }
                if let Ok(c) = c {
                    let r = r.clone();
                    let _ = thread(move || serve(c, &r));
                }
            }
        })?;
        Ok(Wall { rules, port })
    }
}
impl Drop for Wall {
    fn drop(&mut self) {
        self.rules.over.store(true, SeqCst);
        let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], self.port).into(), Duration::from_millis(300));
    }
}
fn thread(f: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new().stack_size(128 << 10).spawn(f).map(|_| ()).map_err(|e| e.to_string())
}
/// The first lines of a request, and what came behind them already.
fn head(c: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let (mut b, mut part) = (vec![], [0u8; 4096]);
    loop {
        let n = c.read(&mut part).ok().filter(|n| *n > 0)?;
        b.extend_from_slice(&part[..n]);
        if let Some(i) = b.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = b.split_off(i + 4);
            return String::from_utf8(b).ok().map(|h| (h, rest));
        }
        if b.len() > 256 << 10 {
            return None;
        }
    }
}
fn split(place: &str) -> Option<(String, u16)> {
    let (h, p) = place.rsplit_once(':')?;
    Some((h.to_lowercase(), p.parse().ok()?))
}
fn serve(mut c: TcpStream, r: &Rules) {
    let _ = c.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = c.set_nodelay(true);
    let Some((head, rest)) = head(&mut c) else { return };
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (Some(way), Some(what)) = (first.next(), first.next()) else { return };
    let tunnel = way == "CONNECT";
    let u = url::Url::parse(what).ok();
    let place = if tunnel { split(what) } else { u.as_ref().and_then(|u| Some((u.host_str()?.to_lowercase(), u.port_or_known_default()?))) };
    let Some((host, port)) = place else { return };
    let mut s = match r.dial(&host, port) {
        Ok(s) => s,
        Err(why) => {
            r.why.lock().unwrap().insert(format!("{host}:{port}"), why.clone());
            let _ = c.write_all(format!("HTTP/1.1 502 No\r\nX-Ronin: {why}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
            return;
        }
    };
    let _ = s.set_nodelay(true);
    let ok = if tunnel {
        c.write_all(b"HTTP/1.1 200 OK\r\n\r\n").is_ok()
    } else {
        // One line for one request, so the next one, for another place perhaps, is looked at again.
        let u = u.unwrap();
        let path = &u[url::Position::BeforePath..url::Position::AfterQuery];
        let mut h = format!("{way} {path} HTTP/1.1\r\n");
        for l in head.lines().skip(1).filter(|l| !l.is_empty()) {
            let k = l.split(':').next().unwrap_or("").to_lowercase();
            if !["proxy-connection", "connection", "proxy-authorization"].contains(&k.as_str()) {
                h += l;
                h += "\r\n";
            }
        }
        s.write_all(format!("{h}Connection: close\r\n\r\n").as_bytes()).is_ok()
    };
    if !ok || s.write_all(&rest).is_err() {
        return;
    }
    let _ = c.set_read_timeout(None);
    let (Ok(mut c2), Ok(mut s2)) = (c.try_clone(), s.try_clone()) else { return };
    let up = thread(move || {
        let _ = std::io::copy(&mut c2, &mut s2);
        let _ = s2.shutdown(Shutdown::Write);
    });
    if up.is_ok() {
        let _ = std::io::copy(&mut s, &mut c);
    }
    let _ = c.shutdown(Shutdown::Both);
    let _ = s.shutdown(Shutdown::Both);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn get(w: &Wall, what: &str) -> String {
        let mut c = TcpStream::connect(("127.0.0.1", w.port)).unwrap();
        c.write_all(what.as_bytes()).unwrap();
        let mut s = String::new();
        let _ = c.read_to_string(&mut s);
        s
    }
    #[test]
    fn only_a_page_of_yours_reaches_this_pc() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let p = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut c = c;
                let h = super::head(&mut c).unwrap().0;
                let _ = c.write_all(format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{h}").as_bytes());
            }
        });
        let w = Wall::new(9).unwrap();
        let ask = format!("GET http://localhost:{p}/a?b=1 HTTP/1.1\r\nHost: localhost:{p}\r\nProxy-Connection: keep-alive\r\n\r\n");
        assert!(get(&w, &ask).starts_with("HTTP/1.1 502"));
        assert!(w.rules.why("localhost", p).unwrap().contains("inside your network"));
        w.rules.home.store(true, SeqCst);
        let r = get(&w, &ask);
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("GET /a?b=1 HTTP/1.1") && !r.contains("Proxy-") && r.contains("Connection: close"), "{r}");
        let r = get(&w, &format!("CONNECT 127.0.0.1:{p} HTTP/1.1\r\n\r\nGET /tunnel HTTP/1.1\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 200 OK\r\n\r\nHTTP/1.1 200 OK") && r.contains("GET /tunnel"), "{r}");
        // Its own door, the network around and the net stay shut.
        for a in ["CONNECT 127.0.0.1:9 HTTP/1.1\r\n\r\n", "CONNECT 192.168.1.1:80 HTTP/1.1\r\n\r\n", "CONNECT [fd00::1]:80 HTTP/1.1\r\n\r\n", "GET http://169.254.169.254/x HTTP/1.1\r\n\r\n", "CONNECT 8.8.8.8:443 HTTP/1.1\r\n\r\n"] {
            assert!(get(&w, a).starts_with("HTTP/1.1 502"), "{a}");
        }
    }
}
