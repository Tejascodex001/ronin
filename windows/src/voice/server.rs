//! Only a server you picked gets the words he says. No redirects, even for the list of voices.
use super::Sound;
use crate::{address::{self, Place}, config::Config, desk::{Res, Shell}, text::first, wire::{self, Stop}};
use serde_json::{json, Value};
use std::{io::Read, time::Duration};
use url::Url;

fn near(u: &Url) -> bool {
    u.host_str().is_some_and(|h| h.ends_with(".local")) || matches!(address::place(u.as_str()), Some(Place::Here | Place::Lan | Place::Tailscale))
}
pub fn base(typed: &str) -> Res<String> {
    let t = typed.trim();
    let bad = "That address is not valid.";
    if t.is_empty() || t.contains(|c: char| c.is_whitespace() || c.is_control()) { return Err(bad.into()) }
    let mut u = if t.contains("://") { Url::parse(t) } else {
        let local = Url::parse(&format!("http://{t}")).map_err(|_| bad)?;
        if near(&local) { Ok(local) } else { Url::parse(&format!("https://{t}")) }
    }.map_err(|_| bad)?;
    if !u.username().is_empty() || u.password().is_some() || u.host().is_none() { return Err(bad.into()) }
    if u.scheme() != "https" && !(u.scheme() == "http" && near(&u)) {
        return Err("Use an https address. Plain http is only for this PC, your own network and Tailscale.".into());
    }
    u.set_query(None);
    u.set_fragment(None);
    let s = u.as_str().trim_end_matches('/');
    let s = s.strip_suffix("/audio/speech").unwrap_or(s).trim_end_matches('/');
    Ok(if s == u.origin().ascii_serialization() { format!("{s}/v1") } else { s.into() })
}

fn slot(base: &str) -> String {
    format!("voice:{}", Url::parse(base).unwrap().origin().ascii_serialization())
}
pub fn has_key(shell: &dyn Shell, url: &str) -> bool {
    base(url).is_ok_and(|b| shell.key(&slot(&b)).is_some())
}
pub fn set_key(shell: &dyn Shell, url: &str, key: &str) -> Res<()> {
    let b = base(url)?;
    let key = key.trim();
    if !key.is_empty() && !address::may_carry_key(&b) { return Err(address::REFUSED.into()) }
    shell.set_key(&slot(&b), (!key.is_empty()).then_some(key))
}
fn key(shell: &dyn Shell, base: &str) -> Option<String> {
    if !address::may_carry_key(base) { return None }
    shell.key(&slot(base)).map(|key| format!("Bearer {key}"))
}
fn explain(code: u16) -> String {
    match code {
        401 | 403 => "The voice server wants a key, or doesn't accept this one.".into(),
        404 => "There is no voice service at that address.".into(),
        429 => "The voice server is busy.".into(),
        300..=399 => "The voice server sends me on to another address. Type that one instead.".into(),
        _ => format!("The voice server answered with error {code}."),
    }
}
fn names(v: &Value) -> Vec<String> {
    let v = v.get("voices").or_else(|| v.get("data")).unwrap_or(v);
    v.as_array().into_iter().flatten().filter_map(|s| {
        s.as_str().or_else(|| ["voice_id", "id", "name"].iter().find_map(|k| s[k].as_str()))
    }).take(500).map(String::from).collect()
}
pub fn voices(shell: &dyn Shell, url: &str, stop: &Stop) -> Res<Vec<String>> {
    let b = base(url)?;
    let agent = wire::agent(stop, 0);
    let mut last = "It answered, but has no list of voices. Type the name of one.".to_owned();
    for path in ["voices", "audio/voices"] {
        let mut q = agent.get(format!("{b}/{path}")).config().timeout_global(Some(Duration::from_secs(6))).build();
        if let Some(k) = key(shell, &b) { q = q.header("Authorization", k) }
        let r = q.call().map_err(|e| format!("I can't reach the voice server: {e}"))?;
        match r.status().as_u16() {
            200 => {
                let v = serde_json::from_reader(r.into_body().into_reader().take(2_000_000)).unwrap_or_default();
                let l = names(&v);
                if !l.is_empty() { return Ok(l) }
            }
            404 | 405 => {}
            c => last = explain(c),
        }
    }
    Err(last)
}

pub fn say(shell: &dyn Shell, c: &Config, text: &str, stop: &Stop) -> Res<Sound> {
    if c.voice_url.trim().is_empty() { return Err("Type the address of your voice server in Settings, Voice.".into()) }
    let b = base(&c.voice_url)?;
    let mut q = wire::agent(stop, 0).post(format!("{b}/audio/speech")).config().timeout_global(Some(Duration::from_secs(15))).build().header("Content-Type", "application/json");
    if let Some(k) = key(shell, &b) { q = q.header("Authorization", k) }
    let body = json!({"input": first(text, 4000), "response_format": "wav", "model": if c.voice_model.is_empty() { "tts-1" } else { &c.voice_model },
        "voice": if c.voice_name.is_empty() { "alloy" } else { &c.voice_name }});
    let r = q.send(body.to_string()).map_err(|e| format!("I can't reach the voice server: {e}"))?;
    if r.status().as_u16() != 200 { return Err(explain(r.status().as_u16())) }
    let header = |name: &str| r.headers().get(name).and_then(|h| h.to_str().ok()).unwrap_or("");
    let (kind, rate) = (header("Content-Type").to_lowercase(), header("X-Sample-Rate").parse().ok());
    let mut data = vec![];
    r.into_body().into_reader().take(100_000_000).read_to_end(&mut data).map_err(|_| "The voice server broke off.")?;
    decode(&data, &kind, rate).ok_or("The voice server sent something that is no sound.".into())
}

/// The first channel of a WAV, or raw little-endian PCM. Streaming servers often put zero or -1 in the length.
pub fn decode(b: &[u8], kind: &str, rate: Option<u32>) -> Option<Sound> {
    if !(45..100_000_000).contains(&b.len()) { return None }
    let raw = (kind.contains("pcm") || kind.contains("l16")) && !b.starts_with(b"RIFF");
    let (mut format, mut channels, mut bits) = (1, 1, 16);
    let mut rate = rate.filter(|r| (8000..=96000).contains(r)).unwrap_or(24000);
    let mut data = b;
    if !raw {
        if !b.starts_with(b"RIFF") || &b[8..12] != b"WAVE" { return None }
        let mut at = 12;
        let mut found = false;
        loop {
            let head = b.get(at..at + 8)?;
            let n = u32::from_le_bytes(head[4..].try_into().ok()?) as usize;
            at += 8;
            match &head[..4] {
                b"fmt " if n >= 16 => {
                    let info = b.get(at..at + n)?;
                    let word = |i| u16::from_le_bytes([info[i], info[i + 1]]) as usize;
                    format = if word(0) == 65534 && n >= 40 { word(24) } else { word(0) };
                    channels = word(2);
                    rate = u32::from_le_bytes(info[4..8].try_into().ok()?);
                    bits = word(14);
                    found = true;
                }
                b"data" if found => {
                    data = &b[at..if n == 0 { b.len() } else { (at + n).min(b.len()) }];
                    break;
                }
                _ => {}
            }
            at += n + n % 2;
        }
    }
    if !(8000..=96000).contains(&rate) || !(1..=32).contains(&channels) || !matches!((format, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) { return None }
    let frames = data.chunks_exact(channels * (bits / 8));
    if frames.len() == 0 || frames.len() >= rate as usize * 300 { return None }
    let samples: Vec<f32> = frames.map(|s| match (format, bits) {
        (_, 8) => (s[0] as f32 - 128.0) / 128.0,
        (_, 16) => i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
        (_, 24) => i32::from_le_bytes([0, s[0], s[1], s[2]]) as f32 / 2147483648.0,
        (3, _) => f32::from_le_bytes(s[..4].try_into().unwrap()),
        _ => i32::from_le_bytes(s[..4].try_into().unwrap()) as f32 / 2147483648.0,
    }).collect();
    samples.iter().all(|v| v.is_finite()).then_some(Sound { samples, rate })
}

#[test]
fn only_the_server_you_named_gets_its_key() {
    assert_eq!(base(" 10.0.0.5:8080/ ").unwrap(), "http://10.0.0.5:8080/v1");
    assert_eq!(base("https://x.y/audio/speech/").unwrap(), "https://x.y/v1");
    assert_eq!(base("x.y:8000/path?x=1").unwrap(), "https://x.y:8000/path");
    for bad in ["http://x.y", "https://u:p@x.y", "file:///a", ""] { assert!(base(bad).is_err()) }
    let sh = crate::fake::TestShell::default();
    set_key(&sh, "localhost:9876", "key").unwrap();
    assert!(has_key(&sh, "localhost:9876") && !has_key(&sh, "localhost:9877"));
    set_key(&sh, "localhost:9876", "").unwrap();
    assert!(!has_key(&sh, "localhost:9876"));
    assert!(set_key(&sh, "x.local", "key").is_err());
    assert_eq!(names(&json!({"data":["x", {"id":"y"}, {"voice_id":"z","name":"name"},null]})), ["x","y","z"]);
}

#[test]
fn sound_even_before_the_server_knew_its_length() {
    let mut wav = crate::ear::wav(&[16384; 100]);
    wav[40..44].fill(255);
    let s = decode(&wav, "audio/pcm", None).unwrap();
    assert_eq!((s.rate, s.samples), (16000, vec![0.5; 100]));
    assert_eq!(decode(&wav[44..], "audio/pcm", None).unwrap().rate, 24000);
    wav[22] = 0;
    assert!(decode(&wav, "", None).is_none());
}
