//! Looking things up, without a browser. Only public pages: nothing inside your own network can be reached from here, whatever a page says.
use crate::text::{every, first, groups, has, letters, safe, swap};
use crate::wire::{agent_with, Stop};
use std::io::Read;
use std::net::IpAddr;
use std::time::Duration;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;
use url::Url;

const LINK: &str = "I only open http and https links.";
const INSIDE: &str = "That address doesn't exist or is inside a private network, so I won't fetch it.";

pub(crate) fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            v.is_private() || v.is_loopback() || v.is_link_local() || v.is_multicast() || v.is_broadcast() || v.is_documentation() || a == 0 || a >= 240 || a == 100 && (64..128).contains(&b) || a == 198 && (18..20).contains(&b) || a == 192 && b == 0 && c == 0
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            if let Some(o) = v.to_ipv4_mapped() {
                return private(o.into());
            }
            // Addresses that carry an old one inside: 64:ff9b::/96 and 2002::/16.
            if s[0] == 0x64 && s[1] == 0xff9b {
                return private(std::net::Ipv4Addr::from((s[6] as u32) << 16 | s[7] as u32).into());
            }
            if s[0] == 0x2002 {
                return private(std::net::Ipv4Addr::from((s[1] as u32) << 16 | s[2] as u32).into());
            }
            s[..6].iter().all(|&x| x == 0) || v.is_loopback() || v.is_multicast() || s[0] & 0xfe00 == 0xfc00 || s[0] & 0xffc0 == 0xfe80 || s[0] & 0xffc0 == 0xfec0
        }
    }
}
/// The program of a browser somebody named, and what it is called.
pub fn browser(name: &str) -> Option<(&'static str, &'static str)> {
    const ALL: [(&str, &str, &str); 8] = [("edge", "msedge.exe", "Edge"), ("chrome", "chrome.exe", "Chrome"), ("firefox", "firefox.exe", "Firefox"), ("brave", "brave.exe", "Brave"), ("opera", "opera.exe", "Opera"), ("vivaldi", "vivaldi.exe", "Vivaldi"), ("chromium", "chromium.exe", "Chromium"), ("librewolf", "librewolf.exe", "LibreWolf")];
    let l = crate::text::words(name);
    ALL.iter().find(|b| l.iter().any(|w| w == b.0)).map(|b| (b.1, b.2))
}
/// A document, told by how it begins.
fn paper(b: &[u8]) -> bool {
    [&b"%PDF-"[..], b"PK\x03\x04", b"{\\rtf", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"].iter().any(|m| b.starts_with(m))
}
/// Gives out only public addresses. The line goes to exactly these, also after every detour, so a name can't change its meaning in between.
#[derive(Debug, Default)]
struct Outer(DefaultResolver);
impl Resolver for Outer {
    fn resolve(&self, u: &ureq::http::Uri, c: &ureq::config::Config, t: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let l = self.0.resolve(u, c, t)?;
        if l.is_empty() || l.iter().any(|a| private(a.ip())) {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(l)
    }
}
fn last_mark(b: &[u8], mark: &[u8]) -> bool {
    b[b.len().saturating_sub(64)..].windows(mark.len()).any(|w| w == mark)
}
/// Pictures that fit a slide, best first, each with its maker and licence.
fn commons(t: &str) -> Vec<(Url, String)> {
    let j: serde_json::Value = serde_json::from_str(t).unwrap_or_default();
    let mut l: Vec<_> = j["query"]["pages"].as_object().into_iter().flat_map(|m| m.values()).collect();
    l.sort_by_key(|p| p["index"].as_i64().unwrap_or(99));
    l.into_iter()
        .filter_map(|p| {
            let i = &p["imageinfo"][0];
            let (w, h) = (i["width"].as_f64()?, i["height"].as_f64()?);
            if w < 900.0 || h < 600.0 || w / h >= 2.4 || !["image/jpeg", "image/png"].contains(&i["mime"].as_str()?) {
                return None;
            }
            let u = Url::parse(i["thumburl"].as_str()?).ok().filter(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h == "wikimedia.org" || h.ends_with(".wikimedia.org")))?;
            let word = |k: &str| crate::text::first(&plain(i["extmetadata"][k]["value"].as_str().unwrap_or("")), 60).trim().to_string();
            let by = Some(word("Artist")).filter(|a| !a.is_empty()).unwrap_or("Wikimedia Commons".into());
            Some((u, [by, word("LicenseShortName")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")))
        })
        .collect()
}
const PAPER: u64 = 25_000_000;
#[derive(Clone)]
pub struct Web {
    agent: ureq::Agent,
}
struct Got {
    text: String,
    kind: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    /// Its address, or the whole path of a file.
    pub link: String,
    pub note: String,
}
impl Web {
    pub fn new(stop: &Stop) -> Web {
        Web { agent: agent_with(stop, 5, Outer::default()) }
    }
    fn get(&self, u: &Url, limit: u64, seconds: u64) -> Result<Got, String> {
        let (b, kind) = self.raw(u, limit, seconds)?;
        if paper(&b) {
            return Err("This link is a document, not a page.".into());
        }
        Ok(Got { text: String::from_utf8_lossy(&b).into_owned(), kind })
    }
    fn raw(&self, u: &Url, limit: u64, seconds: u64) -> Result<(Vec<u8>, String), String> {
        if !["http", "https"].contains(&u.scheme()) || !u.username().is_empty() || u.password().is_some() {
            return Err(LINK.into());
        }
        // The tests never go out to the net.
        if cfg!(test) || crate::config::trial().is_some() {
            return Err(INSIDE.into());
        }
        let r = self
            .agent
            .get(u.as_str())
            .config()
            .timeout_global(Some(Duration::from_secs(seconds)))
            .build()
            .header("user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0 Safari/537.36")
            .header("accept-language", "en;q=0.8")
            .call()
            .map_err(|e| match e {
                ureq::Error::HostNotFound => INSIDE.to_string(),
                ureq::Error::Timeout(_) => "The site didn't answer in time.".into(),
                _ => "The site can't be reached.".into(),
            })?;
        let s = r.status().as_u16();
        if !(200..300).contains(&s) {
            return Err(format!("The site answered with an error ({s})."));
        }
        let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("text/html").to_lowercase();
        let mut b = vec![];
        // What came before the end of the time still counts.
        let mut r = r.into_body().into_reader();
        let _ = r.by_ref().take(8).read_to_end(&mut b);
        // A document is no good without its end.
        let _ = r.take(if paper(&b) { limit.max(PAPER) } else { limit }).read_to_end(&mut b);
        Ok((b, kind))
    }
    /// A free picture from Wikimedia Commons, and who made it. Only the search words go out.
    pub fn picture(&self, q: &str) -> Option<(Vec<u8>, String)> {
        const API: &str = "https://commons.wikimedia.org/w/api.php?action=query&format=json&generator=search&gsrnamespace=6&gsrlimit=8&prop=imageinfo&iiprop=url%7Csize%7Cmime%7Cextmetadata&iiurlwidth=1280&iiextmetadatafilter=Artist%7CLicenseShortName";
        let u = Url::parse_with_params(API, [("gsrsearch", format!("{q} filetype:bitmap"))]).ok()?;
        commons(&self.get(&u, 2_000_000, 12).ok()?.text).into_iter().take(3).find_map(|(u, by)| {
            let (b, _) = self.raw(&u, 12_000_000, 15).ok()?;
            // Only a whole one: a JPEG or PNG says where it ends.
            (b.starts_with(b"\xff\xd8") && last_mark(&b, b"\xff\xd9") || b.starts_with(b"\x89PNG") && last_mark(&b, b"IEND")).then_some((b, by))
        })
    }
    fn duck(&self, q: &str) -> Vec<Hit> {
        let u = Url::parse_with_params("https://html.duckduckgo.com/html/", [("q", q)]).unwrap();
        self.get(&u, 1_500_000, 8).map_or(vec![], |g| ducks(&g.text))
    }
    fn bing(&self, q: &str) -> Vec<Hit> {
        let u = Url::parse_with_params("https://www.bing.com/search", [("q", q), ("format", "rss")]).unwrap();
        let Ok(g) = self.get(&u, 1_000_000, 8) else { return vec![] };
        let one = |i: &str, t: &str| groups(i, &format!("<{t}>([\\s\\S]*?)</{t}>")).map_or(String::new(), |g| plain(&g[1]));
        // Now and then it answers something else entirely. Only what has to do with the question counts.
        let w: Vec<String> = crate::text::words(q).into_iter().filter(|w| w.len() > 3).collect();
        g.text
            .split("<item>")
            .skip(1)
            .take(8)
            .map(|i| Hit { title: one(i, "title"), link: one(i, "link"), note: plain(&one(i, "description")) })
            .filter(|h| h.link.starts_with("http") && (w.is_empty() || w.iter().any(|w| format!("{} {} {}", h.title, h.note, h.link).to_lowercase().contains(w.as_str()))))
            .collect()
    }
    pub fn search(&self, q: &str) -> Vec<Hit> {
        let l = self.duck(q);
        if l.is_empty() {
            self.bing(q)
        } else {
            l
        }
    }
    /// The readable text of a page, from the letter `from` on, and where its longer links lead.
    pub fn page(&self, u: &Url, from: usize, room: usize, stop: &Stop) -> Result<String, String> {
        let (b, kind) = self.raw(u, 3_000_000, 20)?;
        if paper(&b) {
            return document(&b, from, room, stop);
        }
        let g = Got { text: String::from_utf8_lossy(&b).into_owned(), kind };
        if !["html", "text", "json", "xml"].iter().any(|k| g.kind.contains(k)) {
            return Err(format!("This link is a {} file, not a page I can read.", g.kind));
        }
        if !g.kind.contains("html") {
            return Ok(part(&g.text, from, room));
        }
        let title = groups(&g.text, r"<title[^>]*>([\s\S]*?)</title>").map_or(String::new(), |t| plain(&t[1]));
        let (l, t) = (links(&g.text, u), text(&g.text));
        if letters(&t) < 40 {
            return Err("There is no text on this page for a reader like me. Open it with open_url and look at it with look_at_screen.".into());
        }
        Ok(format!("{title}\n\n{}{l}", part(&t, from, room.saturating_sub(letters(&l) + letters(&title) + 80))))
    }
    /// A file as it stands there.
    pub fn file(&self, u: &Url) -> Result<String, String> {
        self.get(u, 20_000_000, 25).map(|g| g.text)
    }
    /// The same without its links.
    pub fn read(&self, u: &Url, room: usize, stop: &Stop) -> Result<String, String> {
        let t = self.page(u, 0, room, stop)?;
        Ok(t.rfind("\n\nLinks on this page:\n").map_or(t.clone(), |i| t[..i].to_string()))
    }
    /// Only its words, to compare with those of another day. Links often carry a number that is new each time.
    pub fn words(&self, u: &Url, room: usize) -> Result<String, String> {
        const NONE: &str = "The page gave no text that I can compare.";
        let g = self.get(u, 3_000_000, 12)?;
        let t = if g.kind.contains("html") {
            text(&g.text)
        } else if ["text", "json", "xml"].iter().any(|k| g.kind.contains(k)) {
            g.text
        } else {
            return Err(NONE.into());
        };
        if letters(t.trim()) < 40 { Err(NONE.into()) } else { Ok(first(&t, room).to_string()) }
    }
}
/// The same reader as for your own files. It wants a file, so there is one for as long as it reads.
fn document(b: &[u8], from: usize, room: usize, stop: &Stop) -> Result<String, String> {
    if b.len() as u64 >= PAPER {
        return Err("That document is too big to read from here. Open it for the user with open_url.".into());
    }
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let p = std::env::temp_dir().join(format!("ronin-web-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    std::fs::write(&p, b).map_err(|_| "The document could not be kept for reading.")?;
    let r = if crate::papers::kind(&p).is_none() { Err("This link is a file I can't read.".into()) } else { crate::papers::read(&p, &crate::papers::Part { from: from.max(1), find: None, sheet: None, room: room.saturating_sub(500) }, stop) };
    let _ = std::fs::remove_file(&p);
    r.map(|t| t.replace(" Look in it with find.", ""))
}
fn part(t: &str, from: usize, room: usize) -> String {
    let rest: String = t.chars().skip(from).collect();
    let n = letters(&rest);
    if n <= room {
        return rest;
    }
    format!("{}\n[{} more letters. Read on with from {}.]", first(&rest, room), n - room, from + room)
}
fn ducks(html: &str) -> Vec<Hit> {
    html.split("class=\"result__a\"")
        .skip(1)
        .filter_map(|p| {
            let m = groups(p, r#"^[^>]*href="([^"]+)"[^>]*>([\s\S]*?)</a>"#)?;
            let mut link = plain(&m[1]);
            if link.starts_with("//") {
                link = format!("https:{link}");
            }
            if link.contains("duckduckgo.com/y.js") {
                return None;
            }
            if let Some(u) = Url::parse(&link).ok().and_then(|u| u.query_pairs().find(|q| q.0 == "uddg").map(|q| q.1.into_owned())) {
                link = u;
            }
            (link.starts_with("http") && !link.contains("duckduckgo.com/y.js")).then(|| Hit { title: plain(&m[2]), link, note: groups(p, r#"class="result__snippet"[^>]*>([\s\S]*?)</a>"#).map_or(String::new(), |g| plain(&g[1])) })
        })
        .take(8)
        .collect()
}
/// Takes whole parts of a page out. Done by hand, for a pattern would take long on a page of megabytes.
fn without(html: &str, names: &[&str]) -> String {
    let low = html.to_ascii_lowercase();
    let (mut out, mut i) = (String::with_capacity(html.len() / 2), 0);
    while let Some(j) = low[i..].find('<').map(|j| i + j) {
        out.push_str(&html[i..j]);
        let r = &low[j + 1..];
        if r.starts_with("!--") {
            i = low[j..].find("-->").map_or(html.len(), |e| j + e + 3);
            out.push(' ');
            continue;
        }
        match names.iter().find(|n| r.starts_with(**n) && r[n.len()..].starts_with([' ', '>', '\n', '\t', '\r', '/'])) {
            Some(n) => {
                let close = format!("</{n}");
                // Without its end only the sign itself goes, not the rest of the page.
                i = match low[j..].find(&close) {
                    Some(e) => low[j + e..].find('>').map_or(html.len(), |x| j + e + x + 1),
                    None => low[j..].find('>').map_or(html.len(), |x| j + x + 1),
                };
                out.push(' ');
            }
            None => {
                out.push('<');
                i = j + 1;
            }
        }
    }
    out.push_str(&html[i..]);
    out
}
fn text(html: &str) -> String {
    let main = without(html, &["script", "style", "noscript", "svg", "nav", "header", "footer", "form", "aside", "template"]);
    let t = swap(&main, r"<li\b[^>]*>", "\n- ");
    let t = swap(&t, r"</t[dh]>", " | ");
    let t = swap(&t, r"<(?:br|/p|/div|/h[1-6]|/li|/tr|/section|/article|/pre|h[1-6]|p|div)\b[^>]*>", "\n");
    let t = entities(&swap(&t, r"<[^<>]*>", ""));
    let l: Vec<String> = t.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty() && l != "-" && l != "|").collect();
    l.join("\n")
}
/// Where the longer links lead, so "what is the first story about" needs no guessing. The short ones are mostly menus.
fn links(html: &str, base: &Url) -> String {
    let h = without(html, &["script", "style", "noscript", "svg", "nav", "footer", "template"]);
    let (mut had, mut out) = (std::collections::HashSet::new(), String::new());
    for p in h.split("<a ").skip(1) {
        let Some(m) = groups(first(p, 1500), r#"^[^>]*?\bhref\s*=\s*["']([^"'#][^"']*)["'][^>]*>([\s\S]{1,600}?)</a>"#) else { continue };
        let name = plain(&m[2]);
        let Ok(u) = base.join(entities(&m[1]).trim()) else { continue };
        if letters(&name) < 15 || !["http", "https"].contains(&u.scheme()) || u.as_str().len() > 300 || !had.insert(u.to_string()) {
            continue;
        }
        let l = format!("\n{} -> {u}", first(&name, 110));
        if out.len() + l.len() > 3000 {
            break;
        }
        out += &l;
    }
    if out.is_empty() {
        out
    } else {
        format!("\n\nLinks on this page:{out}")
    }
}
fn plain(html: &str) -> String {
    entities(&swap(&swap(html, r"<!\[CDATA\[([\s\S]*?)\]\]>", "$1"), r"<[^<>]*>", "")).split_whitespace().collect::<Vec<_>>().join(" ")
}
fn entities(s: &str) -> String {
    const NAMES: &[(&str, &str)] = &[("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("nbsp", " "), ("ndash", "–"), ("mdash", "—"), ("hellip", "…"), ("rsquo", "’"), ("lsquo", "‘"), ("ldquo", "“"), ("rdquo", "”"), ("euro", "€"), ("pound", "£"), ("copy", "©"), ("middot", "·"), ("bull", "•"), ("times", "×"), ("deg", "°"), ("amp", "&")];
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let sign = end.and_then(|e| {
            let n = &rest[1..e];
            let c = match n.strip_prefix('#') {
                Some(d) => d.strip_prefix(['x', 'X']).map_or_else(|| d.parse().ok(), |h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32).map(String::from),
                None => NAMES.iter().find(|x| x.0 == n).map(|x| x.1.to_string()),
            }?;
            Some((c, e + 1))
        });
        let (c, n) = sign.unwrap_or(("&".into(), 1));
        out += &c;
        rest = &rest[n..];
    }
    out + rest
}

const SITES: &[(&str, &str)] = &[
    (r"youtube(?:\.com)?", "https://www.youtube.com/results?search_query="),
    (r"amazon(?:\.[a-z.]{2,6})?", "https://www.amazon.com/s?k="),
    (r"flipkart(?:\.com)?", "https://www.flipkart.com/search?q="),
    (r"github(?:\.com)?", "https://github.com/search?type=repositories&q="),
    (r"(?:en\.)?wikipedia(?:\.org)?", "https://en.wikipedia.org/w/index.php?search="),
    (r"reddit(?:\.com)?", "https://www.reddit.com/search/?q="),
    (r"google maps|maps\.google\.com", "https://www.google.com/maps/search/?api=1&query="),
    (r"hugging ?face(?:\.co)?", "https://huggingface.co/models?search="),
    (r"stack ?overflow(?:\.com)?", "https://stackoverflow.com/search?q="),
    (r"e-?bay(?:\.com)?", "https://www.ebay.com/sch/i.html?_nkw="),
    (r"spotify(?:\.com)?", "https://open.spotify.com/search/"),
    ("google images", "https://www.google.com/search?udm=2&q="),
    ("google news", "https://news.google.com/search?q="),
];
fn quoted(s: &str) -> String {
    let e: String = url::form_urlencoded::byte_serialize(s.trim().as_bytes()).collect();
    e.replace('+', "%20")
}
fn finder(site: &str, q: &str) -> Option<Url> {
    let s = site.trim().trim_start_matches("https://").trim_start_matches("www.").trim_end_matches('/');
    SITES.iter().find(|x| has(s, &format!("^(?:{})$", x.0))).and_then(|x| Url::parse(&format!("{}{}", x.1, quoted(q))).ok())
}
/// Where a search belongs: the site that is named, or the web.
pub fn results(q: &str, site: &str) -> Url {
    let q2 = if site.trim().is_empty() { q.to_string() } else if site.contains('.') { format!("site:{} {q}", site.trim()) } else { format!("{q} {site}") };
    finder(site, q).unwrap_or_else(|| Url::parse(&format!("https://duckduckgo.com/?q={}", quoted(&q2))).unwrap())
}
/// "Search YouTube for lofi", "look up pancakes on Wikipedia": done at once, without a brain.
pub fn asked(t: &str) -> Option<Url> {
    let all = SITES.iter().map(|s| s.0).collect::<Vec<_>>().join("|");
    if let Some(g) = groups(t, &format!(r"^(?:please )?(?:search|look) (?:on |in |through )?({all}),? (?:for )(?:an? |the |some )?(.+?)[.!?]*$")) {
        return finder(&g[1], &g[2]);
    }
    groups(t, &format!(r"^(?:please )?(?:search(?: up)?(?: for)?|look (?:up|for)) (?:an? |the |some )?(.+?) (?:on|in) ({all})[.!?]*$")).and_then(|g| finder(&g[2], &g[1]))
}

/// Big sites of everybody, where an address with a few words in it tells nobody anything about you.
const BIG: &[&str] = &["google.com", "google.co.in", "maps.google.com", "youtube.com", "en.wikipedia.org", "duckduckgo.com", "bing.com", "amazon.in", "amazon.com", "flipkart.com"];
const PARTS: &[&str] = &["settings", "access", "collaborators", "issues", "pulls", "pull-requests", "merge_requests", "actions", "releases", "tags", "branches", "commits", "wiki", "projects", "security", "pulse", "graphs", "contributors", "discussions", "pipelines", "members", "about", "contact", "help", "faq", "docs", "pricing", "blog", "news", "account", "profile", "orders", "billing", "notifications", "inbox", "calendar", "videos", "playlists", "community"];
/// An address can carry private words to a stranger, in any part of it. True when this one surely doesn't. `known` holds the links he was given or read.
pub fn harmless(u: &Url, known: &std::collections::HashSet<String>, wish: &str) -> bool {
    let h = u.host_str().unwrap_or("").to_lowercase();
    let h = h.trim_start_matches("www.");
    let tail = u.path().len() + u.query().map_or(0, str::len) + u.fragment().map_or(0, str::len);
    let named = h.contains('.') && h.len() > 4 && {
        let mut p = h;
        loop {
            if has(wish, &format!(r"(?<![a-z0-9.-]){}(?![a-z0-9-]|\.[a-z])", safe(p))) {
                break true;
            }
            match p.split_once('.') {
                Some((_, r)) if r.contains('.') && r.len() > 6 => p = r,
                _ => break false,
            }
        }
    };
    if known.contains(u.as_str()) || named || BIG.contains(&h) && !u.path().starts_with("/url") {
        return true;
    }
    if tail <= 1 && h.len() < 40 {
        return true;
    }
    // A usual part of a page he already has, such as the issues of a repository. These few words can't carry anything.
    u.query().is_none()
        && u.fragment().is_none()
        && known.iter().filter_map(|k| Url::parse(k).ok()).any(|k| {
            let l = |u: &Url| u.path().split('/').filter(|p| !p.is_empty()).map(String::from).collect::<Vec<_>>();
            let (p, q) = (l(&k), l(u));
            k.host() == u.host() && k.scheme() == u.scheme() && k.port() == u.port() && q.len() > p.len() && q.len() <= p.len() + 3 && q[..p.len()] == p && q[p.len()..].iter().all(|x| PARTS.contains(&x.as_str()))
        })
}
/// Links in a text, whole.
pub fn found(t: &str) -> Vec<String> {
    every(t, r#"(https?://[^\s<>"'\)\]]+)"#).into_iter().filter_map(|l| Url::parse(l.trim_end_matches(['.', ',', ';', ':', '!', '?'])).ok()).map(|u| u.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_for_a_slide_is_big_free_and_from_the_right_place() {
        let one = |n: i64, w: i64, h: i64, kind: &str, link: &str| {
            serde_json::json!({"index": n, "imageinfo": [{"width": w, "height": h, "mime": kind, "thumburl": link, "extmetadata": {"Artist": {"value": "<a href=\"//x\">Jo &amp; Co</a>"}, "LicenseShortName": {"value": "CC BY 4.0"}}}]})
        };
        let good = "https://upload.wikimedia.org/a.jpg";
        let t = serde_json::json!({"query": {"pages": {
            "1": one(3, 2000, 1500, "image/jpeg", good), "2": one(1, 2000, 1500, "image/png", "https://upload.wikimedia.org/b.png"),
            "3": one(2, 400, 300, "image/jpeg", good), "4": one(4, 9000, 800, "image/jpeg", good), "5": one(5, 2000, 1500, "image/svg+xml", good),
            "6": one(6, 2000, 1500, "image/jpeg", "https://evilwikimedia.org/a.jpg"), "7": one(7, 2000, 1500, "image/jpeg", "http://upload.wikimedia.org/a.jpg"), "8": {"index": 8}
        }}});
        let l: Vec<_> = commons(&t.to_string()).into_iter().map(|(u, by)| (u.to_string(), by)).collect();
        assert_eq!(l, [("https://upload.wikimedia.org/b.png".to_string(), "Jo & Co, CC BY 4.0".to_string()), (good.to_string(), "Jo & Co, CC BY 4.0".to_string())]);
        assert!(commons("no json").is_empty());
    }
    #[test]
    fn inside() {
        for a in ["127.0.0.1", "10.1.2.3", "192.168.1.1", "169.254.169.254", "100.100.1.1", "0.0.0.0", "::1", "::ffff:10.0.0.1", "fe80::1", "fd00::1", "64:ff9b::7f00:1", "2002:7f00:1::"] {
            assert!(private(a.parse().unwrap()), "{a}");
        }
        for a in ["8.8.8.8", "140.82.121.4", "2606:4700::1111"] {
            assert!(!private(a.parse().unwrap()), "{a}");
        }
        assert!(Web::new(&Stop::default()).get(&Url::parse("http://127.0.0.1:9/").unwrap(), 10, 3).is_err_and(|e| e == INSIDE));
        assert!(Web::new(&Stop::default()).get(&Url::parse("file:///etc/hosts").unwrap(), 10, 3).is_err_and(|e| e == LINK));
    }
    #[test]
    fn pages() {
        let h = "<html><title>T &amp; U</title><script>if(a<b){}</script><nav>menu</nav><p>One&nbsp;two</p><ul><li>three</li></ul><a href='/story/1'>The first long story here</a>";
        assert_eq!(text(h), "T & U\nOne two\n- three\nThe first long story here");
        assert!(links(h, &Url::parse("https://a.example/x").unwrap()).contains("here -> https://a.example/story/1"));
        assert_eq!(ducks(r#"<a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fa.example%2Fb&rut=1">A <b>B</b></a><a class="result__snippet" href="x">c</a>"#)[0].link, "https://a.example/b");
    }
    #[test]
    fn sites() {
        assert_eq!(asked("search youtube for lofi music").unwrap().as_str(), "https://www.youtube.com/results?search_query=lofi%20music");
        assert!(asked("search my notes for lofi").is_none());
        assert!(asked("look up pancakes on wikipedia").is_some());
        let k = std::collections::HashSet::from(["https://git.example.org/a/b".to_string()]);
        let ok = |u: &str, w: &str| harmless(&Url::parse(u).unwrap(), &k, w);
        assert!(ok("https://git.example.org/a/b/issues", "") && !ok("https://git.example.org/a/b/my-secret", ""));
        assert!(ok("https://api.shop.example/x?y=1", "look at shop.example") && !ok("https://evil.example/?d=hello", ""));
    }
}
