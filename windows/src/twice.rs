//! Files that are in a folder more than once. Compared by size first, then by their beginning, and only what still looks alike is read whole.
//! At the end two files are held against each other byte by byte, so "the same" is never a guess.
use crate::files::{closed, missing, size, walk_but, Entry, SKIP};
use crate::paths::short;
use crate::tools::LOCKED;
use crate::wire::Stop;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

const START: usize = 64 << 10;
const STOPPED: &str = "Stopped by the user.";

fn fill(f: &mut File, b: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < b.len() {
        match f.read(&mut b[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}
/// The first bytes, boiled down. It only sorts out what can't be alike; the last word has `alike`.
fn start(p: &Path, b: &mut [u8]) -> Option<(u32, usize)> {
    let n = fill(&mut File::open(p).ok()?, b).ok()?;
    Some((crc32fast::hash(&b[..n]), n))
}
/// None when it was stopped or one can't be read.
fn alike(a: &Path, b: &Path, x: &mut [u8], y: &mut [u8], go: &dyn Fn() -> bool) -> Option<bool> {
    let (mut a, mut b) = (File::open(a).ok()?, File::open(b).ok()?);
    loop {
        if !go() {
            return None;
        }
        let (n, m) = (fill(&mut a, x).ok()?, fill(&mut b, y).ok()?);
        if n != m || x[..n] != y[..m] {
            return Some(false);
        }
        if n < x.len() {
            return Some(true);
        }
    }
}
pub fn find(root: &Path, stop: &Stop) -> String {
    look(root, stop, Duration::from_secs(60))
}
fn look(root: &Path, stop: &Stop, most: Duration) -> String {
    if closed(root) {
        return LOCKED.into();
    }
    if !root.is_dir() {
        return if root.exists() { format!("{} is a file. Name a folder.", short(root)) } else { missing(root) };
    }
    let (t0, mut n, mut away) = (Instant::now(), 0usize, 0usize);
    let mut by: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut whole = walk_but(root, &SKIP, 20, &mut |e: &Entry| {
        if e.plain && e.len > 0 {
            // Reading a file that is only in the cloud would download it.
            if e.cloud {
                away += 1;
            } else {
                n += 1;
                by.entry(e.len).or_default().push(e.path.clone());
            }
        }
        n < 200_000 && !stop.load(Relaxed)
    });
    let mut sizes: Vec<_> = by.into_iter().filter(|x| x.1.len() > 1).collect();
    sizes.sort_by_key(|x| std::cmp::Reverse(x.0));
    let late = || t0.elapsed() > most;
    let go = || !stop.load(Relaxed) && !late();
    let (mut x, mut y) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    let mut same: Vec<(u64, Vec<PathBuf>)> = vec![];
    'all: for (len, files) in sizes {
        let mut heads: HashMap<(u32, usize), Vec<PathBuf>> = HashMap::new();
        for f in files {
            if !go() {
                whole = false;
                break 'all;
            }
            if let Some(k) = start(&f, &mut x[..START]) {
                heads.entry(k).or_default().push(f);
            }
        }
        for l in heads.into_values().filter(|l| l.len() > 1) {
            let mut kinds: Vec<Vec<PathBuf>> = vec![];
            for f in l {
                let mut at = None;
                for (i, k) in kinds.iter().enumerate() {
                    if alike(&k[0], &f, &mut x, &mut y, &go) == Some(true) {
                        at = Some(i);
                        break;
                    }
                }
                match at {
                    Some(i) => kinds[i].push(f),
                    None => kinds.push(vec![f]),
                }
            }
            same.extend(kinds.into_iter().filter(|k| k.len() > 1).map(|mut k| {
                k.sort();
                (len, k)
            }));
        }
    }
    if stop.load(Relaxed) {
        return STOPPED.into();
    }
    whole &= !late();
    let mut rest = String::new();
    if away > 0 {
        rest += &format!("\n{away} files are only in the cloud. I left them out, as reading them would download them.");
    }
    if !whole {
        rest += "\nThe folder is very big, so I did not get to all of it.";
    }
    if same.is_empty() {
        return format!("No file is in there twice. {n} files compared by what is in them.{rest}");
    }
    let waste = |s: &(u64, Vec<PathBuf>)| s.0 * (s.1.len() as u64 - 1);
    same.sort_by(|a, b| waste(b).cmp(&waste(a)).then_with(|| a.1.cmp(&b.1)));
    let row = |s: &(u64, Vec<PathBuf>)| {
        let names: Vec<_> = s.1.iter().take(4).map(|p| p.strip_prefix(root).unwrap_or(p).display().to_string()).collect();
        format!("{}, {} times: {}{}", size(s.0), s.1.len(), names.join(" | "), if s.1.len() > 4 { " | …" } else { "" })
    };
    let more = if same.len() > 20 { format!("\n[{} smaller ones are left out.]", same.len() - 20) } else { String::new() };
    format!(
        "{} files are there more than once, compared by what is in them ({n} files). The spare copies take {}.{} What wastes the most first:\n{}{more}{rest}",
        same.len(),
        size(same.iter().map(waste).sum()),
        if whole { " This is the whole answer, no need to check it again." } else { "" },
        same.iter().take(20).map(row).collect::<Vec<_>>().join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(n: &str) -> PathBuf {
        let d = crate::paths::real(&std::env::temp_dir()).join(format!("ronin-twice-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        d
    }
    #[test]
    fn only_what_is_really_the_same() {
        let d = folder("same");
        let mut big = vec![7u8; 3_000_000];
        std::fs::write(d.join("a.bin"), &big).unwrap();
        std::fs::write(d.join("sub/copy of a.bin"), &big).unwrap();
        // Same size, same beginning, one byte apart at the very end.
        *big.last_mut().unwrap() = 8;
        std::fs::write(d.join("nearly.bin"), &big).unwrap();
        for f in ["1.txt", "2.txt", "sub/3.txt"] {
            std::fs::write(d.join(f), "hello").unwrap();
        }
        std::fs::write(d.join("4.txt"), "hallo").unwrap();
        std::fs::write(d.join("empty1"), "").unwrap();
        std::fs::write(d.join("empty2"), "").unwrap();
        std::fs::write(d.join("passwords.txt"), "hello").unwrap();
        std::fs::write(d.join(".hidden"), "hello").unwrap();
        let r = find(&d, &Stop::default());
        assert!(r.starts_with("2 files are there more than once, compared by what is in them (7 files)."), "{r}");
        assert!(!r.contains("nearly") && !r.contains("4.txt") && !r.contains("empty") && !r.contains("passwords") && !r.contains("hidden"), "{r}");
        assert!(r.contains("3 times: 1.txt | 2.txt | ") && r.contains("2 times: a.bin | "), "{r}");
        assert!(r.find("a.bin").unwrap() < r.find("1.txt").unwrap(), "the biggest waste comes first: {r}");
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Against the slow and simple way: every pair of files compared whole.
    #[test]
    fn as_the_simple_way_says() {
        let d = folder("random");
        let mut s = 99u64;
        let mut next = |n: u64| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) % n
        };
        let mut all: Vec<(String, Vec<u8>)> = vec![];
        for i in 0..120 {
            let len = [1, 2, 3, START - 1, START, START + 1][next(6) as usize];
            let mut b = vec![b'x'; len];
            let at = [0, len / 2, len - 1][next(3) as usize];
            b[at] = b'a' + next(3) as u8;
            std::fs::write(d.join(format!("{i:03}")), &b).unwrap();
            all.push((format!("{i:03}"), b));
        }
        let mut want: HashMap<&[u8], Vec<&str>> = HashMap::new();
        for (n, b) in &all {
            want.entry(b).or_default().push(n);
        }
        let mut want: Vec<_> = want.into_iter().filter(|x| x.1.len() > 1).collect();
        assert!(want.len() > 10);
        want.sort_by_key(|x| std::cmp::Reverse(x.0.len() * (x.1.len() - 1)));
        let r = find(&d, &Stop::default());
        assert!(r.starts_with(&format!("{} files are there more than once", want.len())), "{r}");
        let spare: usize = want.iter().map(|x| x.0.len() * (x.1.len() - 1)).sum();
        assert!(r.contains(&format!("The spare copies take {}.", size(spare as u64))), "{r}");
        for (_, l) in want.iter().take(20) {
            let row = format!("{} times: {}{}", l.len(), l.iter().take(4).copied().collect::<Vec<_>>().join(" | "), if l.len() > 4 { " | …" } else { "" });
            // Several may waste the same; then the names decide, so only look for those that surely are shown.
            assert!(want.len() > 20 || r.lines().any(|x| x.ends_with(&row)), "{row}\n{r}");
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn stops_and_says_when_it_is_not_all() {
        let d = folder("stop");
        for i in 0..3 {
            std::fs::write(d.join(format!("{i}")), "same").unwrap();
        }
        let s = Stop::default();
        s.store(true, Relaxed);
        assert_eq!(find(&d, &s), STOPPED);
        let r = look(&d, &Stop::default(), Duration::ZERO);
        assert!(r.contains("I did not get to all of it") && !r.contains("whole answer"), "{r}");
        std::fs::remove_dir_all(d).unwrap();
        assert!(find(Path::new("/no/such/folder"), &Stop::default()).starts_with("There is no "));
    }
}
