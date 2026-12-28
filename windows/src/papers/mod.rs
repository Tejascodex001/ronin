use crate::{text::first, wire::Stop};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
mod office;
mod pdf;
mod pictures;
mod rtf;
#[cfg(test)]
mod tests;

type Res<T> = Result<T, String>;
const BAD: &str = "I can't read that document. It may be damaged.";
const BIG: &str = "That document is too big or complicated to read.";
const LOCK: &str = "That document needs a password. Save a copy without the password first.";
const REQUEST: u64 = 128 * 1024;
const ROOM: usize = 1_000_000;
const OLE: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    Pdf,
    Word,
    Excel,
    Slides,
    OpenDocument,
    Rtf,
    Picture,
    Old,
}
pub struct Part {
    pub from: usize,
    pub find: Option<String>,
    pub sheet: Option<String>,
    pub room: usize,
}

fn extension(path: &Path) -> String {
    path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase()
}
pub fn kind(path: &Path) -> Option<Kind> {
    use Kind::*;
    let ext = match extension(path).as_str() {
        "pdf" => Some(Pdf),
        "docx" => Some(Word),
        "xlsx" | "xlsm" => Some(Excel),
        "pptx" => Some(Slides),
        "odt" | "ods" | "odp" => Some(OpenDocument),
        "rtf" => Some(Rtf),
        "doc" | "xls" | "ppt" => Some(Old),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "heic" => Some(Picture),
        _ => None,
    };
    let mut f = match File::open(path) {
        Ok(f) => f,
        Err(_) => return ext,
    };
    let mut b = [0; 1024];
    let n = f.read(&mut b).ok()?;
    let head = &b[..n];
    if head.starts_with(b"{\\rtf") {
        return Some(Rtf);
    }
    if pictures::is(head) {
        return Some(Picture);
    }
    if head.starts_with(OLE) {
        return ext.or(Some(Old));
    }
    if head.starts_with(b"PK\x03\x04") {
        let _ = f.seek(SeekFrom::End(-65536)).or_else(|_| f.rewind().map(|_| 0));
        let mut tail = Vec::new();
        f.take(65536).read_to_end(&mut tail).ok()?;
        for (s, k) in
            [("word/document.xml", Word), ("xl/workbook.xml", Excel), ("ppt/presentation.xml", Slides), ("content.xml", OpenDocument)]
        {
            if tail.windows(s.len()).any(|a| a == s.as_bytes()) {
                return Some(k);
            }
        }
    } else if head.starts_with(b"%PDF-") || ext == Some(Pdf) {
        return Some(Pdf);
    }
    ext
}

pub fn read(path: &Path, part: &Part, stop: &Stop) -> Res<String> {
    see(path, part, stop).map(|r| r.0)
}
/// The same, and the picture itself as JPEG when the file is one.
pub fn see(path: &Path, part: &Part, stop: &Stop) -> Res<(String, Option<Vec<u8>>)> {
    let t = ask(path, part, stop)?;
    Ok(match t.split_once('\0') {
        Some((t, p)) => (t.into(), pictures::back(p)),
        None => (t, None),
    })
}
fn ask(path: &Path, part: &Part, stop: &Stop) -> Res<String> {
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped.".into());
    }
    let start = Instant::now();
    let request = serde_json::json!([path.to_str().ok_or(BAD)?, part.from, part.find, part.sheet, part.room]).to_string();
    if request.len() > REQUEST as usize {
        return Err("The file name or search is too long.".into());
    }
    // The unit tests have no program of their own to start.
    if cfg!(test) {
        return here(request.as_bytes());
    }
    let mut cmd = Command::new(std::env::current_exe().map_err(|_| BAD)?);
    cmd.arg("--read-paper").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    let (mut process, _job) = {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        let pair = crate::served::contained(&mut cmd, true).map_err(|_| BAD)?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
        info.JobMemoryLimit = 700 * 1024 * 1024;
        unsafe {
            SetInformationJobObject(
                HANDLE(pair.1.as_raw_handle()),
                JobObjectExtendedLimitInformation,
                &info as *const _ as _,
                size_of_val(&info) as _,
            )
        }
        .map_err(|_| BAD)?;
        pair
    };
    #[cfg(not(windows))]
    let mut process = cmd.spawn().map_err(|_| BAD)?;
    let result = (|| {
        let mut input = process.stdin.take().ok_or(BAD)?;
        let output = process.stdout.take().ok_or(BAD)?;
        let pipe = std::thread::Builder::new()
            .spawn(move || -> Res<String> {
                input.write_all(request.as_bytes()).map_err(|_| BAD)?;
                drop(input);
                let mut reply = String::new();
                output.take((4 * ROOM + 2) as u64).read_to_string(&mut reply).map_err(|_| BAD)?;
                if reply.len() > 4 * ROOM + 1 {
                    return Err(BIG.into());
                }
                Ok(reply)
            })
            .map_err(|_| BAD)?;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped.".into());
            }
            if start.elapsed() >= Duration::from_secs(20) {
                return Err("That document took too long to read.".into());
            }
            if let Some(status) = process.try_wait().map_err(|_| BAD)? {
                if !status.success() {
                    return Err(BAD.into());
                }
                let s = pipe.join().map_err(|_| BAD)??;
                return match s.as_bytes().first() {
                    Some(b'+') => Ok(s[1..].into()),
                    Some(b'-') => Err(s[1..].into()),
                    _ => Err(BAD.into()),
                };
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    })();
    if result.is_err() {
        let _ = process.kill();
        let _ = process.wait();
    }
    result
}

pub fn child(_args: &[String]) -> i32 {
    match here(std::io::stdin().take(REQUEST + 1)) {
        Ok(s) => print!("+{s}"),
        Err(e) => print!("-{e}"),
    };
    0
}
fn here(request: impl Read) -> Res<String> {
        let v: serde_json::Value = serde_json::from_reader(request).map_err(|_| BAD)?;
        let path = Path::new(v[0].as_str().ok_or(BAD)?);
        let p = Part {
            from: v[1].as_u64().unwrap_or(1) as usize,
            find: v[2].as_str().map(String::from),
            sheet: v[3].as_str().map(String::from),
            room: v[4].as_u64().unwrap_or(0) as usize,
        };
        let k = kind(path).ok_or(BAD)?;
        if k == Kind::Old {
            let save = match extension(path).as_str() {
                "xls" => ".xlsx",
                "doc" => ".docx",
                "ppt" => ".pptx",
                _ => ".docx, .xlsx or .pptx",
            };
            return Err(format!("Please save this old document as {save} first."));
        }
        let mut b = Vec::new();
        File::open(path).map_err(|_| "I can't open that file.")?.take(64 * 1024 * 1024 + 1).read_to_end(&mut b).map_err(|_| BAD)?;
        if b.len() > 64 * 1024 * 1024 {
            return Err(BIG.into());
        }
        // Between the words and the picture stands a sign that no text has.
        inner(k, &b, &p).map(|t| t.replace('\0', "")).and_then(|t| if k == Kind::Picture { pictures::with(t, &b) } else { Ok(t) })
}

fn inner(k: Kind, b: &[u8], p: &Part) -> Res<String> {
    if b.starts_with(OLE) {
        return Err(LOCK.into());
    }
    let mut out = Output {
        p,
        find: p.find.as_deref().unwrap_or("").to_lowercase().split_whitespace().collect::<Vec<_>>().join(" "),
        text: String::new(),
        left: p.room.min(ROOM),
        cut: false,
        seen: false,
    };
    match k {
        Kind::Pdf => pdf::pages(b, &mut out)?,
        Kind::Rtf => out.lines(&rtf::parse(b)?),
        Kind::Picture => return pictures::read(b, out),
        _ => office::read(k, b, &mut out)?,
    }
    if k == Kind::Pdf && !out.seen {
        return Err("This PDF has no text in it.".into());
    }
    if out.text.is_empty() {
        return Err(if out.find.is_empty() { "There is no text to read there." } else { "I couldn't find those words." }.into());
    }
    Ok(out.text)
}

struct Output<'a> {
    p: &'a Part,
    find: String,
    text: String,
    left: usize,
    cut: bool,
    seen: bool,
}
impl Output<'_> {
    fn lines(&mut self, s: &str) {
        for (i, line) in s.lines().filter(|s| !s.trim().is_empty()).enumerate() {
            if !self.add("Line", i + 1, 0, "", line) {
                break;
            }
        }
    }
    /// The time is up before this page.
    fn later(&mut self, page: usize) {
        self.text.push_str(&format!("[The pages from {page} on are pictures, and reading those takes time. Go on with from {page}.]"));
        (self.cut, self.seen) = (true, true);
    }
    fn add(&mut self, unit: &str, n: usize, total: usize, sheet: &str, s: &str) -> bool {
        self.seen |= !s.trim().is_empty();
        if self.cut {
            return false;
        }
        // The words may stand on two lines.
        let one = |s: &str| s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        if n < self.p.from || (!self.find.is_empty() && !one(s).contains(&self.find)) {
            return true;
        }
        let label = if total == 0 && unit == "Slide" {
            format!("[Slide {n}]\n")
        } else if total > 0 {
            format!("[{unit} {n} of {total}]\n")
        } else if sheet.is_empty() {
            format!("{n}\t")
        } else {
            format!("[{sheet}, row {n}] ")
        };
        let line = format!("{label}{}\n", s.trim());
        let count = line.chars().count();
        if count <= self.left {
            self.text.push_str(&line);
            self.left -= count;
            return true;
        }
        let which = if sheet.is_empty() { unit.to_lowercase() } else { "row".into() };
        // Without the name of the sheet the ones before it would come again.
        let with = sheet.strip_prefix("Sheet ").map_or(String::new(), |s| format!("sheet \"{}\" and ", s.trim_end_matches(" (hidden)")));
        if self.text.is_empty() {
            self.text.push_str(first(&line, self.left));
            self.text.push_str(&format!("\n[The rest of {which} {n} is too long to show. Look in it with find. Go on with {with}from {}.]", n + 1));
        } else {
            self.text.push_str(&format!("[Continue at {which} {n} with {with}from {n}.]"))
        }
        self.cut = true;
        false
    }
}
