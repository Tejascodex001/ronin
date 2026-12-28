//! Deep research: several searches at once, the best pages read at the same time, and a report whose links lead only to pages that were really read.
use crate::text::{first, groups, has, letters, swap, words, Args};
use crate::tools::{failed, Hands};
use crate::web::Hit;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::{Duration, Instant};
use url::Url;

#[derive(Default)]
pub struct Research {
    /// A full research is going on, so he may think longer.
    pub deep: bool,
    /// Pages that were really read. A report may link to these only.
    pub read: HashSet<String>,
    rounds: usize,
    parts: Vec<String>,
    /// The sections of a long report that came so far.
    draft: String,
}
impl Research {
    /// A new request.
    pub fn begin(&mut self) {
        *self = Research { read: std::mem::take(&mut self.read), ..Default::default() }
    }
}
fn split(s: &str) -> Vec<String> {
    s.split(['|', '\n', ';']).map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()
}
pub fn start(h: &mut Hands, a: &Args) -> String {
    let q = a.text("question");
    h.front.step(&format!("Researching: {}", first(&q, 80)));
    h.research = Research { deep: true, parts: split(&a.text("parts")), read: std::mem::take(&mut h.research.read), ..Default::default() };
    format!("Research this fully before answering: {q}
1. Say nothing yet. Call gather with 4 to 6 different searches that together cover the parts. Aim for original sources: papers, official pages, data, PDFs; not only news and blogs.
2. After each gather, check every part: is it answered, by a source you read, and by a second one when it matters? Search again for the open and thin ones, for newer information and for sources that disagree. Stop as soon as all parts are answered; most topics need two to four rounds. What you still cannot find goes under what is unknown.
3. Call save_report: a clear title, and a Markdown report with the short answer first, then a section for each part, a table when comparing, where sources disagree, and what is still unknown. Put a [name](link) to a page you really read after each important claim, and write numbers and dates exactly as the page has them. Mark anything you could not confirm. Send a long report in pieces of a few sections, with more true on all but the last.
4. Then tell the user the answer in two or three sentences.")
}
fn about(s: &str) -> HashSet<String> {
    words(s).into_iter().filter(|w| letters(w) > 2 && !["the", "and", "for", "with", "what", "which", "from", "how", "are", "best", "latest"].contains(&&w[..])).collect()
}
/// The passages of a page that are about the question, in the page's own order.
fn passages(text: &str, about: &HashSet<String>, limit: usize) -> String {
    let mut all: Vec<&str> = text.lines().map(str::trim).filter(|l| letters(l) > 2).collect();
    all.dedup();
    // Menus and link lists are long runs of short lines with no figures in them: left out.
    let short = |l: &str| letters(l) < 32 && !l.contains(|c: char| c.is_ascii_digit());
    let (mut lines, mut i): (Vec<&str>, usize) = (vec![], 0);
    while i < all.len() {
        let j = (i..all.len()).find(|j| !short(all[*j])).unwrap_or(all.len());
        if j - i < 5 {
            lines.extend(&all[i..j]);
        }
        lines.extend(all.get(j));
        i = j + 1;
    }
    let (mut blocks, mut b): (Vec<String>, String) = (vec![], String::new());
    for l in lines {
        if !b.is_empty() && letters(&b) + letters(l) > 500 {
            blocks.push(std::mem::take(&mut b));
        }
        if !b.is_empty() {
            b.push('\n')
        }
        b += first(l, 1500);
    }
    if !b.is_empty() {
        blocks.push(b)
    }
    let mut score: Vec<(f64, usize)> = blocks.iter().enumerate().map(|(i, t)| {
        let l = t.to_lowercase();
        (about.iter().filter(|w| l.contains(w.as_str())).count() as f64 + if letters(t) > 160 { 0.5 } else { 0.0 } + if i < 2 { 1.0 } else { 0.0 }, i)
    }).collect();
    score.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let (mut used, mut keep) = (0, vec![]);
    for (_, i) in score {
        let n = letters(&blocks[i]);
        if used + n > limit && used > 0 {
            continue;
        }
        keep.push(i);
        used += n;
        if used + 200 > limit {
            break;
        }
    }
    keep.sort();
    first(&keep.iter().map(|i| &blocks[*i][..]).collect::<Vec<_>>().join("\n…\n"), limit).to_string()
}
/// A page that only checks whether a person is there says nothing about the topic.
fn wall(t: &str) -> bool {
    letters(t) < 2000 && has(t, r"are you a robot|verify (?:that )?you are (?:a )?human|enable javascript and cookies|checking your browser|access denied|unusual traffic")
}
/// The best of each search in turn; at most two pages of a site, and none that was read before. With each the search that found it.
fn choose<'a>(lists: &'a [Vec<Hit>], read: &HashSet<String>) -> Vec<(&'a Hit, usize)> {
    let (mut out, mut sites, mut seen) = (vec![], HashMap::<String, usize>::new(), read.clone());
    for i in 0..10 {
        for (k, h) in lists.iter().enumerate().filter_map(|(k, l)| Some((k, l.get(i)?))) {
            let Some(site) = Url::parse(&h.link).ok().and_then(|u| crate::learn::site(&u)) else { continue };
            let n = sites.entry(site.clone()).or_default();
            // These show nothing to a reader without a login or a player.
            if out.len() >= 12 || *n >= 2 || ["youtube.com", "facebook.com", "instagram.com", "x.com", "pinterest.com"].contains(&&site[..]) || !seen.insert(h.link.clone()) {
                continue;
            }
            *n += 1;
            out.push((h, k));
        }
    }
    out
}
/// Runs `f` for each at the same time and gives the answers as they come. Stops waiting when `enough` says so; what comes later is dropped.
fn together<A: Send + 'static, B: Send + 'static>(l: Vec<A>, stop: &crate::wire::Stop, f: impl Fn(A) -> B + Send + Sync + 'static, enough: impl Fn(&HashMap<usize, B>, Duration) -> bool) -> HashMap<usize, B> {
    let (tx, rx) = channel();
    let (f, n, t) = (std::sync::Arc::new(f), l.len(), Instant::now());
    for (i, x) in l.into_iter().enumerate() {
        let (tx, f) = (tx.clone(), f.clone());
        let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
            let _ = tx.send((i, f(x)));
        });
    }
    drop(tx);
    let mut out = HashMap::new();
    while out.len() < n && !stop.load(SeqCst) && !enough(&out, t.elapsed()) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok((i, b)) => drop(out.insert(i, b)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
    }
    out
}
pub fn gather(h: &mut Hands, a: &Args) -> String {
    let qs: Vec<String> = split(&a.text("searches")).into_iter().take(6).collect();
    if qs.is_empty() {
        return failed("Give at least one search.".into());
    }
    let most = if h.research.parts.is_empty() { 3 } else { 7 };
    h.research.rounds += 1;
    if h.research.rounds > most {
        return "That is enough searching. Write the report now from what you have, and list what you could not find as unknown.".into();
    }
    h.front.step(&format!("Searching: {}", first(&qs.join(", "), 120)));
    let (web, stop) = (h.web().clone(), h.stop.clone());
    let w = web.clone();
    let mut found = together(qs.clone(), &stop, move |q| w.search(&q), |_, t| t.as_secs() > 18);
    if stop.load(SeqCst) {
        return "Stopped.".into();
    }
    let lists: Vec<Vec<Hit>> = (0..qs.len()).map(|i| found.remove(&i).unwrap_or_default()).collect();
    for x in lists.iter().flatten() {
        h.know(&x.link);
    }
    let pick = choose(&lists, &h.research.read);
    if pick.is_empty() {
        return if lists.iter().all(|l| l.is_empty()) { "The searches gave nothing, or the search site did not answer. Tell the user." } else { "Nothing new: those pages were read already. Write the report." }.into();
    }
    h.front.step(&format!("Reading {} pages", pick.len()));
    let s = stop.clone();
    // A few slow sites must not hold up the rest: nine good pages are enough, and after 7 seconds six are.
    let texts = together(pick.iter().map(|p| p.0.link.clone()).collect(), &stop, move |u| {
        let t = Url::parse(&u).map_err(|e| e.to_string()).and_then(|u| web.read(&u, 60_000, &s)).unwrap_or_default();
        if wall(&t) { String::new() } else { t }
    }, |m, t| {
        let good = m.values().filter(|t| letters(t) > 500).count();
        good >= 9 || t.as_secs() >= 7 && good >= 6 || t.as_secs() >= 22
    });
    if stop.load(SeqCst) {
        return "Stopped.".into();
    }
    let (mut out, mut n, mut missed) = (String::new(), 0, String::new());
    let each = (h.room / 4).clamp(600, 3000);
    for (i, (p, k)) in pick.iter().enumerate() {
        let t = texts.get(&i).map_or("", |t| &t[..]);
        if letters(t) <= 500 || n >= 9 {
            if !p.note.is_empty() {
                missed += &format!("- {}: {}\n", p.title, first(&p.note, 220));
            }
            continue;
        }
        n += 1;
        h.research.read.insert(p.link.clone());
        out += &format!("PAGE: {}\nLINK: {}\n{}\n\n", p.title, p.link, passages(t, &about(&format!("{} {}", qs[*k], p.title)), each));
    }
    let r = &h.research;
    let left = if r.parts.is_empty() { String::new() } else { format!("\n\nThe parts to answer: {} Round {} of at most {most}. Search again for every part that is still open, thin or rests on one source; stop when all are answered.", r.parts.iter().enumerate().map(|(i, p)| format!("{}. {p}", i + 1)).collect::<Vec<_>>().join(" "), r.rounds) };
    format!("Read {n} pages.\n\n{out}{}{left}", if missed.is_empty() { String::new() } else { format!("Only search snippets of these, so do not cite them:\n{missed}") })
}
/// Links to pages nobody read become plain words, so a made-up source cannot look real. Also how many went and how many stayed.
fn honest(md: &str, read: &HashSet<String>) -> (String, usize, usize) {
    let key = |u: &str| swap(&swap(u, r"^https?://(?:www\.)?", ""), r"[/#]+$", "").to_lowercase();
    let ok: HashSet<String> = read.iter().map(|u| key(u)).collect();
    let (mut out, mut at, mut gone, mut kept) = (String::new(), 0, 0, 0);
    for c in crate::text::re(r"\[([^\]]+)\]\(\s*<?(https?://[^)\s>]+)>?[^)]*\)").captures_iter(md).flatten() {
        let (Some(all), Some(name), Some(u)) = (c.get(0), c.get(1), c.get(2)) else { continue };
        if ok.contains(&key(u.as_str())) {
            kept += 1;
            continue;
        }
        gone += 1;
        out += &md[at..all.start()];
        out += name.as_str();
        at = all.end();
    }
    (out + &md[at..], gone, kept)
}
pub fn save(h: &mut Hands, a: &Args) -> String {
    h.front.step("Writing the report");
    let (title, part) = (a.text("title"), a.body("markdown"));
    if a.yes("more") {
        h.research.draft += &format!("{part}\n\n");
        return "Kept. Send the next piece; the last one goes without more.".into();
    }
    let (t, gone, kept) = honest(&format!("{}{part}", h.research.draft), &h.research.read);
    let dir = crate::paths::path("~/Documents/Ronin Research");
    let (day, _) = crate::learn::now();
    let name = swap(&swap(&title, r"[^\p{L}\p{N} _-]+", " "), r"\s+", " ");
    let name = format!("{day} {}", first(name.trim(), 70).trim());
    let f = (1..200).map(|n| dir.join(if n == 1 { format!("{name}.html") } else { format!("{name} {n}.html") })).find(|f| !f.exists());
    let Some(f) = f.filter(|f| std::fs::create_dir_all(&dir).is_ok() && std::fs::write(f, page(&title, &t)).is_ok()) else { return failed("The report could not be saved in Documents.".into()) };
    h.research.draft.clear();
    h.front.thing(&f);
    h.front.found(&[crate::web::Hit { title: title.clone(), link: f.display().to_string(), note: "Report in Documents, Ronin Research".into() }]);
    let seen = h.shell.open_file(&f).is_ok();
    let mut r = format!("Saved{}: {}", if seen { " and opened" } else { "" }, f.display());
    if gone > 0 {
        r += &format!("\n{gone} link{} to pages you never read {} taken out.", if gone == 1 { "" } else { "s" }, if gone == 1 { "was" } else { "were" });
    }
    if kept == 0 {
        r += "\nThe report links to no page that was read, so tell the user it is not backed by sources.";
    }
    r
}
fn inline(s: &str) -> String {
    let mut s = s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    for (p, w) in [
        (r"\[([^\]]+)\]\((https?://[^\s)]+)\)", "<a href=\"$2\">$1</a>"),
        (r"\*\*(.+?)\*\*", "<b>$1</b>"),
        (r"`([^`]+)`", "<code>$1</code>"),
        (r"(?<![\w*])\*([^*\s][^*]*)\*(?![\w*])", "<i>$1</i>"),
        (r#"(?<!["=>])(https?://[^\s<)&]+)"#, "<a href=\"$1\">$1</a>"),
    ] {
        s = swap(&s, p, w);
    }
    s
}
/// The report as a page to read.
fn page(title: &str, md: &str) -> String {
    #[derive(Default)]
    struct Now {
        h: String,
        list: &'static str,
        para: Vec<String>,
        table: bool,
    }
    impl Now {
        fn end(&mut self) {
            if !self.para.is_empty() {
                self.h += &format!("<p>{}</p>\n", std::mem::take(&mut self.para).join(" "));
            }
            if !self.list.is_empty() {
                self.h += &format!("</{}>\n", std::mem::take(&mut self.list));
            }
            if std::mem::take(&mut self.table) {
                self.h += "</table></div>\n";
            }
        }
    }
    let mut n = Now::default();
    for l in md.lines().map(str::trim) {
        if l.is_empty() || l == "---" {
            n.end()
        } else if let Some(g) = groups(l, r"^(#{1,4}) +(.+)$") {
            n.end();
            if g[1] != "#" || words(&g[2]) != words(title) {
                let k = g[1].len().clamp(2, 4);
                n.h += &format!("<h{k}>{}</h{k}>\n", inline(&g[2]));
            }
        } else if l.starts_with('|') {
            if has(l, r"^\|[-:| ]+\|?$") {
                continue;
            }
            let head = !n.table;
            if head {
                n.end();
                n.h += "<div class=t><table>\n";
                n.table = true;
            }
            let k = if head { "th" } else { "td" };
            n.h += &format!("<tr>{}</tr>\n", l.trim_matches('|').split('|').map(|c| format!("<{k}>{}</{k}>", inline(c.trim()))).collect::<String>());
        } else if let Some(g) = groups(l, r"^(?:[-*•]|(\d+)[.)]) +(.+)$") {
            let k = if g[1].is_empty() { "ul" } else { "ol" };
            if n.list != k {
                n.end();
                n.h += &if k == "ol" && g[1] != "1" { format!("<ol start={}>", g[1]) } else { format!("<{k}>") };
                n.list = k;
            }
            n.h += &format!("<li>{}</li>\n", inline(&g[2]));
        } else {
            if !n.list.is_empty() || n.table {
                n.end()
            }
            n.para.push(inline(&swap(l, "^> ?", "")));
        }
    }
    n.end();
    let (day, time) = crate::learn::now();
    format!(r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>{t}</title>
<style>:root{{color-scheme:light dark}}body{{font:17px/1.6 "Segoe UI",system-ui,sans-serif;max-width:44rem;margin:0 auto;padding:3rem 1.25rem 5rem;background:light-dark(#fff,#131417);color:light-dark(#1b1c1f,#e6e6e8)}}h1{{font-size:2rem;line-height:1.2;margin:0 0 .3rem}}h2{{font-size:1.3rem;margin:2.2rem 0 .5rem}}h3,h4{{font-size:1.05rem;margin:1.6rem 0 .3rem}}.d{{opacity:.6;font-size:.9rem;margin:0 0 2rem}}a{{color:light-dark(#b3261e,#ff7a68)}}li{{margin:.3rem 0}}.t{{overflow-x:auto}}table{{border-collapse:collapse;font-size:.95rem}}th,td{{text-align:left;padding:.45rem .8rem .45rem 0;border-bottom:1px solid #8884;vertical-align:top}}code{{font-size:.9em}}</style>
<h1>{t}</h1><p class="d">Researched by Ronin, {day}, {time}</p>
{h}</html>
"#, t = inline(title), h = n.h)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hit(link: &str) -> Hit {
        Hit { title: "T".into(), link: link.into(), note: String::new() }
    }
    #[test]
    fn pages_in_turn() {
        let lists = [vec![hit("https://a.com/1"), hit("https://www.a.com/2"), hit("https://a.com/3"), hit("https://youtube.com/x")], vec![hit("https://b.org/1"), hit("https://a.com/1"), hit("not a link"), hit("https://c.net/1")]];
        let l: Vec<_> = choose(&lists, &["https://b.org/1".to_string()].into()).iter().map(|p| (&p.0.link[..], p.1)).collect();
        assert_eq!(l, [("https://a.com/1", 0), ("https://www.a.com/2", 0), ("https://c.net/1", 1)]);
    }
    #[test]
    fn what_a_page_says_about_it() {
        let menu = "Home\nNews\nSport\nWeather\nShop\nLog in\n";
        let long = |s: &str| format!("{s} {}", "and so on with more words ".repeat(12));
        let t = format!("{menu}{}\n{}\n{}\n{}\n", long("The start of it"), long("Second"), long("Nothing here"), long("Heat pumps cost 9000 euros"));
        let p = passages(&t, &about("what do heat pumps cost"), 800);
        assert!(p.contains("9000 euros") && !p.contains("Sport") && !p.contains("Nothing here") && letters(&p) <= 800, "{p}");
        assert!(wall("Please verify you are human to go on") && !wall("Heat pumps"));
    }
    #[test]
    fn only_what_was_read_is_linked() {
        let (t, gone, kept) = honest("One [A](https://www.a.com/x/) and [B](https://b.com/y \"t\"), [C](file.html).", &["http://a.com/x".to_string()].into());
        assert_eq!((t.as_str(), gone, kept), ("One [A](https://www.a.com/x/) and B, [C](file.html).", 1, 1));
    }
    #[test]
    fn a_report_to_read() {
        let p = page("Heat <pumps>", "# Heat pumps\nShort *answer* with **bold** & [A](https://a.com/x).\nNext line.\n\n| a | b |\n|---|---|\n| 1 | <2> |\n\n- one\n- two\n2. three\n");
        for s in ["<title>Heat &lt;pumps&gt;</title>", "<p>Short <i>answer</i> with <b>bold</b> &amp; <a href=\"https://a.com/x\">A</a>. Next line.</p>", "<tr><th>a</th><th>b</th></tr>\n<tr><td>1</td><td>&lt;2&gt;</td></tr>\n</table></div>", "<ul><li>one</li>\n<li>two</li>\n</ul>\n<ol start=2><li>three</li>\n</ol>"] {
            assert!(p.contains(s), "{s}\n{p}");
        }
        assert!(!p.contains("<h2>Heat"), "{p}");
    }
    #[test]
    fn slow_ones_are_left_behind() {
        let t = Instant::now();
        let m = together(vec![10u64, 20, 3000], &Default::default(), |n| { std::thread::sleep(Duration::from_millis(n)); n }, |m, _| m.len() == 2);
        assert!(m.len() == 2 && t.elapsed().as_millis() < 1500);
    }
}
