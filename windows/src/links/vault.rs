//! Where sign-ins live: in Windows' own Credential Manager and nowhere else. The address is kept with them, so a sign-in can never be sent to a changed address.
use super::Secret;
use crate::desk::{Res, Shell};

/// Windows takes at most 2560 bytes for one entry, and some sign-ins are longer. So they may lie in several.
const PART: usize = 2400;
const MOST: usize = 24;
fn name(id: &str, n: usize) -> String {
    if n == 0 { format!("connection {id}") } else { format!("connection {id} part {}", n + 1) }
}
pub fn read(sh: &dyn Shell, id: &str) -> Option<Secret> {
    let first = sh.key(&name(id, 0))?;
    let (n, first) = first.split_once('\n')?;
    let mut t = first.to_string();
    for i in 1..n.parse::<usize>().ok().filter(|n| *n <= MOST)? {
        t += &sh.key(&name(id, i))?;
    }
    // Half of an old one and half of a new one make no sense together, and count as none.
    Secret::from(&serde_json::from_str(&t).ok()?)
}
pub fn write(sh: &dyn Shell, id: &str, s: Option<&Secret>) -> Res<()> {
    let t = s.map_or(String::new(), |s| ascii(&s.json().to_string()));
    let l: Vec<&str> = t.as_bytes().chunks(PART).map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
    if l.len() > MOST {
        return Err("That sign-in is too long to keep.".into());
    }
    // The first one says how many belong together, so it is written last.
    for (i, p) in l.iter().enumerate().skip(1) {
        sh.set_key(&name(id, i), Some(p))?;
    }
    sh.set_key(&name(id, 0), l.first().map(|p| format!("{}\n{p}", l.len())).as_deref())?;
    for i in l.len().max(1)..MOST {
        if sh.key(&name(id, i)).is_none() {
            break;
        }
        sh.set_key(&name(id, i), None)?;
    }
    Ok(())
}
/// Every letter in one byte, so that it can be cut anywhere.
fn ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut b = [0u16; 2];
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c)
        } else {
            c.encode_utf16(&mut b).iter().for_each(|u| out += &format!("\\u{u:04x}"));
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_long_sign_in_lies_in_several_entries() {
        let sh = crate::fake::TestShell::default();
        let mut s = Secret { url: "https://a.example/mcp".into(), token: "t".repeat(9000), pass: "Zürich 🎉".into(), port: 5, own: true, env: vec![("A".into(), "b".into())], ..Default::default() };
        write(&sh, "x", Some(&s)).unwrap();
        assert!(sh.keys.lock().unwrap().values().all(|v| v.len() <= 2560) && sh.keys.lock().unwrap().len() == 4);
        assert!(read(&sh, "x").unwrap() == s && read(&sh, "y").is_none());
        s.token = "short".into();
        write(&sh, "x", Some(&s)).unwrap();
        assert!(read(&sh, "x").unwrap() == s && sh.keys.lock().unwrap().len() == 1);
        write(&sh, "x", None).unwrap();
        assert!(read(&sh, "x").is_none() && sh.keys.lock().unwrap().is_empty());
    }
}
