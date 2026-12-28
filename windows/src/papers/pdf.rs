use super::{pictures::{Eyes, Page}, *};
use std::collections::{HashMap, HashSet};
mod font;
use font::Font;

enum V {
    Word(String),
    Name(String),
    Ref(usize),
    Str(Vec<u8>),
    Array(Vec<V>),
    Dict(HashMap<String, V>),
    Nil,
}
use V::*;
impl V {
    fn get(&self, key: &str) -> &V {
        if let Dict(d) = self {
            d.get(key).unwrap_or(&Nil)
        } else {
            &Nil
        }
    }
    fn name(&self) -> &str {
        match self {
            Name(s) | Word(s) => s,
            _ => "",
        }
    }
    fn int(&self) -> Option<usize> {
        self.name().parse().ok()
    }
    fn num(&self) -> f64 {
        self.name().parse().unwrap_or(0.)
    }
    fn list(&self) -> &[V] {
        match self {
            Array(a) => a,
            Nil => &[],
            _ => std::slice::from_ref(self),
        }
    }
}
fn split(c: u8) -> bool {
    c <= 32 || b"<>[]()/%".contains(&c)
}
fn hex(c: u8) -> Res<u8> {
    (c as char).to_digit(16).map(|x| x as u8).ok_or_else(|| BAD.into())
}

#[derive(Clone, Copy)]
struct Lex<'a>(&'a [u8]);
impl<'a> Lex<'a> {
    fn byte(&mut self) -> Res<u8> {
        let (&x, b) = self.0.split_first().ok_or(BAD)?;
        self.0 = b;
        Ok(x)
    }
    fn eat(&mut self, s: &[u8]) -> bool {
        if let Some(t) = self.0.strip_prefix(s) {
            self.0 = t;
            true
        } else {
            false
        }
    }
    fn more(&mut self) -> bool {
        loop {
            while self.0.first().is_some_and(|&c| c <= 32) {
                self.0 = &self.0[1..]
            }
            if !self.eat(b"%") {
                return !self.0.is_empty();
            }
            while self.0.first().is_some_and(|c| !b"\r\n".contains(c)) {
                self.0 = &self.0[1..]
            }
        }
    }
    fn word(&mut self) -> &'a [u8] {
        self.more();
        let n = self.0.iter().position(|&x| split(x)).unwrap_or(self.0.len());
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn number(&mut self) -> Option<usize> {
        std::str::from_utf8(self.word()).ok()?.parse().ok()
    }
    fn value(&mut self, depth: u8) -> Res<V> {
        if depth >= 48 {
            return Err(BIG.into());
        }
        self.more();
        if self.eat(b"<<") {
            let mut d = HashMap::new();
            while self.more() && !self.eat(b">>") {
                let Name(k) = self.value(depth + 1)? else { return Err(BAD.into()) };
                d.insert(k, self.value(depth + 1)?);
            }
            return Ok(Dict(d));
        }
        if self.eat(b"[") {
            let mut a = vec![];
            loop {
                self.more();
                if self.eat(b"]") {
                    break;
                }
                a.push(self.value(depth + 1)?);
                if a.len() > 500000 {
                    return Err(BIG.into());
                }
            }
            return Ok(Array(a));
        }
        if self.eat(b"<") {
            let mut s = vec![];
            let mut high = true;
            loop {
                let c = self.byte()?;
                if c == b'>' {
                    break;
                }
                if c <= 32 {
                    continue;
                }
                if high {
                    s.push(hex(c)? << 4)
                } else {
                    *s.last_mut().ok_or(BAD)? |= hex(c)?
                }
                high = !high
            }
            return Ok(Str(s));
        }
        if self.eat(b"(") {
            let mut s = vec![];
            let mut level = 1;
            while level > 0 {
                let mut c = self.byte()?;
                match c {
                    b'(' => level += 1,
                    b')' => {
                        level -= 1;
                        if level == 0 {
                            break;
                        }
                    }
                    b'\\' => {
                        c = match self.byte()? {
                            b'n' => 10,
                            b'r' => 13,
                            b't' => 9,
                            b'b' => 8,
                            b'f' => 12,
                            b'\r' => {
                                self.eat(b"\n");
                                continue;
                            }
                            b'\n' => continue,
                            d @ b'0'..=b'7' => {
                                let mut n = d - 48;
                                for _ in 0..2 {
                                    if matches!(self.0.first(), Some(b'0'..=b'7')) {
                                        n = (n << 3) | (self.byte()? - 48)
                                    } else {
                                        break;
                                    }
                                }
                                n
                            }
                            x => x,
                        }
                    }
                    _ => (),
                }
                s.push(c)
            }
            return Ok(Str(s));
        }
        if self.eat(b"/") {
            let mut name = vec![];
            while self.0.first().is_some_and(|&c| !split(c)) {
                if self.eat(b"#") {
                    name.push(hex(self.byte()?)? * 16 + hex(self.byte()?)?)
                } else {
                    name.push(self.byte()?)
                }
            }
            return Ok(Name(String::from_utf8_lossy(&name).into_owned()));
        }
        let w = self.word();
        if w.is_empty() {
            return Err(BAD.into());
        }
        let s = String::from_utf8_lossy(w);
        if let Ok(id) = s.parse::<usize>() {
            let mut next = *self;
            if next.number().is_some() && next.word() == b"R" {
                *self = next;
                return Ok(Ref(id));
            }
        }
        Ok(Word(s.into_owned()))
    }
}

fn ascii85(b: &[u8]) -> Res<Vec<u8>> {
    let mut out = vec![];
    let (mut n, mut v) = (0, 0u64);
    for &c in b {
        match c {
            b'~' => break,
            0..=32 => continue,
            b'z' if n == 0 => out.extend([0; 4]),
            b'!'..=b'u' => {
                v = v * 85 + (c - 33) as u64;
                n += 1;
                if n == 5 {
                    out.extend((v as u32).to_be_bytes());
                    v = 0;
                    n = 0
                }
            }
            _ => return Err(BAD.into()),
        }
        if out.len() > 32 << 20 {
            return Err(BIG.into());
        }
    }
    if n > 1 {
        for _ in n..5 {
            v = v * 85 + 84
        }
        out.extend(&(v as u32).to_be_bytes()[..n - 1])
    }
    Ok(out)
}
pub(super) fn lzw(b: &[u8], early: bool) -> Res<Vec<u8>> {
    let mut out: Vec<u8> = vec![];
    // Every entry is a piece of what is already written: where, and how long.
    let mut table: Vec<(usize, usize)> = vec![];
    let (mut bits, mut have, mut wide) = (0u32, 0, 9);
    let mut last: Option<(usize, usize)> = None;
    for &c in b {
        bits = (bits << 8) | c as u32;
        have += 8;
        if have < wide {
            continue;
        }
        have -= wide;
        let k = (bits >> have) as usize & ((1 << wide) - 1);
        bits &= (1 << have) - 1;
        if k == 256 {
            table.clear();
            (wide, last) = (9, None);
            continue;
        }
        if k == 257 {
            break;
        }
        let at = out.len();
        if let Some((from, len)) = last {
            // The new entry is the last piece and the letter after it, which is what comes now.
            if table.len() < 4096 - 258 {
                table.push((from, len + 1))
            }
        }
        if k < 256 {
            out.push(k as u8)
        } else {
            let Some(&(from, len)) = table.get(k - 258) else { break };
            for i in from..from + len {
                let c = out[i];
                out.push(c)
            }
        }
        if out.len() > 32 << 20 {
            return Err(BIG.into());
        }
        last = Some((at, out.len() - at));
        wide = match table.len() + 258 + early as usize + 1 {
            0..=512 => 9,
            513..=1024 => 10,
            1025..=2048 => 11,
            _ => 12,
        };
    }
    Ok(out)
}
fn unpack(v: &V, b: &[u8]) -> Res<Vec<u8>> {
    if b.len() > 32 << 20 {
        return Err(BIG.into());
    }
    let mut data = b.to_vec();
    for f in v.get("Filter").list() {
        data = match f.name() {
            "FlateDecode" | "Fl" => {
                let mut buf = vec![];
                let end = flate2::read::ZlibDecoder::new(&data[..]).take((32 << 20) + 1).read_to_end(&mut buf);
                // What came before the damage still counts.
                if end.is_err() && buf.is_empty() {
                    return Err(BAD.into());
                }
                if buf.len() > 32 << 20 {
                    return Err(BIG.into());
                }
                buf
            }
            "ASCII85Decode" | "A85" => ascii85(&data)?,
            "LZWDecode" | "LZW" => lzw(&data, v.get("DecodeParms").list().first().and_then(|p| p.get("EarlyChange").int()) != Some(0))?,
            "ASCIIHexDecode" | "AHx" => {
                let mut b = b"<".to_vec();
                b.extend(data);
                b.push(b'>');
                let Str(s) = Lex(&b).value(0)? else { return Err(BAD.into()) };
                s
            }
            _ => return Err("I can't read the way this PDF was compressed.".into()),
        }
    }
    Ok(data)
}

#[derive(Default)]
struct Doc<'a> {
    objects: HashMap<usize, V>,
    streams: HashMap<usize, &'a [u8]>,
    root: Option<usize>,
}
impl<'a> Doc<'a> {
    fn resolve<'b>(&'b self, mut v: &'b V) -> Res<&'b V> {
        for _ in 0..32 {
            if let Ref(id) = v {
                // Something that isn't there counts as nothing; that is the rule for PDFs.
                v = self.objects.get(id).unwrap_or(&Nil)
            } else {
                return Ok(v);
            }
        }
        Err(BAD.into())
    }
    fn stream(&self, r: &V) -> Res<Vec<u8>> {
        let Ref(id) = r else { return Err(BAD.into()) };
        unpack(self.resolve(r)?, self.streams.get(id).ok_or(BAD)?)
    }
    // Walk objects directly. This also works when the cross-reference table is a stream.
    fn load(b: &'a [u8]) -> Res<Self> {
        let mut doc = Doc::default();
        let mut l = Lex(b);
        while l.more() {
            let w = l.word();
            if w.is_empty() {
                l.byte()?;
                continue;
            }
            if w == b"trailer" {
                let Ok(d) = l.value(0) else { continue };
                if !matches!(d.get("Encrypt"), Nil) {
                    return Err(LOCK.into());
                }
                if let Ref(id) = d.get("Root") {
                    doc.root = Some(*id)
                }
                continue;
            }
            let Some(id) = std::str::from_utf8(w).ok().and_then(|s| s.parse::<usize>().ok()) else { continue };
            let mut next = l;
            if next.number().is_none() || next.word() != b"obj" {
                continue;
            }
            l = next;
            // One broken thing doesn't cost the rest.
            let Ok(obj) = l.value(0) else { continue };
            if obj.get("Type").name() == "XRef" {
                if !matches!(obj.get("Encrypt"), Nil) {
                    return Err(LOCK.into());
                }
                if let Ref(i) = obj.get("Root") {
                    doc.root = Some(*i)
                }
            }
            l.more();
            if l.eat(b"stream") {
                while l.eat(b" ") {}
                l.eat(b"\r");
                l.eat(b"\n");
                let told = obj.get("Length").int().filter(|&n| {
                    l.0.get(n..).is_some_and(|b| {
                        let mut t = Lex(b);
                        t.more() && t.eat(b"endstream")
                    })
                });
                let Some(len) = told.or_else(|| l.0.windows(9).position(|s| s == b"endstream")) else { continue };
                let data = &l.0[..len];
                l.0 = &l.0[len..];
                l.more();
                l.eat(b"endstream");
                if obj.get("Type").name() == "ObjStm" {
                    let Ok(bytes) = unpack(&obj, data) else { continue };
                    let start = obj.get("First").int().ok_or(BAD)?;
                    let mut index = Lex(bytes.get(..start).ok_or(BAD)?);
                    let body = bytes.get(start..).ok_or(BAD)?;
                    let count = obj.get("N").int().ok_or(BAD)?;
                    if count > 100000 {
                        return Err(BIG.into());
                    }
                    for _ in 0..count {
                        let key = index.number().ok_or(BAD)?;
                        let at = index.number().ok_or(BAD)?;
                        if let Some(Ok(v)) = body.get(at..).map(|b| Lex(b).value(0)) {
                            doc.objects.insert(key, v);
                        }
                    }
                } else {
                    doc.streams.insert(id, data);
                }
            }
            doc.objects.insert(id, obj);
            if doc.objects.len() > 200000 {
                return Err(BIG.into());
            }
        }
        Ok(doc)
    }
    fn order(&self) -> Res<Vec<(&V, &V)>> {
        let root =
            self.root.and_then(|id| self.objects.get(&id)).or_else(|| self.objects.values().find(|v| v.get("Type").name() == "Catalog"));
        let mut pages = vec![];
        if let Some(r) = root {
            let mut stack = vec![(r.get("Pages"), &Nil)];
            let mut seen = HashSet::new();
            while let Some((node, res)) = stack.pop() {
                if let Ref(id) = node {
                    if !seen.insert(id) {
                        return Err(BAD.into());
                    }
                }
                let page = self.resolve(node)?;
                let resources = match page.get("Resources") {
                    Nil => res,
                    x => self.resolve(x)?,
                };
                if page.get("Type").name() == "Page" {
                    pages.push((page, resources))
                } else {
                    for child in self.resolve(page.get("Kids"))?.list().iter().rev() {
                        stack.push((child, resources))
                    }
                }
            }
        } else {
            let mut ids: Vec<_> = self.objects.keys().collect();
            ids.sort();
            for id in ids {
                let page = &self.objects[id];
                if page.get("Type").name() == "Page" {
                    pages.push((page, self.resolve(page.get("Resources"))?))
                }
            }
        }
        if pages.is_empty() {
            return Err(BAD.into());
        }
        Ok(pages)
    }
}

#[derive(Default)]
struct Text {
    font: String,
    size: f64,
    lead: f64,
    letter: f64,
    word: f64,
    wide: f64,
    /// Where the line began, and how far along it he is.
    line: M,
    along: f64,
    /// Where the last letter ended, on the page.
    end: Option<(f64, f64, f64)>,
}
type M = [f64; 6];
const ONE: M = [1., 0., 0., 1., 0., 0.];
fn times(a: &M, b: &M) -> M {
    [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]]
}
impl Text {
    fn down(&mut self, x: f64, y: f64) {
        self.line = times(&[1., 0., 0., 1., x, y], &self.line);
        self.along = 0.
    }
    /// Before letters: a new line or a gap, if they stand apart from the last ones.
    fn place(&mut self, page: &M, output: &mut String) {
        let m = times(&self.line, page);
        let at = (m[4] + self.along * m[0], m[5] + self.along * m[1]);
        let long = m[0].hypot(m[1]).max(1e-9);
        if let (Some(end), false) = (self.end, output.ends_with('\n') || output.is_empty()) {
            // Small capitals stand lower down than the big one before them.
            let em = (self.size.abs() * long).max(end.2);
            let (dx, dy) = (at.0 - end.0, at.1 - end.1);
            // Along the line and across it, so that a turned page works too.
            let (on, off) = ((dx * m[0] + dy * m[1]) / long, (dy * m[0] - dx * m[1]) / long);
            if off.abs() > em * 0.4 || on < -em * 2. {
                output.push('\n')
            } else if on > em * 0.16 && !output.ends_with(char::is_whitespace) {
                output.push(' ')
            }
        }
    }
    fn done(&mut self, page: &M) {
        let m = times(&self.line, page);
        self.end = Some((m[4] + self.along * m[0], m[5] + self.along * m[1], self.size.abs() * m[0].hypot(m[1])))
    }
}

impl Doc<'_> {
    fn content(&self, bytes: &[u8], res: &V, output: &mut String, depth: usize, budget: &mut usize, start: M) -> Res<()> {
        if depth > 12 {
            return Err(BAD.into());
        }
        *budget = budget.checked_sub(bytes.len() + 1).ok_or(BIG)?;
        let fonts = self.resolve(res.get("Font"))?;
        let mut cache = HashMap::new();
        let mut state = Text { line: ONE, wide: 1., ..Default::default() };
        let mut page = start;
        let mut kept: Vec<M> = vec![];
        let mut l = Lex(bytes);
        let mut args = vec![];
        while l.more() {
            let mut next = l;
            let Ok(v) = next.value(0) else {
                l.byte()?;
                continue;
            };
            l = next;
            let Word(ref op) = v else {
                if args.len() > 4096 {
                    return Err(BIG.into());
                }
                args.push(v);
                continue;
            };
            if op.parse::<f64>().is_ok() {
                if args.len() > 4096 {
                    return Err(BIG.into());
                }
                args.push(v);
                continue;
            }
            let a = |i: usize| args.get(args.len().wrapping_sub(i)).unwrap_or(&Nil);
            match op.as_str() {
                "Tf" => {
                    state.font = a(2).name().into();
                    state.size = a(1).num()
                }
                "q" if kept.len() < 256 => kept.push(page),
                "Q" => page = kept.pop().unwrap_or(page),
                "cm" => page = times(&[6, 5, 4, 3, 2, 1].map(|i| a(i).num()), &page),
                "BT" => (state.line, state.along) = (ONE, 0.),
                "Tm" => (state.line, state.along) = ([6, 5, 4, 3, 2, 1].map(|i| a(i).num()), 0.),
                "Td" => state.down(a(2).num(), a(1).num()),
                "TD" => {
                    state.lead = -a(1).num();
                    state.down(a(2).num(), a(1).num())
                }
                "TL" => state.lead = a(1).num(),
                "Tc" => state.letter = a(1).num(),
                "Tw" => state.word = a(1).num(),
                "Tz" => state.wide = a(1).num() / 100.,
                "T*" => state.down(0., -state.lead),
                "Tj" | "TJ" | "'" | "\"" => {
                    if op == "\"" {
                        (state.word, state.letter) = (a(3).num(), a(2).num())
                    }
                    if op == "'" || op == "\"" {
                        state.down(0., -state.lead)
                    }
                    if !cache.contains_key(&state.font) {
                        cache.insert(state.font.clone(), Font::load(self, fonts.get(&state.font)).unwrap_or_default());
                    }
                    let font = cache.get(&state.font).ok_or(BAD)?;
                    for item in a(1).list() {
                        if let Str(s) = item {
                            state.place(&page, output);
                            let (width, n, blanks) = font.show(s, output)?;
                            state.along += (width * state.size + n as f64 * state.letter + blanks as f64 * state.word) * state.wide;
                            state.done(&page)
                        } else {
                            state.along -= item.num() / 1000. * state.size * state.wide
                        }
                    }
                }
                "Do" => {
                    let x = self.resolve(res.get("XObject"))?.get(a(1).name());
                    let obj = self.resolve(x)?;
                    if obj.get("Subtype").name() == "Form" {
                        let r = match obj.get("Resources") {
                            Nil => res,
                            v => self.resolve(v)?,
                        };
                        let m = self.resolve(obj.get("Matrix"))?.list();
                        let m = if m.len() == 6 { std::array::from_fn(|i| m[i].num()) } else { ONE };
                        // The same form can draw itself; the depth ends that.
                        if let Ok(b) = self.stream(x) {
                            self.content(&b, r, output, depth + 1, budget, times(&m, &page))?
                        }
                    }
                }
                "BI" => {
                    let Some(pos) = l.0.windows(4).position(|s| s[0] <= 32 && &s[1..3] == b"EI" && s[3] <= 32) else { break };
                    l.0 = &l.0[pos + 4..]
                }
                _ => (),
            }
            args.clear();
            if output.len() > 4 << 20 {
                return Err(BIG.into());
            }
        }
        Ok(())
    }
}
pub(super) fn pages(b: &[u8], out: &mut Output) -> Res<()> {
    let mut eyes = Eyes::new(b);
    match own(b, out, &mut eyes) {
        // What I can't take apart Windows may still be able to show, and then it can be read like a scan.
        Err(e) if e != BIG && !out.seen && !out.cut => scan(out, &mut eyes).unwrap_or(false).then_some(()).ok_or(e),
        r => r,
    }
}
fn scan(out: &mut Output, eyes: &mut Eyes) -> Res<bool> {
    let n = eyes.count()?;
    for i in out.p.from.max(1) - 1..n {
        match eyes.page(i) {
            Page::Words(t) => {
                if !out.add("Page", i + 1, n, "", &t) {
                    break;
                }
            }
            Page::Later => {
                out.later(i + 1);
                break;
            }
            Page::No(e) => return Err(e),
        }
    }
    Ok(out.seen)
}
fn own(b: &[u8], out: &mut Output, eyes: &mut Eyes) -> Res<()> {
    let doc = Doc::load(b)?;
    let pages = doc.order()?;
    let mut blind = None;
    let mut budget = 96 << 20;
    let (mut lost, mut letters, mut strange) = (false, 0, 0);
    for (i, (page, res)) in pages.iter().enumerate() {
        if i + 1 < out.p.from {
            continue;
        }
        let mut buf = vec![];
        let contents = page.get("Contents");
        let streams = match doc.resolve(contents)? {
            Array(a) => &a[..],
            Nil => &[],
            _ => std::slice::from_ref(contents),
        };
        for r in streams {
            let Ok(data) = doc.stream(r) else {
                lost = true;
                continue;
            };
            if buf.len() + data.len() > 32 << 20 {
                return Err(BIG.into());
            }
            buf.extend(data);
            buf.push(b'\n')
        }
        let mut text = String::new();
        // A page that breaks off still has what came before it.
        if let Err(e) = doc.content(&buf, res, &mut text, 0, &mut budget, ONE) {
            if e == BIG {
                return Err(e);
            }
            lost = true
        }
        let mut good = text.chars().filter(|c| c.is_alphanumeric()).count();
        let mut bad = text.chars().filter(|&c| c == '�').count();
        // Hardly a letter, but something is drawn: a scan, or letters that are only shapes. An empty page stays empty.
        if (good < 20 || bad > good) && !out.cut && blind.is_none() && (bad > good || buf.len() > 3000 || buf.windows(3).any(|w| w == b" Do")) {
            match eyes.page(i) {
                Page::Words(t) if t.chars().filter(|c| c.is_alphanumeric()).count() > good => {
                    (good, bad) = (t.len(), 0);
                    text = t
                }
                Page::Words(_) => {}
                Page::Later => {
                    out.later(i + 1);
                    break;
                }
                Page::No(e) => blind = Some(e),
            }
        }
        letters += good;
        strange += bad;
        for (a, b) in [("ﬁ", "fi"), ("ﬂ", "fl"), ("ﬀ", "ff"), ("ﬃ", "ffi"), ("ﬄ", "ffl"), ("\u{ad}", "")] {
            if text.contains(a) {
                text = text.replace(a, b)
            }
        }
        let clean = text.lines().map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
        if !out.add("Page", i + 1, pages.len(), "", &clean) && out.seen {
            break;
        }
    }
    if let (Some(e), false) = (&blind, out.seen) {
        return Err(format!("This PDF is only pictures of pages. {e}"));
    }
    if strange > letters {
        return Err("This PDF has no text in it that can be read, only the shapes of its letters.".into());
    }
    if lost && !out.seen {
        return Err("I can't read the way this PDF was compressed.".into());
    }
    if out.p.from > pages.len() {
        return Err(format!("That PDF has only {} page{}.", pages.len(), if pages.len() == 1 { "" } else { "s" }));
    }
    Ok(())
}
