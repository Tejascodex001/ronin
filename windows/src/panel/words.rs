//! His Markdown as rich text, and where in it the links and files stand that you can click.
use std::fmt::Write;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    Page(String),
    File(PathBuf),
}
/// From one letter of the shown text up to another, counted as the text box counts: in units of UTF-16.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub from: usize,
    pub to: usize,
    pub goal: Goal,
}
/// What he worked with, by its name, and whether something stands on the disk.
pub struct Things<'a> {
    pub names: &'a [(String, PathBuf)],
    pub there: &'a dyn Fn(&str) -> Option<PathBuf>,
}
struct Page {
    rtf: String,
    at: usize,
}
impl Page {
    fn put(&mut self, s: &str) {
        for c in s.chars() {
            match c {
                '{' | '}' | '\\' => {
                    self.rtf.push('\\');
                    self.rtf.push(c)
                }
                '\t' => self.rtf.push_str(r"\tab "),
                ' '..='~' => self.rtf.push(c),
                // Not one of them can be seen, and each would shift what comes behind it.
                _ if c.is_control() => continue,
                _ => {
                    for u in c.encode_utf16(&mut [0; 2]) {
                        let _ = write!(self.rtf, "\\u{}?", *u as i16);
                    }
                }
            }
            self.at += c.len_utf16();
        }
    }
}
fn trimmed(s: &str) -> &str {
    let mut s = s;
    loop {
        let t = s.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '"', '*', '_', '”', '’', '…']);
        // A bracket belongs to it only when it was opened in it.
        let t = [('(', ')'), ('[', ']')].iter().fold(t, |t, (a, b)| if t.ends_with(*b) && t.matches(*b).count() > t.matches(*a).count() { &t[..t.len() - 1] } else { t });
        if t.len() == s.len() {
            return t;
        }
        s = t;
    }
}
fn page(s: &str) -> Option<&str> {
    let rest = s.strip_prefix("https://").or(s.strip_prefix("http://"))?;
    let end = rest.find(|c: char| c.is_whitespace() || c.is_control() || "<>\"`|\\^{}".contains(c)).unwrap_or(rest.len());
    let l = trimmed(&s[..s.len() - rest.len() + end]);
    (l.len() > s.len() - rest.len() + 2).then_some(l)
}
fn host(u: &str) -> &str {
    let h = u.split("://").nth(1).unwrap_or(u);
    let h = &h[..h.find(['/', '?', '#']).unwrap_or(h.len())];
    h.rsplit('@').next().unwrap_or(h).trim_start_matches("www.")
}
/// [words](address): the words, the address, and how long it is.
fn named(s: &str) -> Option<(String, &str, usize)> {
    let end = s.strip_prefix('[')?.find("](")? + 1;
    let label = &s[1..end];
    let u = page(&s[end + 2..])?;
    let len = end + 2 + u.len();
    if label.is_empty() || label.contains(['[', '\n']) || !s[len..].starts_with(')') {
        return None;
    }
    // Where it really leads is always to be read, for the words may say something else.
    let label = label.replace(['*', '`'], "");
    let label = if label.to_lowercase().contains(&host(u).to_lowercase()) && page(&label).is_none_or(|l| host(l) == host(u)) { label } else { format!("{label} ({})", host(u)) };
    Some((label, u, len + 1))
}
/// The longest beginning of this that is really there. A path may hold spaces, so only the disk knows where it ends.
fn path<'a>(s: &'a str, there: &dyn Fn(&str) -> Option<PathBuf>) -> Option<(&'a str, PathBuf)> {
    let b = s.as_bytes();
    if !(b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') || s.starts_with("~\\") || s.starts_with("~/")) {
        return None;
    }
    let mut c = &s[..s.find(['"', '<', '>', '|', '*', '?', '`']).unwrap_or(s.len())];
    for _ in 0..12 {
        c = c.trim_end();
        for t in [c, trimmed(c)] {
            // Only the start of a drive is no file.
            if t.len() > 3 {
                if let Some(p) = there(t) {
                    return Some((t, p));
                }
            }
        }
        c = &c[..c.rfind(char::is_whitespace)?];
    }
    None
}
fn name<'a>(s: &'a str, names: &[(String, PathBuf)]) -> Option<(&'a str, PathBuf)> {
    names.iter().filter(|n| s.get(..n.0.len()).is_some_and(|t| t.eq_ignore_ascii_case(&n.0)) && !s[n.0.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '\\' || c == '/')).max_by_key(|n| n.0.len()).map(|n| (&s[..n.0.len()], n.1.clone()))
}
/// Also gives back how many letters it shows. `plain`: exactly as it is, in letters of the same width.
pub fn render(text: &str, color: u32, link: u32, plain: bool, things: &Things) -> (Vec<u8>, Vec<Spot>, usize) {
    let mut p = Page { rtf: String::from(r"{\rtf1\ansi\uc1{\fonttbl{\f0 Segoe UI Semibold;}{\f1 Consolas;}}{\colortbl;"), at: 0 };
    for c in [color, link] {
        let _ = write!(p.rtf, r"\red{}\green{}\blue{};", c & 255, c >> 8 & 255, c >> 16 & 255);
    }
    p.rtf.push_str(if plain { r"}\cf1\f1\fs18\sa0 " } else { r"}\cf1\f0\fs23\sa80 " });
    let mut spots = vec![];
    let mut block = false;
    for raw in text.lines() {
        let mut line = raw;
        if !plain && line.starts_with("\x60\x60\x60") {
            block = !block;
            continue;
        }
        p.rtf.push('{');
        if block {
            p.rtf.push_str(r"\f1\fs21 ")
        }
        if !block && !plain && (line.starts_with("- ") || line.starts_with("* ")) {
            line = &line[2..];
            p.rtf.push_str(r"\li330\fi-330\tx330\bullet\tab ");
            p.at += 2;
        }
        let mut bold = false;
        let mut code = false;
        let mut before = ' ';
        while !line.is_empty() {
            if !plain && !block {
                if !code && line.starts_with("**") {
                    bold = !bold;
                    p.rtf.push_str(if bold { r"\b " } else { r"\b0 " });
                    line = &line[2..];
                    continue;
                }
                if line.starts_with('\x60') {
                    code = !code;
                    p.rtf.push_str(if code { r"\f1 " } else { r"\f0 " });
                    line = &line[1..];
                    continue;
                }
                if !before.is_alphanumeric() && !"\\/_.-:@".contains(before) {
                    let hit = if let Some((label, u, n)) = named(line) {
                        Some((label, Goal::Page(u.into()), n))
                    } else if let Some(u) = page(line) {
                        Some((u.into(), Goal::Page(u.into()), u.len()))
                    } else {
                        path(line, things.there).or_else(|| name(line, things.names)).map(|(t, f)| (t.into(), Goal::File(f), t.len()))
                    };
                    if let Some((shown, goal, n)) = hit {
                        let from = p.at;
                        p.rtf.push_str(r"{\cf2\ul ");
                        p.put(&shown);
                        p.rtf.push('}');
                        spots.push(Spot { from, to: p.at, goal });
                        line = &line[n..];
                        before = 'x';
                        continue;
                    }
                }
            }
            let Some(c) = line.chars().next() else { break };
            p.put(&line[..c.len_utf8()]);
            line = &line[c.len_utf8()..];
            before = c;
        }
        p.rtf.push_str(r"}\par ");
        p.at += 1;
    }
    p.rtf.push_str("}\0");
    (p.rtf.into_bytes(), spots, p.at)
}

#[cfg(test)]
mod tests {
    use super::*;
    const NONE: Things = Things { names: &[], there: &|_| None };
    fn rtf(text: &str, plain: bool) -> String {
        String::from_utf8(render(text, 0x123456, 0xff, plain, &NONE).0).unwrap()
    }
    #[test]
    fn questions_keep_their_marks() {
        let text = "**ok**\n- {x}\\cmd [a](https://b.com)";
        let plain = rtf(text, true);
        assert!(plain.contains("**ok**") && plain.contains(r"- \{x\}\\cmd [a](https://b.com)") && !plain.contains(r"\ul"));
        let rich = rtf(text, false);
        assert!(rich.contains(r"\b ok\b0") && rich.contains(r"\bullet"));
    }
    #[test]
    fn bullet_stop_and_system_color() {
        let r = rtf("- hello", false);
        assert!(r.contains(r"\red86\green52\blue18;\red255\green0\blue0;"));
        assert!(r.contains(r"\tx330\bullet\tab hello"));
    }
    /// What stands in the box, as it counts it, with the links cut out of it by their numbers.
    fn links(text: &str, t: &Things) -> Vec<(String, Goal)> {
        let (r, spots, _) = render(text, 0, 0, false, t);
        let r = String::from_utf8(r).unwrap();
        let mut shown: Vec<u16> = vec![];
        let body = r.split_once(r"\sa80 ").unwrap().1.trim_end_matches("}\0");
        let mut s = body;
        while let Some(c) = s.chars().next() {
            if let Some(x) = s.strip_prefix('\\') {
                if x.starts_with(['{', '}', '\\']) {
                    shown.push(x.as_bytes()[0] as u16);
                    s = &x[1..];
                    continue;
                }
                let end = x.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap();
                let (w, rest) = x.split_at(end);
                match w {
                    "par" | "tab" | "bullet" => shown.push(b'\r' as u16),
                    _ if w.starts_with('u') && w != "ul" => shown.push(w[1..].parse::<i16>().unwrap() as u16),
                    _ => {}
                }
                s = rest.strip_prefix([' ', '?']).unwrap_or(rest);
                continue;
            }
            if c != '{' && c != '}' {
                shown.push(c as u16);
            }
            s = &s[1..];
        }
        spots.into_iter().map(|p| (String::from_utf16(&shown[p.from..p.to]).unwrap(), p.goal)).collect()
    }
    #[test]
    fn links_stand_where_they_are_shown() {
        let web = |s: &str, u: &str| (s.to_string(), Goal::Page(u.into()));
        for (t, want) in [
            ("See https://a.com/x_(y), or (http://b.org/z).", vec![web("https://a.com/x_(y)", "https://a.com/x_(y)"), web("http://b.org/z", "http://b.org/z")]),
            ("😀 é\n- **Look**: [the *news*](https://www.a.com/1?b=2) `https://c.de`", vec![web("the news (a.com)", "https://www.a.com/1?b=2"), web("https://c.de", "https://c.de")]),
            ("[A.com front](https://a.com) and [x] (y) [b](ftp://c)", vec![web("A.com front", "https://a.com")]),
            // Words that name another place than the one it leads to.
            ("[https://bank.com](https://evil.com/bank.com) [bank.com](https://bank.com@evil.com/)", vec![web("https://bank.com (evil.com)", "https://evil.com/bank.com"), web("bank.com (evil.com)", "https://bank.com@evil.com/")]),
            ("```\nhttps://a.com\n```\nxhttps://a.com http:// https://", vec![]),
        ] {
            assert_eq!(links(t, &NONE), want, "{t}");
        }
    }
    #[test]
    fn files_that_are_there() {
        let disk = ["C:\\Users\\Zoë\\My notes", "C:\\Users\\Zoë\\My notes\\a (1).pdf", "~\\Bill.pdf", "C:\\Windows"];
        let there = |s: &str| disk.contains(&s).then(|| PathBuf::from(s));
        let names = [("Bill.pdf".to_string(), PathBuf::from("/b")), ("My Bill.pdf".to_string(), PathBuf::from("/m"))];
        let t = Things { names: &names, there: &there };
        let file = |s: &str, p: &str| (s.to_string(), Goal::File(p.into()));
        for (text, want) in [
            ("It is at C:\\Users\\Zoë\\My notes\\a (1).pdf.", vec![file(disk[1], disk[1])]),
            ("(C:\\Users\\Zoë\\My notes) is a folder", vec![file(disk[0], disk[0])]),
            ("Saved as **~\\Bill.pdf**, and C:\\Nothing here", vec![file(disk[2], disk[2])]),
            ("`C:\\Windows\\` C:\\ https://a.com/C:\\Windows", vec![("https://a.com/C".into(), Goal::Page("https://a.com/C".into()))]),
            ("Saved bill.pdf. My Bill.pdf, not Bill.pdfx, xBill.pdf", vec![file("bill.pdf", "/b"), file("My Bill.pdf", "/m")]),
            ("\\\\host\\share\\a.pdf", vec![]),
        ] {
            assert_eq!(links(text, &t), want, "{text}");
        }
    }
}
