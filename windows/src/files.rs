//! Reading, finding and changing files. Nothing is ever lost: an old version goes to the Recycle Bin before the first change in an answer.
use crate::desk::Shell;
use crate::index;
use crate::paths::{self, elsewhere, may_change, real, secret, short};
use crate::text::{first, letters, re, safe};
use crate::tools::{LOCKED, SETTINGS};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Letters he reads at once.
const PAGE: usize = 22_500;
const BIGGEST: u64 = 20_000_000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Utf8,
    Marked,
    Wide,
    WideBig,
    Old,
}
/// What the bytes 0x80 to 0x9F are in the old Windows letters; the rest is the same as in Unicode.
const OLD: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];
fn decode(b: &[u8]) -> Option<(String, Kind)> {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16(&b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>()).ok();
    match b {
        // Half a letter at the end: writing it back would lose it.
        [0xFF, 0xFE, ..] | [0xFE, 0xFF, ..] if b.len() % 2 == 1 => None,
        [0xEF, 0xBB, 0xBF, r @ ..] => std::str::from_utf8(r).ok().map(|s| (s.to_string(), Kind::Marked)),
        [0xFF, 0xFE, r @ ..] => wide(r, u16::from_le_bytes).map(|s| (s, Kind::Wide)),
        [0xFE, 0xFF, r @ ..] => wide(r, u16::from_be_bytes).map(|s| (s, Kind::WideBig)),
        _ if b.contains(&0) => None,
        _ => Some(match std::str::from_utf8(b) {
            Ok(s) => (s.to_string(), Kind::Utf8),
            _ => (b.iter().map(|&c| if (0x80..0xA0).contains(&c) { OLD[c as usize - 0x80] } else { c as char }).collect(), Kind::Old),
        }),
    }
}
/// Back into the letters the file had, so other programs still read it. Old letters can't hold everything; then it becomes UTF-8 with its mark.
pub(crate) fn encode(s: &str, k: Kind) -> Vec<u8> {
    let marked = |s: &str| [&[0xEF, 0xBB, 0xBF], s.as_bytes()].concat();
    match k {
        Kind::Utf8 => s.as_bytes().to_vec(),
        Kind::Marked => marked(s),
        Kind::Wide => [0xFF, 0xFE].into_iter().chain(s.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        Kind::WideBig => [0xFE, 0xFF].into_iter().chain(s.encode_utf16().flat_map(u16::to_be_bytes)).collect(),
        Kind::Old => s
            .chars()
            .map(|c| match OLD.iter().position(|&o| o == c) {
                Some(i) => Some(0x80 + i as u8),
                _ if (c as u32) < 0x80 || (0xA0..0x100).contains(&(c as u32)) => Some(c as u8),
                _ => None,
            })
            .collect::<Option<_>>()
            .unwrap_or_else(|| marked(s)),
    }
}
/// Why he may not even look there.
pub(crate) fn closed(p: &Path) -> bool {
    !crate::overdrive::on() && (elsewhere(p) || secret(p) || {
        let r = real(p);
        elsewhere(&r) || secret(&r)
    })
}
pub(crate) fn missing(p: &Path) -> String {
    let near = p.parent().and_then(|d| std::fs::read_dir(d).ok()).map_or(vec![], |d| {
        let want = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| want.len() > 2 && n.to_lowercase().contains(first(&want, 5))).take(5).collect::<Vec<_>>()
    });
    format!("There is no {}.{}", short(p), if near.is_empty() { String::new() } else { format!(" In that folder are: {}", near.join(", ")) })
}
pub(crate) fn load(p: &Path) -> Result<(String, Kind), String> {
    if closed(p) {
        return Err(LOCKED.into());
    }
    let m = std::fs::metadata(p).map_err(|_| missing(p))?;
    if m.is_dir() {
        return Err(format!("{} is a folder. Use list_folder.", short(p)));
    }
    if m.len() > BIGGEST {
        return Err(format!("{} is too big to read ({}).", short(p), size(m.len())));
    }
    let b = std::fs::read(p).map_err(|e| format!("{} can't be read: {e}", short(p)))?;
    decode(&b).ok_or_else(|| format!("{} is not a text file ({}). Open it with open_file, or use a program for it with run_command.", short(p), size(m.len())))
}
pub fn size(n: u64) -> String {
    match n {
        0..=999 => format!("{n} bytes"),
        1_000..=999_999 => format!("{} KB", n / 1000),
        1_000_000..=999_999_999 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.1} GB", n as f64 / 1e9),
    }
}
/// The lines from `from` on, as many as fit.
pub fn lines(t: &str, from: usize, to: Option<usize>) -> String {
    let l: Vec<&str> = t.lines().collect();
    if l.is_empty() {
        return "The file is empty.".into();
    }
    let a = from.max(1);
    if a > l.len() {
        return format!("It has only {} lines.", l.len());
    }
    let last = to.unwrap_or(l.len()).clamp(a, l.len());
    let (mut out, mut room, mut b) = (String::new(), PAGE, a - 1);
    for x in &l[a - 1..last] {
        let n = letters(x);
        let x = if n > 2000 { format!("{} [… {} more letters in this line]", first(x, 2000), n - 2000) } else { x.to_string() };
        let n = letters(&x) + 1;
        if n > room && b >= a {
            break;
        }
        room = room.saturating_sub(n);
        out += &x;
        out.push('\n');
        b += 1;
    }
    let head = if a == 1 && b == l.len() { format!("All {b} lines:") } else { format!("Lines {a} to {b} of {}:", l.len()) };
    let more = if b < last { format!("[Read on with from {}.]", b + 1) } else { String::new() };
    format!("{head}\n{out}{more}")
}
pub fn read(p: &Path, from: usize, to: Option<usize>) -> String {
    load(p).map_or_else(|e| e, |(t, _)| lines(&t, from, to))
}

/// The lines of one text file that have these words.
pub fn within(p: &Path, find: &str) -> String {
    let want = find.to_lowercase();
    load(p).map_or_else(|e| e, |(t, _)| {
        let l: Vec<String> = t.lines().enumerate().filter(|(_, x)| x.to_lowercase().contains(&want)).take(200).map(|(i, x)| format!("{}\t{}", i + 1, first(x, 2000))).collect();
        if l.is_empty() { "Nothing in that file has those words.".into() } else { l.join("\n") }
    })
}

/// A new file beside `p` that nobody had before: what stands there already is never touched.
fn beside(p: &Path, name: &dyn Fn(u32) -> String) -> std::io::Result<(std::path::PathBuf, std::fs::File)> {
    for n in 1..1000 {
        let to = p.with_file_name(name(n));
        match std::fs::File::create_new(&to) {
            Ok(f) => return Ok((to, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}
/// The old version goes to the bin, once per answer. `new` holds the files he made himself in this answer: they need no copy.
pub(crate) fn keep(p: &Path, kept: &mut HashSet<String>, shell: &dyn Shell) -> Result<bool, String> {
    if !kept.insert(paths::key(p)) || !p.exists() {
        return Ok(false);
    }
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let (stem, end) = name.rsplit_once('.').filter(|s| !s.0.is_empty()).map_or((&*name, String::new()), |(s, e)| (s, format!(".{e}")));
    let r = beside(p, &|n| if n == 1 { format!("{stem} (before Ronin){end}") } else { format!("{stem} (before Ronin {n}){end}") }).map_err(|e| e.to_string()).and_then(|(copy, f)| {
        drop(f);
        std::fs::copy(p, &copy).map_err(|e| e.to_string()).and_then(|_| shell.trash(&copy)).inspect_err(|_| {
            let _ = std::fs::remove_file(&copy);
        })
    });
    if let Err(e) = r {
        kept.remove(&paths::key(p));
        return Err(format!("Nothing was changed: the old version could not be kept in the Recycle Bin ({e})."));
    }
    Ok(true)
}
/// Written beside it first, so a crash or a full disk can't leave half a file.
pub(crate) fn save(p: &Path, b: &[u8]) -> Result<(), String> {
    let at = real(p);
    let name = at.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let no = |e| format!("Nothing was saved in {}: {e}", short(p));
    let (new, mut f) = beside(&at, &|n| format!("{name}.ronin-{n}")).map_err(no)?;
    let r = std::io::Write::write_all(&mut f, b).and_then(|_| {
        drop(f);
        if let Ok(m) = std::fs::metadata(&at) {
            std::fs::set_permissions(&new, m.permissions())?;
        }
        std::fs::rename(&new, &at)
    });
    r.map_err(|e| {
        let _ = std::fs::remove_file(&new);
        no(e)
    })
}
fn count(t: &str) -> String {
    match t.lines().count() {
        1 => "1 line".into(),
        n => format!("{n} lines"),
    }
}
/// Words in a file with one of these endings would only look like such a file.
fn fake(p: &Path) -> Option<&'static str> {
    let e = p.extension()?.to_string_lossy().to_lowercase();
    ["docx", "xlsx", "pptx", "pdf", "doc", "xls", "ppt", "odt", "ods", "png", "jpg", "jpeg", "gif", "webp", "mp3", "mp4", "wav", "zip", "7z", "exe", "dll", "msi", "lnk"].into_iter().find(|x| *x == e)
}
pub fn write(p: &Path, text: &str, add: bool, kept: &mut HashSet<String>, shell: &dyn Shell) -> String {
    if !may_change(p) {
        return if closed(p) { LOCKED } else { SETTINGS }.into();
    }
    if p.is_dir() {
        return format!("{} is a folder.", short(p));
    }
    if let Some(e) = fake(p) {
        return format!("Nothing was saved: text alone is no real .{e} file. Save it as .txt, .md, .csv or .html, or make the file with {}.", match e { "xlsx" => "write_sheet", "docx" => "write_document", "pptx" => "write_slides", _ => "a program through run_command" });
    }
    let was = p.exists();
    let (old, kind) = match was.then(|| load(p)) {
        Some(Ok(o)) => o,
        Some(Err(e)) if add => return e,
        _ => (String::new(), Kind::Utf8),
    };
    let join = if add && !old.is_empty() && !old.ends_with('\n') && !text.starts_with('\n') { "\n" } else { "" };
    let all = if add { format!("{old}{join}{text}") } else { text.to_string() };
    // Windows PowerShell and old programs take unmarked UTF-8 for old letters.
    let kind = if !was && !text.is_ascii() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ps1") || e.eq_ignore_ascii_case("csv")) { Kind::Marked } else { kind };
    if was && all == old {
        return format!("Saved {}: it stood there like that already, {}.", short(p), count(&all));
    }
    if let Some(d) = p.parent() {
        if let Err(e) = std::fs::create_dir_all(d) {
            return format!("Nothing was saved: the folder can't be made ({e}).");
        }
    }
    let binned = match keep(p, kept, shell) {
        Ok(b) => b,
        Err(e) => return e,
    };
    if let Err(e) = save(p, &encode(&all, kind)) {
        return e;
    }
    format!("{} {}, {} now.{}", if add && was { "Added to" } else { "Saved" }, short(p), count(&all), if binned { " The old version is in the Recycle Bin." } else { "" })
}
/// The place most like what was looked for, so the next try is right.
fn near(t: &str, old: &str) -> String {
    let want = old.lines().map(str::trim).max_by_key(|l| l.len()).unwrap_or("");
    if want.len() < 4 {
        return String::new();
    }
    let l: Vec<&str> = t.lines().collect();
    let w: HashSet<&str> = want.split_whitespace().collect();
    let score = |x: &str| if x.contains(want) { 1000 } else { x.split_whitespace().filter(|p| w.contains(p)).count() * 10 / w.len().max(1) };
    match l.iter().enumerate().map(|(i, x)| (score(x), i)).max_by_key(|&(s, i)| (s, usize::MAX - i)) {
        Some((s, i)) if s >= 4 => {
            let (a, b) = (i.saturating_sub(2), (i + 3).min(l.len()));
            format!(" The nearest is at lines {} to {b}:\n{}", a + 1, l[a..b].iter().map(|x| first(x, 300)).collect::<Vec<_>>().join("\n"))
        }
        _ => " Read it first.".into(),
    }
}
pub fn edit(p: &Path, old: &str, new: &str, all: bool, kept: &mut HashSet<String>, shell: &dyn Shell) -> String {
    if !may_change(p) {
        return if closed(p) { LOCKED } else { SETTINGS }.into();
    }
    let (t, kind) = match load(p) {
        Ok(t) => t,
        Err(e) => return e,
    };
    if old.is_empty() || old == new {
        return "Nothing changed: give the text that is there now in old, and a different one in new.".into();
    }
    // Files of Windows end their lines with two signs, the brain writes only one.
    let two = t.contains("\r\n") && !old.contains("\r\n");
    let (old, new) = if two { (old.replace('\n', "\r\n"), new.replace("\r\n", "\n").replace('\n', "\r\n")) } else { (old.to_string(), new.to_string()) };
    let at: Vec<usize> = t.match_indices(&old).map(|m| m.0).collect();
    let line = |i: usize| t[..i].matches('\n').count() + 1;
    if at.is_empty() {
        return format!("Nothing changed: that old text is not in {}.{}", short(p), near(&t, &old));
    }
    if at.len() > 1 && !all {
        let l: Vec<String> = at.iter().take(8).map(|&i| line(i).to_string()).collect();
        return format!("Nothing changed: that text is there {} times, at lines {}. Give more of the text around it, or set all to true.", at.len(), l.join(", "));
    }
    let binned = match keep(p, kept, shell) {
        Ok(b) => b,
        Err(e) => return e,
    };
    let now = t.replace(&old, &new);
    if let Err(e) = save(p, &encode(&now, kind)) {
        return e;
    }
    let bin = if binned { " The old version is in the Recycle Bin." } else { "" };
    if at.len() > 1 {
        return format!("Changed {} places in {}.{bin}", at.len(), short(p));
    }
    let (n, l) = (line(at[0]), now.lines().collect::<Vec<_>>());
    let (a, b) = (n.saturating_sub(3), (n + new.matches('\n').count() + 2).min(l.len()));
    let part = l.get(a..b).unwrap_or(&[]).join("\n");
    format!("Changed line {n} of {}.{bin} Lines {} to {b} now:\n{}", short(p), a + 1, first(&part, 3000))
}
/// The folders everybody has. They are never moved or thrown away.
fn main_folder(p: &Path) -> bool {
    let k = paths::key(&real(p));
    let h = paths::key(&real(&paths::home()));
    p.parent().is_none() || k == h || paths::MAIN.iter().any(|n| k == paths::key(&real(&paths::known(n)))) || !paths::under(&real(p), &real(&paths::home())) && k.matches('/').count() < 2 || ["desktop", "documents", "downloads", "pictures", "music", "videos", "movies", "onedrive", "applications", "public", "favorites", "contacts", "links", "saved games", "searches", "3d objects"].iter().any(|n| k == format!("{h}/{n}") || k.starts_with(&format!("{h}/onedrive")) && k.ends_with(&format!("/{n}")) && k[h.len()..].matches('/').count() == 2)
}
pub fn movefile(f: &Path, t: &Path) -> String {
    if !may_change(f) || !may_change(t) {
        return if closed(f) || closed(t) { LOCKED } else { SETTINGS }.into();
    }
    if !f.exists() {
        return missing(f);
    }
    if main_folder(f) {
        return "Nothing was moved: I leave the main folders where they are.".into();
    }
    // Into a folder that is there, under its own name.
    let to = if t.is_dir() && paths::key(f) != paths::key(t) { t.join(f.file_name().unwrap_or_default()) } else { t.to_path_buf() };
    if f.is_dir() && paths::under(&to, f) {
        return "Nothing was moved: a folder can't go into itself.".into();
    }
    // A new spelling of the same name, "notes" to "Notes", finds itself there.
    if to.exists() && real(&to) != real(f) {
        return format!("Nothing was moved. Something is already at {}.", short(&to));
    }
    if let Some(d) = to.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let r = std::fs::rename(f, &to).or_else(|e| {
        // To another drive: copied, looked at, and only then taken away.
        if f.is_dir() {
            return Err(e);
        }
        let n = std::fs::copy(f, &to)?;
        if n != std::fs::metadata(f)?.len() {
            return Err(e);
        }
        std::fs::remove_file(f)
    });
    r.map_or_else(|e| format!("Nothing was moved: {e}"), |_| format!("Moved to {}.", short(&to)))
}
pub fn trash(p: &Path, shell: &dyn Shell) -> String {
    if !may_change(p) {
        return if closed(p) { LOCKED } else { SETTINGS }.into();
    }
    if !p.exists() {
        return missing(p);
    }
    if main_folder(p) {
        return "Nothing was done: I won't throw away a main folder.".into();
    }
    shell.trash(p).map_or_else(|e| format!("Nothing was done: {e}"), |_| format!("It's in the Recycle Bin: {}", short(p)))
}
pub fn folder(p: &Path) -> String {
    if !may_change(p) {
        return if closed(p) { LOCKED } else { SETTINGS }.into();
    }
    if p.exists() {
        return format!("{} is there already.", short(p));
    }
    std::fs::create_dir_all(p).map_or_else(|e| format!("Nothing was made: {e}"), |_| format!("Made {}.", short(p)))
}

pub(crate) struct Entry {
    pub path: PathBuf,
    pub dir: bool,
    /// A file, and no link to one.
    pub plain: bool,
    /// Its bytes are only in the cloud: reading it would download it.
    pub cloud: bool,
    pub len: u64,
    pub when: SystemTime,
}
#[cfg(windows)]
fn cloud(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // Offline, recall on open, recall on data access.
    m.file_attributes() & 0x44_1000 != 0
}
#[cfg(not(windows))]
fn cloud(_: &std::fs::Metadata) -> bool {
    false
}
#[cfg(windows)]
fn hidden(m: &std::fs::Metadata, n: &str) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 6 != 0 || n.starts_with('.') || n.eq_ignore_ascii_case("desktop.ini")
}
#[cfg(not(windows))]
fn hidden(_: &std::fs::Metadata, n: &str) -> bool {
    n.starts_with('.')
}
fn entries(d: &Path) -> Vec<Entry> {
    let l = std::fs::read_dir(d).map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default();
    l.into_iter()
        .filter_map(|e| {
            // On Windows this comes with the list itself, so no file is touched again.
            let m = e.metadata().ok()?;
            (!hidden(&m, &e.file_name().to_string_lossy())).then(|| Entry { path: e.path(), dir: m.is_dir(), plain: m.is_file(), cloud: cloud(&m), len: m.len(), when: m.modified().unwrap_or(SystemTime::UNIX_EPOCH) })
        })
        .collect()
}
pub fn ago(t: SystemTime) -> String {
    let s = t.elapsed().map_or(0, |d| d.as_secs());
    match s {
        0..=89 => "just now".into(),
        90..=5399 => format!("{} min ago", s / 60),
        5400..=129_599 => format!("{} hours ago", (s + 1800) / 3600),
        _ => format!("{} days ago", (s + 43_200) / 86_400),
    }
}
fn ending(p: &Path) -> String {
    p.extension().map_or("no ending".into(), |e| format!(".{}", e.to_string_lossy().to_lowercase()))
}
/// How many, of what kind, and the newest ones: enough to answer most questions without a second look.
pub fn list(p: &Path, kind: &str) -> String {
    if closed(p) {
        return LOCKED.into();
    }
    if !p.is_dir() {
        return if p.exists() { format!("{} is a file. Use read_file.", short(p)) } else { missing(p) };
    }
    let mut l = entries(p);
    let k = kind.trim().trim_start_matches(['*', '.']).to_lowercase();
    if !k.is_empty() {
        l.retain(|e| if k.starts_with("folder") { e.dir } else { !e.dir && ending(&e.path) == format!(".{k}") });
    }
    if l.is_empty() {
        return format!("Nothing in {}{}.", short(p), if k.is_empty() { String::new() } else { format!(" of the kind {k}") });
    }
    l.sort_by(|a, b| b.when.cmp(&a.when));
    let mut kinds: Vec<(String, usize)> = vec![];
    for e in &l {
        let n = if e.dir { "folders".to_string() } else { ending(&e.path) };
        match kinds.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            _ => kinds.push((n, 1)),
        }
    }
    kinds.sort_by(|a, b| b.1.cmp(&a.1));
    let head = kinds.iter().take(12).map(|(n, c)| format!("{c} {n}")).collect::<Vec<_>>().join(", ");
    let rows: Vec<String> = l.iter().take(80).map(|e| format!("{}{}, {}", e.path.file_name().unwrap_or_default().to_string_lossy(), if e.dir { "/".into() } else { format!(", {}", size(e.len)) }, ago(e.when))).collect();
    let more = if l.len() > 80 { format!("\n[{} older ones are left out. Ask for one kind to see them.]", l.len() - 80) } else { String::new() };
    format!("{}: {} in all: {head}. Newest first:\n{}{more}", short(p), l.len(), rows.join("\n"))
}
pub(crate) const SKIP: [&str; 9] = ["node_modules", "target", "__pycache__", "venv", "appdata", "library", "dist", "build", "$recycle.bin"];
/// Goes through a folder, wide first, and ends by itself on huge ones. `see` answers false to stop.
fn walk(root: &Path, see: &mut dyn FnMut(&Entry) -> bool) -> bool {
    walk_but(root, &SKIP, 15, see)
}
/// False when it did not get to the end, for want of time or because `see` had enough.
pub(crate) fn walk_but(root: &Path, skip: &[&str], seconds: u64, see: &mut dyn FnMut(&Entry) -> bool) -> bool {
    let start = std::time::Instant::now();
    let mut next = std::collections::VecDeque::from([root.to_path_buf()]);
    while let Some(d) = next.pop_front() {
        for e in entries(&d) {
            if start.elapsed().as_secs() >= seconds {
                return false;
            }
            if secret(&e.path) {
                continue;
            }
            if !see(&e) {
                return false;
            }
            // Links to other folders are not followed: they can lead round in a circle.
            if e.dir && !e.path.is_symlink() && !skip.contains(&e.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase().as_str()) {
                next.push_back(e.path);
            }
        }
    }
    true
}
pub fn find(name: &str, root: &Path, shell: &dyn Shell) -> String {
    if closed(root) {
        return LOCKED.into();
    }
    let want: Vec<String> = name.to_lowercase().split(|c: char| c.is_whitespace() || c == '*').filter(|w| !w.is_empty()).map(String::from).collect();
    if want.is_empty() {
        return "Say a part of the name.".into();
    }
    let mut l: Vec<(String, SystemTime)> = vec![];
    let whole = walk(root, &mut |e| {
        let n = e.path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if want.iter().all(|w| n.contains(w.as_str())) {
            l.push((format!("{}{}, {}", short(&e.path), if e.dir { "/" } else { "" }, ago(e.when)), e.when));
        }
        l.len() < 2000
    });
    if !whole && l.len() < 2000 {
        // Windows may know the rest.
        let had: HashSet<String> = l.iter().map(|x| x.0.clone()).collect();
        for p in index::paths(&shell.index(&index::named(&want, root)).unwrap_or_default(), root) {
            let Ok(m) = std::fs::metadata(&p) else { continue };
            let when = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let t = format!("{}{}, {}", short(&p), if m.is_dir() { "/" } else { "" }, ago(when));
            if !had.contains(&t) {
                l.push((t, when));
            }
        }
    }
    l.sort_by(|a, b| b.1.cmp(&a.1));
    let cut = if whole { "" } else { "\n[I stopped before the end. Name a smaller folder to look through all of it.]" };
    if l.is_empty() {
        return format!("Nothing called \"{name}\" in {}.{cut}", short(root));
    }
    format!("{} found, newest first:\n{}{cut}", l.len(), l.iter().take(40).map(|x| x.0.as_str()).collect::<Vec<_>>().join("\n"))
}
pub fn search(what: &str, root: &Path, kind: &str, shell: &dyn Shell) -> String {
    if closed(root) {
        return LOCKED.into();
    }
    if what.trim().is_empty() {
        return "Say what to look for.".into();
    }
    if !root.exists() {
        return missing(root);
    }
    // A pattern when it is one, and the plain words when it is not.
    let p = match fancy_regex::Regex::new(what) {
        Ok(_) => re(what),
        _ => re(&safe(what)),
    };
    let plain = !what.contains(['\\', '[', '(', '.', '*', '+', '?', '|', '^', '$', '{']);
    let low = what.to_lowercase();
    let k = kind.trim().trim_start_matches(['*', '.']).to_lowercase();
    let mut hits: Vec<(PathBuf, SystemTime, Vec<String>)> = vec![];
    let mut look = |path: &Path, len: u64, when: SystemTime| {
        if len > 2_000_000 || !k.is_empty() && ending(path) != format!(".{k}") {
            return;
        }
        let mut b = vec![];
        if std::fs::File::open(path).and_then(|f| f.take(2_000_000).read_to_end(&mut b)).is_err() {
            return;
        }
        let Some((t, _)) = decode(&b) else { return };
        if plain && !t.to_lowercase().contains(&low) {
            return;
        }
        let l: Vec<String> = t.lines().enumerate().filter(|(_, l)| if plain { l.to_lowercase().contains(&low) } else { p.is_match(l).unwrap_or(false) }).take(20).map(|(i, l)| format!("{}: {}", i + 1, first(l.trim(), 240))).collect();
        if !l.is_empty() {
            hits.push((path.to_path_buf(), when, l));
        }
    };
    let whole = if root.is_file() {
        let m = std::fs::metadata(root).ok();
        look(root, m.map_or(0, |m| m.len()), SystemTime::now());
        true
    } else {
        let mut n = 0;
        walk(root, &mut |e| {
            if !e.dir {
                look(&e.path, e.len, e.when);
                n += 1;
            }
            n < 60_000
        })
    };
    let cut = if whole { "" } else { "\n[I stopped before the end. Name a smaller folder to look through all of it.]" };
    // The words in Word, Excel and PDF files, and in what was not reached.
    let mut more = vec![];
    if let Some(q) = Some(plain && root.is_dir()).filter(|y| *y).and_then(|_| index::inside(what, root, &k)) {
        more = index::paths(&shell.index(&q).unwrap_or_default(), root);
        // A text file that was read and had no such line has only something like it.
        more.retain(|p| p.is_file() && !hits.iter().any(|h| h.0 == *p) && (!whole || crate::papers::kind(p).is_some()));
        more.truncate(20);
    }
    let also = if more.is_empty() { String::new() } else { format!("Windows' index says these have it too. See the place with read_document and find:\n{}", more.iter().map(|p| short(p)).collect::<Vec<_>>().join("\n")) };
    if hits.is_empty() {
        return if also.is_empty() { format!("Nothing found for \"{what}\" in {}.{cut}", short(root)) } else { also + cut };
    }
    hits.sort_by(|a, b| b.1.cmp(&a.1));
    let n: usize = hits.iter().map(|h| h.2.len()).sum();
    let (mut out, mut left) = (format!("{n} lines in {} files under {}:", hits.len(), short(root)), 200usize);
    for (p, _, l) in &hits {
        if left == 0 {
            out += "\n[More files are left out.]";
            break;
        }
        let l = &l[..l.len().min(left)];
        left -= l.len();
        out += &format!("\n\n{}\n{}", short(p), l.join("\n"));
    }
    if !also.is_empty() {
        out += &format!("\n\n{also}");
    }
    out + cut
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Windows knows the words in a Word file. What it says is still held against the rules, and against what is really there.
    #[test]
    fn the_index_of_windows_helps() {
        let d = paths::home().join(format!("ronin-test-index-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".ssh")).unwrap();
        for (n, t) in [("plan.docx", "x"), ("a.txt", "golden parsnips here"), ("b.txt", "only parsnips"), ("passwords.docx", "x"), (".ssh/c.docx", "x")] {
            std::fs::write(d.join(n), t).unwrap();
        }
        let url = |p: &Path| format!("file:{}", p.to_string_lossy().replace('\\', "/"));
        let l: Vec<String> = ["plan.docx", "a.txt", "b.txt", "passwords.docx", ".ssh/c.docx", "gone.docx"].iter().map(|n| url(&d.join(n))).chain([url(&paths::home().join("Other"))]).collect();
        let mut pc = crate::fake::TestShell::default();
        pc.index = Some(l.join("\n"));
        let r = search("golden parsnips", &d, "", &pc);
        let more = search("golden carrots", &d, "", &pc);
        let none = search("golden carrots", &d, "", &crate::fake::TestShell::default());
        let pattern = search("gold.*carrots", &d, "", &pc);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(r.starts_with("1 lines in 1 files") && r.contains("1: golden parsnips here") && r.contains("read_document and find:") && r.trim_end().ends_with("plan.docx"), "{r}");
        assert!(more.starts_with("Windows' index says") && more.trim_end().ends_with("plan.docx") && !more.contains("b.txt") && !more.contains("passwords"), "{more}");
        assert!(none.starts_with("Nothing found") && pattern.starts_with("Nothing found"), "{none} {pattern}");
    }

    #[test]
    fn letters_stay_as_they_were() {
        for (b, k) in [(b"caf\xe9 \x80".to_vec(), Kind::Old), (vec![0xFF, 0xFE, b'a', 0, b'\n', 0], Kind::Wide), ("héé".as_bytes().to_vec(), Kind::Utf8), (vec![0xEF, 0xBB, 0xBF, b'x'], Kind::Marked)] {
            let (s, got) = decode(&b).unwrap();
            assert_eq!(got, k);
            assert_eq!(encode(&s, k), b);
        }
        assert!(decode(b"a\0b").is_none());
        assert!(decode(&[0xFF, 0xFE, b'a', 0, b'x']).is_none() && decode(&[0xFE, 0xFF, 0]).is_none());
        assert_eq!(encode("日", Kind::Old)[..3], [0xEF, 0xBB, 0xBF]);
    }
    #[test]
    fn pages() {
        assert!(lines("a\nb", 1, None).starts_with("All 2 lines:"));
        let long = vec!["x".repeat(100); 1000].join("\n");
        assert!(lines(&long, 1, None).contains("[Read on with from 223.]"), "{}", crate::text::last(&lines(&long, 1, None), 60));
        assert!(near("one\n  let total = price * 2;\nend", "let total = price * 3;").contains("lines 1 to 3"));
    }
    #[test]
    fn guards_keep_and_walk() {
        let none = crate::fake::TestShell::default();
        if std::env::var_os("RONIN_TEST_FILES").is_none() {
            let root = std::env::temp_dir().join(format!("ronin-files-{}", std::process::id()));
            let home = root.join("home");
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&home).unwrap();
            let ok = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "files::tests::guards_keep_and_walk"])
                .env("RONIN_TEST_FILES", "1").env("HOME", &home).env("USERPROFILE", &home)
                .status().unwrap().success();
            let _ = std::fs::remove_dir_all(&root);
            assert!(ok);
            return;
        }
        struct Bin(std::sync::atomic::AtomicUsize);
        impl Shell for Bin {
            fn open_url(&self, _: &str) -> crate::desk::Res<()> { Ok(()) }
            fn open_file(&self, _: &Path) -> crate::desk::Res<()> { Ok(()) }
            fn trash(&self, p: &Path) -> crate::desk::Res<()> {
                self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = std::fs::remove_file(p);
                Ok(())
            }
            fn clipboard(&self) -> crate::desk::Res<String> { Ok(String::new()) }
            fn set_clipboard(&self, _: &str) -> crate::desk::Res<()> { Ok(()) }
            fn volume(&self) -> crate::desk::Res<(u32, bool)> { Ok((50, false)) }
            fn set_volume(&self, _: Option<u32>, _: Option<bool>) -> crate::desk::Res<()> { Ok(()) }
            fn media(&self, _: &str) -> crate::desk::Res<()> { Ok(()) }
            fn notify(&self, _: &str, _: &str) {}
            fn key(&self, _: &str) -> Option<String> { None }
            fn set_key(&self, _: &str, _: Option<&str>) -> crate::desk::Res<()> { Ok(()) }
        }
        let home = paths::home();
        let work = home.join("work");
        let desk = home.join("Desktop");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&desk).unwrap();
        let shell = Bin(std::sync::atomic::AtomicUsize::new(0));
        let secret_file = work.join("id_rsa");
        std::fs::write(&secret_file, "secret").unwrap();
        assert_eq!(read(&secret_file, 1, None), LOCKED);
        let huge = work.join("huge.txt");
        std::fs::File::create(&huge).unwrap().set_len(BIGGEST + 1).unwrap();
        assert!(read(&huge, 1, None).contains("too big to read"));
        let mut kept = HashSet::new();
        assert_eq!(write(&home.join(".bashrc"), "x", false, &mut kept, &shell), SETTINGS);
        assert!(write(&work.join("fake.pdf"), "hi", false, &mut kept, &shell).contains("no real .pdf file"));
        assert!(!work.join("fake.pdf").exists());
        let note = work.join("note.txt");
        std::fs::write(&note, "dup\ndup\n").unwrap();
        assert!(edit(&note, "dup", "one", false, &mut kept, &shell).contains("there 2 times"));
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "dup\ndup\n");
        let r = write(&note, "new\n", false, &mut kept, &shell);
        assert!(r.contains("Recycle Bin"), "{r}");
        assert_eq!(shell.0.load(std::sync::atomic::Ordering::SeqCst), 1);
        let sub = work.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        assert!(movefile(&work, &sub.join("into")).contains("can't go into itself"));
        let other = work.join("other.txt");
        std::fs::write(&other, "keep").unwrap();
        assert!(movefile(&note, &other).contains("Something is already at"));
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
        assert!(trash(&desk, &shell).contains("main folder"));
        assert!(find("id_rsa", &work, &none).starts_with("Nothing called"));
        #[cfg(unix)]
        {
            let target_dir = home.join("ext");
            std::fs::create_dir_all(&target_dir).unwrap();
            std::fs::write(target_dir.join("needle.txt"), "x").unwrap();
            std::os::unix::fs::symlink(&target_dir, work.join("lnk")).unwrap();
            assert!(find("needle", &work, &none).starts_with("Nothing called"));
        }
    }
}
