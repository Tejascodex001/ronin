//! Excel, Word and PowerPoint files, made and changed without any program for them.
use crate::files::{closed, keep, missing, save};
use crate::making;
use crate::paths::{self, may_change, short};
use crate::text::{first, has, Args};
use crate::tools::{Hands, LOCKED, SETTINGS};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

const BIGGEST: u64 = 100_000_000;

/// A folder of its own that is gone when the work is done.
struct Desk(PathBuf);
impl Desk {
    fn new() -> Result<Desk, String> {
        static N: AtomicU64 = AtomicU64::new(0);
        let d = std::env::temp_dir().join(format!("ronin-office-{}-{}", std::process::id(), N.fetch_add(1, SeqCst)));
        std::fs::create_dir_all(&d).map_err(|e| format!("there is no place to work in ({e})"))?;
        Ok(Desk(d))
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn load(p: &Path) -> Result<Vec<u8>, String> {
    if closed(p) {
        return Err(LOCKED.into());
    }
    let m = std::fs::metadata(p).map_err(|_| missing(p))?;
    if !m.is_file() || m.len() > BIGGEST {
        return Err(format!("{} is {}.", short(p), if m.is_file() { "too big for me" } else { "no file" }));
    }
    std::fs::read(p).map_err(|e| format!("{} can't be read: {}", short(p), why(&e.to_string())))
}
/// Word and Excel lock what they have open, and Windows only gives a number for that.
fn why(e: &str) -> String {
    if cfg!(windows) && has(e, r"os error (?:5|32|33)\b") {
        "it is open in a program, or write-protected. Ask the user to close it there, then try again.".into()
    } else {
        e.into()
    }
}
/// In place of the old one, which goes to the Recycle Bin.
fn put(h: &mut Hands, p: &Path, b: &[u8]) -> Result<&'static str, String> {
    // Of what is open in Word there would be a copy in the bin, and then no new file.
    if p.exists() {
        std::fs::OpenOptions::new().append(true).open(p).map_err(|e| format!("Nothing was saved: {}", why(&e.to_string())))?;
    } else if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("Nothing was saved: the folder can't be made ({e})."))?;
    }
    let shell = h.shell.clone();
    let binned = keep(p, &mut h.kept, &*shell)?;
    save(p, b).map_err(|e| why(&e))?;
    Ok(if binned { " The old version is in the Recycle Bin." } else { "" })
}
/// Made on the side first, so that a mistake in the middle costs nothing.
fn fresh(h: &mut Hands, p: &Path, make: &dyn Fn(&Path) -> Result<String, String>) -> String {
    let no = |e: String| format!("Nothing was saved: {e}");
    let r = Desk::new().and_then(|d| {
        let at = d.0.join(p.file_name().unwrap_or_default());
        let said = make(&at)?;
        let b = std::fs::read(&at).map_err(|e| e.to_string())?;
        Ok((said.replacen(&format!("Created {}", at.display()), "", 1), b))
    });
    match r.map_err(no).and_then(|(said, b)| put(h, p, &b).map(|bin| (said, bin))) {
        Ok((said, bin)) => format!("Saved {}{said}{bin}", short(p)),
        Err(e) => e,
    }
}
fn ready(p: &Path, end: &str) -> Result<(), String> {
    if !may_change(p) {
        return Err(if closed(p) { LOCKED } else { SETTINGS }.into());
    }
    if p.is_dir() || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case(end)) {
        return Err(format!("Nothing was saved: the path has to end in .{end}."));
    }
    Ok(())
}
fn full(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Array(l)) => !l.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        _ => false,
    }
}

pub fn sheet(h: &mut Hands, a: &Args) -> String {
    let p = paths::path(&a.text("path"));
    if let Err(e) = ready(&p, "xlsx") {
        return e;
    }
    let (rows, cells, chart) = (a.0.get("rows"), a.0.get("cells"), a.0.get("chart"));
    if !full(rows) && !full(cells) {
        return "Nothing was saved: give rows or cells.".into();
    }
    let (name, end) = (a.text("sheet"), a.text("at").eq_ignore_ascii_case("end"));
    let mut op = json!({});
    for (k, v) in [("rows", rows), ("cells", cells), ("chart", chart)] {
        if full(v) {
            op[k] = v.cloned().unwrap_or_default();
        }
    }
    if !p.exists() || a.yes("new_sheet") {
        op["name"] = json!(name);
        if !end {
            op["at"] = json!(a.text("at"));
        }
    }
    if !p.exists() {
        return fresh(h, &p, &|to| making::sheet(to, &op));
    }
    if chart.is_some_and(|c| full(Some(c))) && !a.yes("new_sheet") {
        return "Nothing was changed: a chart only goes into a new file. Leave it out here.".into();
    }
    if a.yes("new_sheet") {
        if full(chart) {
            return "Nothing was changed: a chart only goes into a new file. Leave it out here.".into();
        }
        op = json!({"add_sheet": op});
    } else {
        if !name.is_empty() {
            op["sheet"] = json!(name);
        }
        if end {
            op["add_rows"] = op["rows"].take();
            op.as_object_mut().unwrap().remove("rows");
        } else if full(rows) {
            // Without a place it would go over what stands there.
            if a.text("at").is_empty() {
                return "Nothing was changed: this file is there already. Say in \"at\" where the rows go: \"end\" for below the others, or the first cell, such as A8. For a new sheet in it, set new_sheet.".into();
            }
            op["at"] = json!(a.text("at"));
        }
    }
    let r = load(&p).and_then(|b| making::change_sheet(&b, &op)).map_err(|e| if e == LOCKED { e } else { format!("Nothing was changed: {e}") });
    match r.and_then(|(b, said)| put(h, &p, &b).map(|bin| (said, bin))) {
        Ok((said, bin)) => format!("Changed {}. {said}{bin}", short(&p)),
        Err(e) => e,
    }
}

pub fn document(h: &mut Hands, a: &Args) -> String {
    let p = paths::path(&a.text("path"));
    if ready(&p, "pdf").is_ok() {
        if a.text("text").is_empty() || !a.list("changes").is_empty() {
            return "Nothing was saved: a PDF is made new, from its whole text. Words in one that is there can't be changed.".into();
        }
        let (html, stop) = (making::page(&a.body("text")), h.stop.clone());
        return fresh(h, &p, &|to| {
            let b = crate::hidden::paper(&html, &stop)?;
            std::fs::write(to, b).map_err(|e| e.to_string())?;
            Ok(".".into())
        });
    }
    if let Err(e) = ready(&p, "docx") {
        return e.replace("in .docx.", "in .docx or .pdf.");
    }
    let pairs: Vec<_> = a.list("changes").into_iter().map(Args).map(|c| (c.body("old"), c.body("new"))).collect();
    if pairs.is_empty() {
        if a.text("text").is_empty() {
            return "Nothing was saved: give the text, or changes for a file that is there.".into();
        }
        let doc = json!({"text": a.body("text")});
        return fresh(h, &p, &|to| making::letter(to, &doc));
    }
    if !a.text("text").is_empty() {
        return "Nothing was changed: give either text or changes, not both.".into();
    }
    if pairs.iter().any(|c| c.0.trim().is_empty()) {
        return "Nothing was changed: every change needs the old words.".into();
    }
    let (b, counts) = match load(&p).and_then(|b| making::change_letter(&b, &pairs)) {
        Ok(r) => r,
        Err(e) if e == LOCKED => return e,
        Err(e) => return format!("Nothing was changed: {e}"),
    };
    let lost: Vec<_> = pairs.iter().zip(&counts).filter(|(_, n)| **n == 0).map(|(c, _)| format!("\"{}\"", first(&c.0, 80))).collect();
    let n: usize = counts.iter().sum();
    let miss = format!("These words don't stand in it like that, inside one line: {}.", lost.join(", "));
    if n == 0 {
        return format!("Nothing was changed: {miss}");
    }
    match put(h, &p, &b) {
        Ok(bin) => format!("Changed {} in {n} place{}.{}{bin}", short(&p), if n == 1 { "" } else { "s" }, if lost.is_empty() { String::new() } else { format!(" NOT everything: {miss}") }),
        Err(e) => e,
    }
}

pub fn slides(h: &mut Hands, a: &Args) -> String {
    let p = paths::path(&a.text("path"));
    if let Err(e) = ready(&p, "pptx") {
        return e;
    }
    let mut l = a.list("slides");
    let mut notes = vec![];
    let desk = match Desk::new() {
        Ok(d) => d,
        Err(e) => return format!("Nothing was saved: {e}"),
    };
    for (i, s) in l.iter_mut().enumerate() {
        let want = Args(s.clone()).text("picture");
        let Some(m) = s.as_object_mut() else { continue };
        m.remove("image");
        m.remove("picture_by");
        if want.is_empty() {
            continue;
        }
        if has(&want, r"[/\\]|^~|\.(?:png|jpe?g)$") {
            let f = paths::path(&want);
            if closed(&f) {
                return LOCKED.into();
            }
            m.insert("picture".into(), json!(f));
            continue;
        }
        m.remove("picture");
        if h.stop.load(SeqCst) {
            return "Stopped by the user. Nothing was made.".into();
        }
        h.front.step(&format!("Looking for a picture of {}", first(&want, 40)));
        let f = desk.0.join(i.to_string());
        match h.web().picture(first(&want, 60)).filter(|(b, _)| std::fs::write(&f, b).is_ok()) {
            Some((_, by)) => {
                m.insert("picture".into(), json!(f));
                m.insert("picture_by".into(), json!(by));
                notes.push(format!(" Slide {}: the picture is from Wikimedia Commons, its maker is named on it.", i + 1));
            }
            None => notes.push(format!(" Slide {} has NO picture: nothing free was found for \"{}\". Try other words, or leave it.", i + 1, first(&want, 60))),
        }
    }
    let deck = json!({"slides": l, "look": a.text("look"), "colour": a.text("colour")});
    let said = fresh(h, &p, &|to| making::slides(to, &deck));
    if said.starts_with("Saved ") { said + &notes.concat() } else { said }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::call;

    struct Quiet;
    impl crate::tools::Front for Quiet {
        fn step(&self, _: &str) {}
        fn words(&self, _: &str) {}
        fn confirm(&self, _: &str, _: &str, _: bool) -> bool {
            true
        }
        fn command(&self, _: &str) -> bool {
            true
        }
    }
    struct Place(PathBuf);
    impl Drop for Place {
        fn drop(&mut self) {
            // For a look with another program.
            if let Ok(to) = std::env::var("RONIN_KEEP_OFFICE") {
                for f in std::fs::read_dir(&self.0).unwrap().flatten().filter(|f| f.path().is_file()) {
                    std::fs::copy(f.path(), Path::new(&to).join(f.file_name())).unwrap();
                }
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn place(name: &str) -> (Place, Hands) {
        let d = paths::home().join(format!("ronin-test-office-{name}-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".bin")).unwrap();
        let mut pc = crate::fake::TestShell::default();
        pc.bin = Some(d.join(".bin"));
        let h = Hands::new(Default::default(), std::sync::Arc::new(pc), std::sync::Arc::new(Quiet), Default::default(), std::sync::Arc::new(|_| Ok(Box::new(crate::fake::TestDesk::default()))));
        (Place(d), h)
    }
    fn part(p: &Path, name: &str) -> String {
        let l = making::unpack(&std::fs::read(p).unwrap()).unwrap();
        String::from_utf8(l.into_iter().find(|x| x.0 == name).unwrap().1).unwrap()
    }
    #[test]
    fn a_sheet_is_made_changed_and_kept() {
        let (d, mut h) = place("sheet");
        let p = d.0.join("Costs.xlsx");
        let r = call(&mut h, "write_sheet", &Args(json!({"path": p, "rows": "Item,Cost\nTea,3\nRice,4"})));
        // The next order.
        h.kept.clear();
        let mut go = |mut v: Value| {
            v["path"] = json!(p);
            call(&mut h, "write_sheet", &Args(v))
        };
        assert!(r.starts_with("Saved ") && r.contains("Costs.xlsx with 1 sheet, 6 cells") && !r.contains("ronin-office"), "{r}");
        let before = std::fs::read(&p).unwrap();
        // Rows without a place would go over the others.
        let r = go(json!({"rows": "Oil,5"}));
        assert!(r.starts_with("Nothing was changed") && std::fs::read(&p).unwrap() == before, "{r}");
        for bad in [json!({}), json!({"cells": [{"cell": "nowhere", "value": 1}]}), json!({"sheet": "Other", "cells": [{"cell": "A1", "value": 1}]}), json!({"rows": "a", "at": "end", "chart": {"type": "bar"}})] {
            let r = go(bad.clone());
            assert!(r.starts_with("Nothing was ") && std::fs::read(&p).unwrap() == before, "{bad} {r}");
        }
        let r = go(json!({"rows": "Oil,5", "at": "end"}));
        assert!(r.starts_with("Changed ") && r.ends_with("The old version is in the Recycle Bin."), "{r}");
        let r = go(json!({"cells": [{"cell": "B5", "value": "=SUM(B2:B4)"}]}));
        assert!(r.starts_with("Changed ") && !r.contains("Recycle Bin"), "{r}");
        let r = go(json!({"rows": "x,y", "new_sheet": true, "sheet": "More"}));
        assert!(r.starts_with("Changed "), "{r}");
        let s = part(&p, "xl/worksheets/sheet1.xml");
        assert!(s.contains("Oil") && s.contains("<f>SUM(B2:B4)</f>") && s.contains("Tea"), "{s}");
        assert!(part(&p, "xl/workbook.xml").contains("name=\"More\""));
    }
    #[test]
    fn a_letter_is_made_and_changed() {
        let (d, mut h) = place("letter");
        let p = d.0.join("Letter.docx");
        let r = call(&mut h, "write_document", &Args(json!({"path": p, "text": "# Hello\nDear Sam,\nthe price is 5 euros."})));
        assert!(r.starts_with("Saved ") && !r.contains("ronin-office"), "{r}");
        let before = std::fs::read(&p).unwrap();
        let r = call(&mut h, "write_document", &Args(json!({"path": p, "changes": [{"old": "Dear Max", "new": "x"}]})));
        assert!(r.starts_with("Nothing was changed: These words") && std::fs::read(&p).unwrap() == before, "{r}");
        let r = call(&mut h, "write_document", &Args(json!({"path": p, "changes": [{"old": "Sam", "new": "Kim"}, {"old": "Dear Max", "new": "x"}]})));
        assert!(r.starts_with("Changed ") && r.contains("in 1 place.") && r.contains("NOT everything"), "{r}");
        assert!(part(&p, "word/document.xml").contains("Dear Kim"));
        for (path, want) in [("a.txt", "Nothing was saved: the path has to end in .docx or .pdf."), (".ssh/a.docx", LOCKED), (".hidden/a.docx", SETTINGS)] {
            let r = call(&mut h, "write_document", &Args(json!({"path": d.0.join(path), "text": "x"})));
            assert_eq!(r, want, "{path}");
        }
    }
    /// Printed, and read again with his own reader.
    #[test]
    fn a_letter_on_paper() {
        if !cfg!(windows) && !crate::hidden::there() {
            return;
        }
        let (d, mut h) = place("paper");
        let p = d.0.join("Bill.pdf");
        let r = call(&mut h, "write_document", &Args(json!({"path": p, "text": "# Invoice 7\n>> 3 May 2027\nDear **Zoë & Søn** <Ltd>,\n- first point\n1. numbered\n| Item | Price |\n| Tea | 3.50 |\n| Total | 3.50 |\n===\n## The end\nकीमत और பொருள்"})));
        assert!(r.starts_with("Saved ") && r.ends_with("Bill.pdf."), "{r}");
        let r = call(&mut h, "read_document", &Args(json!({"path": p})));
        for x in ["Invoice 7", "3 May 2027", "Zoë & Søn <Ltd>", "first point", "Tea", "Page 1 of 2", "Page 2 of 2", "The end"] {
            assert!(r.contains(x), "{x} in {r}");
        }
        assert!(call(&mut h, "write_document", &Args(json!({"path": p, "changes": [{"old": "a", "new": "b"}]}))).starts_with("Nothing was saved: a PDF is made new"));
    }
    #[test]
    fn slides_take_no_picture_that_is_off_limits() {
        let (d, mut h) = place("slides");
        let p = d.0.join("Talk.pptx");
        let mut go = |v: Value| call(&mut h, "write_slides", &Args(json!({"path": p, "slides": v})));
        assert_eq!(go(json!([{"title": "A", "picture": "~/.ssh/id_rsa"}])), LOCKED);
        if cfg!(windows) {
            assert_eq!(go(json!([{"title": "A", "picture": r"\\host\share\a.png"}])), LOCKED);
        }
        assert!(go(json!([])).starts_with("Nothing was saved: "));
        assert!(!p.exists());
        // The tests have no net, so this one finds none, and says so.
        let r = go(json!([{"title": "A", "picture": "a red bridge"}, {"title": "B", "chart": "Up: 5\nDown: -5", "notes": "Say it."}]));
        assert!(r.starts_with("Saved ") && r.contains("Slide 1 has NO picture") && !r.contains("ronin-office"), "{r}");
        assert!(part(&p, "ppt/notesMasters/_rels/notesMaster1.xml.rels").contains("theme2.xml") && part(&p, "ppt/theme/theme2.xml").contains("<a:theme"));
        // One bar stands on the line at zero, the other hangs from it, and both are as long.
        let s = part(&p, "ppt/slides/slide2.xml");
        let bars: Vec<(i64, i64)> = s.split("<p:sp>").filter(|x| x.contains("name=\"Shape") && x.contains("<a:ext")).filter_map(|x| crate::text::groups(x, r#"<a:off x="\d+" y="(\d+)"/><a:ext cx="\d+" cy="(\d+)""#)).map(|g| (g[1].parse().unwrap(), g[2].parse().unwrap())).filter(|b| b.1 > 1_000_000).collect();
        assert_eq!(bars.len(), 2, "{bars:?} {s}");
        assert!((bars[0].0 + bars[0].1 - bars[1].0).abs() <= 2 && (bars[0].1 - bars[1].1).abs() <= 2, "{bars:?}");
    }
}
