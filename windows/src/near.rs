//! Models near you: on this PC, and on your own computers in Tailscale if you use it. Looked for only when you ask, and nowhere else.
use crate::address::{place, Place};
use crate::config::Mind;
use crate::wire::{Stop, Wire};
use serde_json::Value;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PORTS: [(u16, &str); 5] = [(11434, "Ollama"), (1234, "LM Studio"), (8080, "llama.cpp"), (8000, "vLLM"), (8888, "Model server")];
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub name: String,
    pub url: String,
    /// "This PC", or what the other computer is called.
    pub place: String,
    pub models: Vec<String>,
}
impl Found {
    /// A brain made of it, with a name that none of yours has.
    pub fn mind(&self, model: &str, had: &[Mind]) -> Mind {
        let base = if self.place == HERE { self.name.clone() } else { format!("{} on {}", self.name, self.place) };
        let free = |n: &String| !had.iter().any(|m| m.name.eq_ignore_ascii_case(n));
        let name = std::iter::once(base.clone()).chain((2..).map(|i| format!("{base} {i}"))).find(free).unwrap();
        Mind { name, url: self.url.clone(), model: model.into(), kind: "openai".into(), ..Default::default() }
    }
}
const HERE: &str = "This PC";

pub fn look(stop: &Stop) -> Vec<Found> {
    let homes: Vec<(String, String)> = std::iter::once(("127.0.0.1".into(), HERE.into())).chain(status().map_or(vec![], |j| mates(&j))).collect();
    at(stop, &homes, &PORTS)
}
/// All of them at once: most don't answer, and each one of those takes the whole two seconds.
fn at(stop: &Stop, homes: &[(String, String)], ports: &[(u16, &str)]) -> Vec<Found> {
    let all: Vec<_> = homes.iter().take(20).flat_map(|h| ports.iter().map(move |p| (h, p))).collect();
    std::thread::scope(|s| {
        let l: Vec<_> = all
            .into_iter()
            .map(|((ip, home), (port, name))| {
                std::thread::Builder::new().stack_size(512 << 10).spawn_scoped(s, move || {
                    let m = Mind { name: name.to_string(), url: format!("http://{ip}:{port}/v1"), model: String::new(), kind: "openai".into(), ..Default::default() };
                    // No key goes there: nobody has said yet that it is one of yours.
                    let models: Vec<String> = Wire::new(stop.clone(), Box::new(|_| None), false).models(&m, 2.0).ok()?.into_iter().map(|x| x.id).collect();
                    (!models.is_empty()).then(|| Found { name: m.name, url: m.url, place: home.clone(), models })
                })
            })
            .collect();
        l.into_iter().filter_map(|t| t.ok()?.join().ok()?).collect()
    })
}
/// What Tailscale's own program says about your network. Nothing when it isn't there or doesn't answer soon.
fn status() -> Option<Value> {
    let exe = std::path::PathBuf::from(std::env::var_os("ProgramFiles")?).join("Tailscale").join("tailscale.exe");
    if !exe.is_file() || crate::config::trial().is_some() {
        return None;
    }
    let mut c = Command::new(exe);
    c.args(["status", "--json"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let mut p = c.spawn().ok()?;
    let mut out = p.stdout.take()?;
    let read = std::thread::spawn(move || {
        let mut t = vec![];
        let _ = std::io::Read::read_to_end(&mut std::io::Read::take(&mut out, 8_000_000), &mut t);
        t
    });
    let end = Instant::now() + Duration::from_secs(5);
    while !read.is_finished() {
        if Instant::now() > end {
            let _ = p.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = p.kill();
    let _ = p.wait();
    serde_json::from_slice(&read.join().ok()?).ok()
}
/// Your own computers that are on. Those of other people, and phones, are left alone.
fn mates(j: &Value) -> Vec<(String, String)> {
    let me = &j["Self"]["UserID"];
    if j["BackendState"] != "Running" || !me.is_i64() {
        return vec![];
    }
    let mut l: Vec<(String, String)> = j["Peer"]
        .as_object()
        .into_iter()
        .flat_map(|p| p.values())
        .filter(|p| p["UserID"] == *me && p["Online"] == true && !["iOS", "android", "tvOS"].contains(&p["OS"].as_str().unwrap_or("")))
        .filter_map(|p| {
            let ip = p["TailscaleIPs"].as_array()?.iter().filter_map(Value::as_str).find(|a| !a.contains(':'))?;
            (place(&format!("http://{ip}")) == Some(Place::Tailscale)).then(|| (ip.to_string(), p["HostName"].as_str().unwrap_or(ip).to_string()))
        })
        .collect();
    l.sort_by(|a, b| a.1.cmp(&b.1));
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_your_own_computers() {
        let p = |user: i64, on: bool, os: &str, ip: &str, name: &str| json!({"UserID": user, "Online": on, "OS": os, "TailscaleIPs": ["fd7a:115c:a1e0::1", ip], "HostName": name});
        let j = |state: &str| json!({"BackendState": state, "Self": {"UserID": 7}, "Peer": {"a": p(7, true, "linux", "100.64.0.9", "zoo"), "b": p(7, true, "windows", "100.64.0.8", "big"), "c": p(8, true, "linux", "100.64.0.7", "theirs"), "d": p(7, false, "linux", "100.64.0.6", "off"), "e": p(7, true, "iOS", "100.64.0.5", "phone"), "f": p(7, true, "linux", "8.8.8.8", "odd")}});
        assert_eq!(mates(&j("Running")), [("100.64.0.8".into(), "big".into()), ("100.64.0.9".into(), "zoo".into())] as [(String, String); 2]);
        assert!(mates(&j("Stopped")).is_empty() && mates(&json!({})).is_empty());
    }
    #[test]
    fn a_server_nearby_is_found() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let _ = s.read(&mut [0; 4096]);
                let b = r#"{"data":[{"id":"small:1b"},{"id":"big:9b"}]}"#;
                let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{b}", b.len());
            }
        });
        let shut = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let f = at(&Stop::default(), &[("127.0.0.1".into(), HERE.into())], &[(shut, "Nobody"), (port, "Ollama")]);
        assert_eq!(f, [Found { name: "Ollama".into(), url: format!("http://127.0.0.1:{port}/v1"), place: HERE.into(), models: vec!["small:1b".into(), "big:9b".into()] }]);
        let one = f[0].mind("big:9b", &[]);
        assert_eq!((one.name.as_str(), one.model.as_str()), ("Ollama", "big:9b"));
        assert_eq!(f[0].mind("x", &[one.clone(), Mind { name: "ollama 2".into(), ..one }]).name, "Ollama 3");
        assert_eq!(Found { place: "zoo".into(), ..f[0].clone() }.mind("x", &[]).name, "Ollama on zoo");
    }
}
