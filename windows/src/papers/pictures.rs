//! Pictures, and PDF pages that are only pictures. Windows reads the letters itself; no picture leaves the PC for that.
use super::*;
#[cfg(windows)]
use crate::win::letters::{jpeg, open, Paper, Reader};

/// Known by its first bytes, whatever it is called.
pub fn is(b: &[u8]) -> bool {
    let at = |from: usize, l: &[&[u8]]| l.iter().any(|x| b.get(from..).is_some_and(|b| b.starts_with(x)));
    at(0, &[b"\x89PNG\r\n", b"\xff\xd8\xff", b"GIF8", b"II*\0", b"MM\0*"]) || at(0, &[b"RIFF"]) && at(8, &[b"WEBP"]) || at(4, &[b"ftyp"]) && at(8, &[b"heic", b"heix", b"mif1", b"msf1", b"avif"])
}
/// Two letters for each byte: short enough, and it needs no reader of its own.
fn hex(b: &[u8]) -> String {
    b.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| char::from_digit(n as u32, 16).unwrap_or('0')).collect()
}
pub fn back(s: &str) -> Option<Vec<u8>> {
    let d = |b: &u8| (*b as char).to_digit(16);
    s.as_bytes().chunks(2).map(|c| Some((d(&c[0])? << 4 | d(c.get(1)?)?) as u8)).collect::<Option<Vec<u8>>>().filter(|b| !b.is_empty())
}
/// The words, with the picture behind them.
pub fn with(t: String, b: &[u8]) -> Res<String> {
    Ok(match small(b) {
        Ok(p) if p.len() < 1_500_000 => format!("{t}\0{}", hex(&p)),
        _ => t,
    })
}
pub(super) fn read(b: &[u8], mut out: Output) -> Res<String> {
    let (w, h, words) = letters(b)?;
    let head = format!("A picture, {w} by {h}.");
    let words = match words {
        Ok(t) => t,
        Err(e) if out.find.is_empty() => return Ok(format!("{head} {e}")),
        Err(e) => return Err(e),
    };
    out.lines(&words);
    match (out.text.is_empty(), words.trim().is_empty()) {
        (_, true) if out.find.is_empty() => Ok(format!("{head} There are no words in it.")),
        (true, _) => Err("I couldn't find those words in the picture.".into()),
        _ => Ok(format!("{head} Words in it, as Windows reads them:\n{}", out.text)),
    }
}
type Words = Res<(u32, u32, Res<String>)>;
#[cfg(windows)]
fn letters(b: &[u8]) -> Words {
    // Looked at first, so that a damaged file is called damaged.
    let (_, w, h) = open(b, |w, h| 16.0 / w.max(h) as f64)?;
    Ok((w, h, Reader::new().and_then(|r| r.file(b)).map(|l| l.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n"))))
}
#[cfg(windows)]
fn small(b: &[u8]) -> Res<Vec<u8>> {
    jpeg(&open(b, |w, h| (1400.0 / w.max(h) as f64).min(1.0))?.0)
}
#[cfg(not(windows))]
fn letters(_: &[u8]) -> Words {
    Err("Pictures can only be read on Windows.".into())
}
#[cfg(not(windows))]
fn small(_: &[u8]) -> Res<Vec<u8>> {
    Err(String::new())
}

pub(super) enum Page {
    Words(String),
    /// This PC can't, and why.
    No(String),
    /// The time is up: the next call goes on from here.
    Later,
}
/// Reads the pages of a PDF that have no letters of their own. Made when the first such page comes.
pub(super) struct Eyes<'a> {
    b: &'a [u8],
    until: Instant,
    #[cfg(windows)]
    with: Option<Res<(Paper, Reader)>>,
}
#[cfg(windows)]
impl<'a> Eyes<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Eyes { b, until: Instant::now() + Duration::from_secs(11), with: None }
    }
    fn on(&mut self) -> Res<&(Paper, Reader)> {
        let b = self.b;
        self.with.get_or_insert_with(|| Ok((Paper::new(b)?, Reader::new()?))).as_ref().map_err(|e| e.clone())
    }
    pub fn page(&mut self, n: usize) -> Page {
        if Instant::now() > self.until {
            return Page::Later;
        }
        match self.on().and_then(|(p, r)| p.words(r, n)) {
            Ok(t) => Page::Words(t),
            Err(e) => Page::No(e),
        }
    }
    pub fn count(&mut self) -> Res<usize> {
        self.on().map(|(p, _)| p.count())
    }
}
/// For the tests on another computer: page 1 has words, page 2 can't be read, then the time is up.
#[cfg(not(windows))]
impl<'a> Eyes<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Eyes { b, until: Instant::now() }
    }
    pub fn page(&mut self, n: usize) -> Page {
        let _ = self.until;
        match n {
            0 if self.b.windows(9).any(|w| w == b"/TestScan") => Page::Words("Scanned words of a test page".into()),
            3.. => Page::Later,
            _ => Page::No("Scanned pages can only be read on Windows.".into()),
        }
    }
    pub fn count(&mut self) -> Res<usize> {
        Err(String::new())
    }
}
#[test]
fn a_picture_goes_there_and_back() {
    let b: Vec<u8> = (0..=255).collect();
    assert_eq!(back(&hex(&b)), Some(b));
    assert!(back("").is_none() && back("0").is_none() && back("zz").is_none());
    assert!(is(b"\x89PNG\r\n\x1a\n") && is(b"RIFF1234WEBPVP8 ") && is(b"\0\0\0\x18ftypheic") && !is(b"RIFF1234WAVE") && !is(b"BMW is a car") && !is(b""));
}

/// A page is printed by Windows, taken as a photo, laid on its side and put into a PDF as a scan. Each time its words come back.
#[cfg(windows)]
#[test]
fn photos_and_scans() {
    let file = |objects: Vec<Vec<u8>>| {
        let (mut b, mut at) = (b"%PDF-1.7\n".to_vec(), vec![]);
        for (n, o) in objects.iter().enumerate() {
            at.push(b.len());
            b.extend(format!("{} 0 obj ", n + 1).bytes().chain(o.iter().copied()).chain(*b" endobj\n"));
        }
        let start = b.len();
        b.extend(format!("xref\n0 {}\n0000000000 65535 f \n{}trailer << /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF", at.len() + 1, at.iter().map(|a| format!("{a:010} 00000 n \n")).collect::<String>(), at.len() + 1).bytes());
        b
    };
    let flow = |head: String, b: &[u8]| [format!("<< {head} /Length {} >> stream\n", b.len()).as_bytes(), b, b"\nendstream"].concat();
    let text = b"BT /F1 20 Tf 72 700 Td (Invoice 4711) Tj 0 -40 Td (Total due 249.50 euros) Tj 0 -40 Td (Please pay before Monday) Tj ET";
    let page = |inside: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] {inside} >>").into_bytes();
    let printed = file(vec![b"<< /Type /Catalog /Pages 2 0 R >>".into(), b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(), page("/Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >>"), flow(String::new(), text), b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()]);
    let raw = Paper::new(&printed).unwrap().picture(0).unwrap();
    let photo = jpeg(&raw).unwrap();
    let ask = |k: Kind, b: &[u8], from: usize, find: Option<&str>| inner(k, b, &Part { from, find: find.map(String::from), sheet: None, room: 4000 });
    let t = Instant::now();
    let r = ask(Kind::Picture, &photo, 1, None).unwrap();
    eprintln!("A photo of {} by {} took {:?}: {r}", raw.w, raw.h, t.elapsed());
    for w in ["Invoice 4711", "249.50", "before Monday"] {
        assert!(r.contains(w), "{w} in {r}");
    }
    let r = ask(Kind::Picture, &photo, 1, Some("total DUE")).unwrap();
    assert!(r.contains("249.50") && !r.contains("Monday"), "{r}");
    assert!(ask(Kind::Picture, &photo, 1, Some("elephant")).is_err() && ask(Kind::Picture, b"\xff\xd8\xff broken", 1, None).is_err());
    let shown = with("words".into(), &photo).unwrap();
    assert!(shown.split_once('\0').and_then(|(_, p)| back(p)).is_some_and(|p| p.starts_with(b"\xff\xd8")));
    // A phone held upright saves the picture lying down, and a note that it has to be turned.
    let mut px = vec![];
    for x in (0..raw.w).rev() {
        for y in 0..raw.h {
            let k = ((y * raw.w + x) * 4) as usize;
            px.extend(&raw.px[k..k + 4]);
        }
    }
    let lying = jpeg(&crate::win::letters::Raw { w: raw.h, h: raw.w, px }).unwrap();
    let mut turned = lying[..2].to_vec();
    turned.extend(b"\xff\xe1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
    turned.extend(&lying[2..]);
    let r = ask(Kind::Picture, &turned, 1, None).unwrap();
    assert!(r.contains("Invoice 4711") && r.contains(&format!("{} by {}", raw.w, raw.h)), "{r}");
    // A scan between two pages with letters, one of them empty.
    let scan = page("/Contents 5 0 R /Resources << /XObject << /P 6 0 R >> >>");
    let mixed = file(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".into(), b"<< /Type /Pages /Kids [3 0 R 4 0 R 7 0 R] /Count 3 >>".into(), page("/Contents 8 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >>"), scan,
        flow(String::new(), b"q 595 0 0 842 0 0 cm /P Do Q"), flow(format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode", raw.w, raw.h), &photo), page(""),
        flow(String::new(), b"BT /F1 20 Tf 72 700 Td (The first page has letters of its own) Tj ET"),
    ]);
    let t = Instant::now();
    let r = ask(Kind::Pdf, &mixed, 1, None).unwrap();
    eprintln!("A scan took {:?}", t.elapsed());
    assert!(r.contains("letters of its own") && r.contains("[Page 2 of 3]") && r.contains("Total due 249.50") && !r.contains("Go on with"), "{r}");
    let r = ask(Kind::Pdf, &mixed, 1, Some("invoice")).unwrap();
    assert!(r.contains("4711") && !r.contains("own"), "{r}");
}
