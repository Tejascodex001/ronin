//! Which computer an address means, and whether a key may travel there.
use crate::text::{has, swap};
use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Here,
    Lan,
    Tailscale,
    Outside,
}
pub const REFUSED: &str = "I only send a key over https, or to this computer, a number address in your own network, or Tailscale. This address is none of these.";

pub fn host(s: &str) -> String {
    url::Url::parse(s).ok().and_then(|u| u.host_str().map(|h| h.trim_matches(['[', ']', '.']).to_lowercase())).unwrap_or_default()
}
pub fn place(s: &str) -> Option<Place> {
    let u = url::Url::parse(s).ok().filter(|u| ["http", "https"].contains(&u.scheme()))?;
    let h = host(u.as_str());
    if h.is_empty() {
        return None;
    }
    if h == "localhost" {
        return Some(Place::Here);
    }
    // Only a full number address counts, so "10.0.0.1.evil.com" does not pass for one at home.
    if let Ok(a) = h.parse::<Ipv4Addr>() {
        return Some(match a.octets() {
            [127, ..] => Place::Here,
            [10, ..] | [192, 168, ..] | [172, 16..=31, ..] => Place::Lan,
            [100, 64..=127, ..] => Place::Tailscale,
            _ => Place::Outside,
        });
    }
    if let Ok(a) = h.parse::<Ipv6Addr>() {
        let s = a.segments();
        return Some(match () {
            _ if a.is_loopback() => Place::Here,
            _ if s[..3] == [0xfd7a, 0x115c, 0xa1e0] => Place::Tailscale,
            _ if s[0] & 0xfe00 == 0xfc00 || s[0] & 0xffc0 == 0xfe80 => Place::Lan,
            _ => Place::Outside,
        });
    }
    Some(if h.ends_with(".ts.net") { Place::Tailscale } else { Place::Outside })
}
/// A key goes over https, or over plain http to a computer of yours.
pub fn may_carry_key(s: &str) -> bool {
    place(s).is_some_and(|p| p != Place::Outside || s.trim().to_lowercase().starts_with("https:"))
}
/// Makes a server address out of what somebody typed or pasted. None when it can't be one.
pub fn tidy(raw: &str) -> Option<String> {
    // A sign that can't be seen, or a space in the middle, would be dropped or kept by one part and not by another.
    if raw.trim().ends_with("://") || raw.trim().contains(|c: char| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let s = swap(raw.trim(), "/+$", "");
    let mut s = swap(&s, "/(?:chat/completions|completions|models|messages)$", "");
    if s.is_empty() {
        return None;
    }
    if !has(&s, "^[a-z]+://") {
        let out = place(&format!("http://{s}")) == Some(Place::Outside) && (!s.contains(':') || has(&s, "^[^/]+:443(?:/|$)"));
        s = format!("{}{s}", if out { "https://" } else { "http://" });
    }
    let u = url::Url::parse(&s).ok()?;
    // A name or password inside the address would end up in the settings file.
    if !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return None;
    }
    place(&s)?;
    Some(if u.path() == "/" { format!("{}/v1", s.trim_end_matches('/')) } else { s })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places() {
        for (a, p) in [
            ("http://localhost:1/v1", Some(Place::Here)), ("http://127.0.0.1", Some(Place::Here)), ("http://[::1]:8/v1", Some(Place::Here)), ("http://192.168.1.4", Some(Place::Lan)), ("http://172.32.0.1", Some(Place::Outside)), ("http://100.64.0.1", Some(Place::Tailscale)),
            ("http://10.0.0.1.evil.com", Some(Place::Outside)), ("https://a.b.ts.net", Some(Place::Tailscale)), ("file:///x", None), ("nonsense", None),
        ] {
            assert_eq!(place(a), p, "{a}");
        }
        assert!(may_carry_key("https://api.openai.com/v1") && !may_carry_key("http://api.openai.com/v1") && may_carry_key("http://10.1.1.1/v1"));
    }
    #[test]
    fn tidies() {
        for (a, b) in [("api.openai.com", Some("https://api.openai.com/v1")), ("localhost:11434", Some("http://localhost:11434/v1")), ("https://x.com/v1/chat/completions/", Some("https://x.com/v1")), ("https://a:b@x.com", None), ("", None), ("https://", None), ("\u{2018}\0", None), ("my server.com", None), ("a.com\nb.com", None), (" x.com\n", Some("https://x.com/v1")), ("http:// ", None), ("192.168.1.5:8080/", Some("http://192.168.1.5:8080/v1")), ("api.openai.com:443", Some("https://api.openai.com:443/v1")), ("shop.local:4430", Some("http://shop.local:4430/v1"))] {
            assert_eq!(tidy(a).as_deref(), b, "{a}");
        }
    }
}
