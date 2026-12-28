//! Signing in to a service: OAuth 2.1 the way MCP describes it. You sign in on the service's own page in your own browser; Ronin only gets a token.
use super::peer::VERSION;
use super::road::{fine, fine_by, line, same, Ask, Reply, Road};
use super::{Secret, Snag};
use crate::desk::Shell;
use crate::phone::{digest, random};
use crate::text::{groups, safe};
use crate::wire::Stop;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};
use url::Url;

type Pairs = Vec<(String, String)>;
fn text<T>(s: impl Into<String>) -> Result<T, Snag> {
    Err(Snag::Text(s.into()))
}
fn url64(b: &[u8]) -> String {
    crate::brain::base64(b).replace('+', "-").replace('/', "_").replace('=', "")
}
fn word() -> Result<String, Snag> {
    random::<32>().map(|b| url64(&b)).map_err(|e| Snag::Text(e.to_string()))
}
fn escaped(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn form(l: &[(&str, &str)]) -> String {
    l.iter().filter(|e| !e.1.is_empty()).map(|(k, v)| format!("{k}={}", escaped(v))).collect::<Vec<_>>().join("&")
}
/// One value out of a WWW-Authenticate header.
pub fn value(k: &str, head: &str) -> Option<String> {
    groups(head, &format!(r#"(?:^|[\s,]){}\s*=\s*(?:"([^"]*)"|([^\s,"]+))"#, safe(k))).map(|g| if g[1].is_empty() { g[2].clone() } else { g[1].clone() })
}
fn get(road: &Road, u: Url) -> Option<Value> {
    let head = vec![("Accept".into(), "application/json".into()), ("MCP-Protocol-Version".into(), VERSION.into())];
    road.fetch(&Ask { how: "GET", url: u, head, body: vec![] }, 15).ok().filter(|r| r.status == 200).map(|r| r.json())
}
fn list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect()
}
fn bare(s: &str) -> &str {
    s.strip_suffix('/').unwrap_or(s)
}
fn at(u: &Url, path: &str) -> Url {
    let mut u = u.clone();
    u.set_query(None);
    u.set_path(path);
    u
}
/// Which server signs people in for this service, and what the service calls itself: its name, those servers, and what one can ask for.
fn resource(road: &Road, s: &Url, head: &str) -> Result<(String, Vec<String>, Vec<String>), Snag> {
    let path = bare(s.path());
    let known = |p: &str| at(s, &format!("/.well-known/oauth-protected-resource{p}"));
    let named = value("resource_metadata", head).and_then(|u| Url::parse(&u).ok());
    for u in named.into_iter().chain([known(path), known("")]).filter(|u| fine_by(u, s)) {
        let Some(j) = get(road, u) else { continue };
        let l = list(&j["authorization_servers"]);
        if l.is_empty() {
            continue;
        }
        // It must speak for this very service, or a sign-in for another one could be fetched in its name.
        let r = j["resource"].as_str().unwrap_or("");
        let own = Url::parse(r).is_ok_and(|x| same(&x, s) && (path.is_empty() || format!("{path}/").starts_with(&format!("{}/", bare(x.path())))));
        if !own {
            return text(format!("Its sign-in page belongs to another service ({}), so I stopped.", line(r, 80)));
        }
        return Ok((r.into(), l, list(&j["scopes_supported"])));
    }
    // Services from before this rule sign people in themselves.
    Ok((s.to_string(), vec![at(s, "").to_string()], vec![]))
}
fn about(road: &Road, issuer: &str, s: &Url) -> Option<Value> {
    let i = Url::parse(issuer).ok().filter(|i| fine_by(i, s))?;
    let p = bare(i.path());
    let mut l = vec![format!("/.well-known/oauth-authorization-server{p}"), format!("/.well-known/openid-configuration{p}")];
    if !p.is_empty() {
        l.push(format!("{p}/.well-known/openid-configuration"));
    }
    // It must be who it was said to be. Google writes itself with and without a slash at the end; that much is let through.
    l.iter().filter_map(|n| get(road, at(&i, n))).find(|j| j["authorization_endpoint"].is_string() && j["issuer"].as_str().is_some_and(|m| bare(m) == bare(issuer)))
}

/// The whole sign-in. Opens the browser once and waits until you are done there.
pub fn start(road: &Road, sh: &dyn Shell, was: &Secret, head: &str, scopes: &str) -> Result<Secret, Snag> {
    let s = Url::parse(&was.url).ok().filter(fine).ok_or_else(|| Snag::Text("The address must start with https://.".into()))?;
    let (name, issuers, can) = resource(road, &s, head)?;
    let a = issuers.iter().take(3).find_map(|i| about(road, i, &s));
    if road.stop.load(SeqCst) {
        return Err(Snag::Stopped);
    }
    let Some(a) = a else { return text("It doesn't say how to sign in. It may need a key instead.") };
    let issuer = a["issuer"].as_str().unwrap_or("").to_string();
    let place = |k: &str| a[k].as_str().and_then(|u| Url::parse(u).ok()).filter(|u| fine_by(u, &s));
    let (Some(mut page), Some(tokens)) = (place("authorization_endpoint"), place("token_endpoint")) else { return text("Its sign-in address is not safe, so I stopped.") };
    if !list(&a["code_challenge_methods_supported"]).iter().any(|m| m == "S256") {
        return text("Its sign-in misses a protection that Ronin insists on (PKCE), so I stopped.");
    }

    let door = Door::open(was.port)?;
    let back = format!("http://127.0.0.1:{}/callback", door.port);
    let hows = a["token_endpoint_auth_methods_supported"].is_array().then(|| list(&a["token_endpoint_auth_methods_supported"]));
    let mut x = Secret { token: String::new(), refresh: String::new(), expires: 0, ..was.clone() };
    if x.own {
        // Made for one sign-in server, and good for no other.
        if !was.issuer.is_empty() && was.issuer != issuer {
            return text(format!("It moved its sign-in to another server ({}). Disconnect it and set it up again.", line(&issuer, 80)));
        }
        x.how = if x.pass.is_empty() { "none" } else if hows.as_ref().is_none_or(|h| h.iter().any(|h| h == "client_secret_post")) { "client_secret_post" } else { "client_secret_basic" }.into();
    } else if let Some(u) = place("registration_endpoint") {
        (x.client, x.pass, x.how) = register(road, u, &back, hows.as_deref())?;
    } else {
        return text("It doesn't let apps introduce themselves. You need a client ID that you make in its own settings.");
    }

    // What it asked for just now, together with what was agreed before, so signing in again never takes rights away.
    let split = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    let asked = value("scope", head);
    let mut want = if !scopes.is_empty() { split(scopes) } else if let Some(s) = &asked { split(s) } else { can };
    if !scopes.is_empty() && head.contains("insufficient_scope") {
        want.extend(asked.iter().flat_map(|s| split(s)));
    }
    want.extend(split(&was.scope));
    if list(&a["scopes_supported"]).iter().any(|s| s == "offline_access") {
        want.push("offline_access".into());
    }
    let mut once = std::collections::HashSet::new();
    want.retain(|w| once.insert(w.clone()));
    let want = want.join(" ");

    let (state, check) = (word()?, word()?);
    let hash = url64(&digest(None, check.as_bytes()).map_err(|e| Snag::Text(e.to_string()))?);
    let q = form(&[("response_type", "code"), ("client_id", &x.client), ("redirect_uri", &back), ("scope", &want), ("state", &state), ("code_challenge", &hash), ("code_challenge_method", "S256"), ("resource", &name)]);
    let q = page.query().filter(|o| !o.is_empty()).map_or(q.clone(), |o| format!("{o}&{q}"));
    page.set_query(Some(&q));
    sh.open_url(page.as_str()).map_err(Snag::Text)?;
    let got = door.wait(&state, &road.stop)?;
    let get = |k: &str| got.iter().find(|e| e.0 == k).map_or("", |e| &e.1);

    // Another sign-in server may try to slip its answer in here. The name must fit letter by letter, before anything else of it is believed.
    if got.iter().any(|e| e.0 == "iss") {
        if get("iss") != issuer {
            return text("The answer came from another sign-in server, so I threw it away.");
        }
    } else if a["authorization_response_iss_parameter_supported"] == true {
        return text("The answer doesn't say who it is from, so I threw it away.");
    }
    if !get("error").is_empty() {
        let why = if get("error_description").is_empty() { get("error") } else { get("error_description") };
        return text(if get("error") == "access_denied" { "You said no on its page, so nothing was connected.".into() } else { format!("It refused the sign-in: {}", line(why, 160)) });
    }
    if get("code").is_empty() {
        return text("It sent no answer back.");
    }
    (x.issuer, x.renew, x.resource, x.scope) = (issuer, tokens.to_string(), name.clone(), want);
    x.revoke = place("revocation_endpoint").map_or(String::new(), |u| u.to_string());
    token(road, &x, &[("grant_type", "authorization_code"), ("code", get("code")), ("redirect_uri", &back), ("code_verifier", &check), ("resource", &name)])
}
/// Ronin introduces himself and gets a client ID of his own on this PC.
fn register(road: &Road, u: Url, back: &str, hows: Option<&[String]>) -> Result<(String, String, String), Snag> {
    let can = |h: &str| hows.is_some_and(|l| l.iter().any(|x| x == h));
    let how = if hows.is_none() || can("none") { "none" } else if can("client_secret_post") { "client_secret_post" } else { "client_secret_basic" };
    let body = json!({"client_name": "Ronin", "application_type": "native", "redirect_uris": [back], "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"], "token_endpoint_auth_method": how});
    let kind = "application/json".to_string();
    let r = road.fetch(&Ask { how: "POST", url: u, head: vec![("Content-Type".into(), kind.clone()), ("Accept".into(), kind)], body: body.to_string().into_bytes() }, 15)?;
    let j = r.json();
    let client = j["client_id"].as_str().unwrap_or("");
    if !(200..300).contains(&r.status) || client.is_empty() {
        let why = j["error_description"].as_str().map_or(format!(" (error {}).", r.status), |e| format!(": {}", line(e, 160)));
        return text(format!("It doesn't let Ronin in as an app{why} Some services only allow apps they know."));
    }
    let pass = j["client_secret"].as_str().unwrap_or("");
    let how = if pass.is_empty() { "none" } else { j["token_endpoint_auth_method"].as_str().unwrap_or(how) };
    Ok((client.into(), pass.into(), how.into()))
}
fn post(road: &Road, u: &str, x: &Secret, l: &[(&str, &str)], seconds: u64) -> Result<Reply, Snag> {
    let url = Url::parse(u).ok().filter(fine).ok_or_else(|| Snag::Text("Its sign-in address is not safe, so I stopped.".into()))?;
    let mut head: Pairs = vec![("Content-Type".into(), "application/x-www-form-urlencoded".into()), ("Accept".into(), "application/json".into())];
    let mut l = l.to_vec();
    if x.how == "client_secret_basic" && !x.pass.is_empty() {
        head.push(("Authorization".into(), format!("Basic {}", crate::brain::base64(format!("{}:{}", escaped(&x.client), escaped(&x.pass)).as_bytes()))));
    } else {
        l.push(("client_id", &x.client));
        if x.how == "client_secret_post" {
            l.push(("client_secret", &x.pass));
        }
    }
    road.fetch(&Ask { how: "POST", url, head, body: form(&l).into_bytes() }, seconds)
}
fn token(road: &Road, x: &Secret, l: &[(&str, &str)]) -> Result<Secret, Snag> {
    let r = post(road, &x.renew, x, l, 25)?;
    let j = r.json();
    let t = j["access_token"].as_str().unwrap_or("");
    let bound = j["token_type"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("dpop"));
    if !(200..300).contains(&r.status) || t.is_empty() || !t.bytes().all(|b| (33..127).contains(&b)) || bound {
        // Only the short code is repeated: the rest of the answer could hold a piece of a token.
        let e = line(j["error"].as_str().unwrap_or(""), 60);
        if ["invalid_grant", "invalid_client", "unauthorized_client"].contains(&e.as_str()) || r.status == 401 {
            return Err(Snag::Sign(String::new()));
        }
        return text(if e.is_empty() { format!("The sign-in didn't work (error {}).", r.status) } else { format!("The sign-in didn't work: {e}.") });
    }
    let mut x = Secret { token: t.into(), ..x.clone() };
    // No new one means the old one stays good.
    if let Some(n) = j["refresh_token"].as_str().filter(|n| !n.is_empty()) {
        x.refresh = n.into();
    }
    let life = j["expires_in"].as_f64().or_else(|| j["expires_in"].as_str()?.parse().ok());
    x.expires = life.map_or(0, |l| super::now() + l.max(0.0) as u64);
    if x.scope.is_empty() {
        x.scope = j["scope"].as_str().unwrap_or("").into();
    }
    Ok(x)
}
pub fn refresh(road: &Road, x: &Secret) -> Result<Secret, Snag> {
    if x.refresh.is_empty() {
        return Err(Snag::Sign(String::new()));
    }
    token(road, x, &[("grant_type", "refresh_token"), ("refresh_token", &x.refresh), ("resource", &x.resource)])
}
/// Tells the service that the sign-in is no longer good. False when it can't be told, or didn't listen.
pub fn revoke(road: &Road, x: &Secret) -> bool {
    !x.revoke.is_empty() && !x.issuer.is_empty() && [(&x.refresh, "refresh_token"), (&x.token, "access_token")].iter().filter(|t| !t.0.is_empty()).fold(true, |ok, (t, k)| {
        post(road, &x.revoke, x, &[("token", t), ("token_type_hint", k)], 6).is_ok_and(|r| (200..300).contains(&r.status)) && ok
    })
}

/// Waits on this PC only for the browser to come back from the sign-in page.
struct Door {
    l: TcpListener,
    port: u16,
}
impl Door {
    fn open(port: u16) -> Result<Door, Snag> {
        let no = |_| Snag::Text("I can't open the small door on this PC that the sign-in comes back through.".into());
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(no)?;
        l.set_nonblocking(true).map_err(no)?;
        let port = l.local_addr().map_err(no)?.port();
        Ok(Door { l, port })
    }
    /// Only an answer with exactly this secret word counts. Anything else that knocks is sent away, and the waiting goes on.
    fn wait(&self, state: &str, stop: &Stop) -> Result<Pairs, Snag> {
        let (tx, rx) = channel();
        let end = Instant::now() + Duration::from_secs(300);
        while Instant::now() < end {
            if stop.load(SeqCst) {
                return Err(Snag::Stopped);
            }
            // A browser may open a line and say nothing on it, so each has a place of its own.
            if let Ok((c, _)) = self.l.accept() {
                let (tx, state) = (tx.clone(), state.to_string());
                std::thread::spawn(move || greet(c, &state, &tx));
            }
            if let Ok(a) = rx.recv_timeout(Duration::from_millis(40)) {
                return Ok(a);
            }
        }
        Err(Snag::Text(super::road::late(300)))
    }
}
/// What stands behind the ? of the first line, when it is the way back and holds the secret word once.
fn came(l: &str, state: &str) -> Option<Pairs> {
    let w: Vec<_> = l.split(' ').collect();
    let u = Url::parse(&format!("http://127.0.0.1{}", w.get(1).filter(|p| w.len() == 3 && w[0] == "GET" && p.starts_with('/'))?)).ok()?;
    let a: Pairs = u.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let twice = a.iter().enumerate().any(|(i, x)| a[..i].iter().any(|y| y.0 == x.0));
    (u.path() == "/callback" && !twice && a.iter().any(|x| x.0 == "state" && x.1 == state)).then_some(a)
}
fn greet(mut c: TcpStream, state: &str, tx: &Sender<Pairs>) {
    let _ = c.set_nonblocking(false);
    let _ = c.set_read_timeout(Some(Duration::from_secs(20)));
    let (mut b, mut p) = (vec![], [0u8; 4096]);
    while !b.windows(4).any(|w| w == b"\r\n\r\n") && b.len() <= 32_768 {
        match c.read(&mut p) {
            Ok(n @ 1..) => b.extend_from_slice(&p[..n]),
            _ => return,
        }
    }
    let b = String::from_utf8_lossy(&b).into_owned();
    let a = came(b.lines().next().unwrap_or(""), state);
    let (n, t) = match &a {
        None => ("400 Bad Request", "This page is not for you."),
        Some(a) if a.iter().any(|x| x.0 == "error") => ("200 OK", "Nothing was connected. You can close this page and go back to Ronin."),
        _ => ("200 OK", "Done. You can close this page and go back to Ronin."),
    };
    let t = format!("<!doctype html><meta charset=utf-8><title>Ronin</title><body style=\"font:17px 'Segoe UI',system-ui;display:grid;place-items:center;height:90vh;color-scheme:light dark\"><p>{t}</p>");
    let _ = c.write_all(format!("HTTP/1.1 {n}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{t}", t.len()).as_bytes());
    if let Some(a) = a {
        let _ = tx.send(a);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_right_answer_comes_in() {
        let l = |p: &str| came(&format!("GET {p} HTTP/1.1"), "word");
        assert_eq!(l("/callback?code=a%20b&state=word").unwrap()[0].1, "a b");
        for p in ["/callback?code=x&state=wrong", "/callback?code=x", "/other?code=x&state=word", "/callback?state=word&state=word", "/"] {
            assert!(l(p).is_none(), "{p}");
        }
        assert!(came("POST /callback?state=word HTTP/1.1", "word").is_none());
        let h = r#"Bearer resource_metadata="https://a.example/.well-known/x", error=insufficient_scope, scope="a b""#;
        assert_eq!((value("scope", h).unwrap(), value("error", h).unwrap(), value("realm", h)), ("a b".into(), "insufficient_scope".into(), None));
        assert_eq!(form(&[("a", "x y&ü"), ("b", ""), ("c", "1~")]), "a=x%20y%26%C3%BC&c=1~");
    }
}
