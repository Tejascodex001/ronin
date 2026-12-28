use super::*;
use std::collections::HashMap;
use xmlparser::{ElementEnd, Reference, Stream, Token, Tokenizer};

type Map = HashMap<String, String>;
type Zip<'a> = HashMap<&'a str, (&'a [u8], usize, u32, u16)>;
fn unzip(b: &[u8]) -> Res<Zip<'_>> {
    let word = |i| -> Res<usize> { Ok(u16::from_le_bytes(b.get(i..i + 2).ok_or(BAD)?.try_into().map_err(|_| BAD)?) as usize) };
    let long = |i| -> Res<usize> { Ok(word(i)? + 65536 * word(i + 2)?) };
    let end = b.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or(BAD)?;
    let mut i = long(end + 16)?;
    let mut files = Zip::new();
    let mut total = 0;
    for _ in 0..word(end + 10)? {
        if long(i)? != 0x02014b50 {
            return Err(BAD.into());
        }
        let at = long(i + 42)?;
        if long(at)? != 0x04034b50 {
            return Err(BAD.into());
        }
        if (word(i + 8)? | word(at + 6)?) & 1 != 0 {
            return Err(LOCK.into());
        }
        let len = word(i + 28)?;
        let name = std::str::from_utf8(b.get(i + 46..i + 46 + len).ok_or(BAD)?).map_err(|_| BAD)?;
        if !crate::fetch::safe(name) || word(at + 26)? != len || b.get(at + 30..at + 30 + len) != Some(name.as_bytes()) {
            return Err(BAD.into());
        }
        let start = at + 30 + len + word(at + 28)?;
        let size = long(i + 24)?;
        if name.ends_with(".xml") || name.ends_with(".rels") {
            total += size;
            if size > 32 << 20 || total > 96 << 20 || files.len() >= 20000 {
                return Err(BIG.into());
            }
            let data = b.get(start..start + long(i + 20)?).ok_or(BAD)?;
            if files.insert(name, (data, size, long(i + 16)? as u32, word(i + 10)? as u16)).is_some() {
                return Err(BAD.into());
            }
        }
        i += 46 + len + word(i + 30)? + word(i + 32)?;
    }
    Ok(files)
}

fn decode(mut s: &str) -> Res<String> {
    let mut t = String::new();
    while let Some(i) = s.find('&') {
        t.push_str(&s[..i]);
        let mut stream = Stream::from(&s[i..]);
        if let Ok(Reference::Char(c)) = stream.consume_reference() {
            t.push(c)
        } else {
            return Err(BAD.into());
        }
        s = &s[i + stream.pos()..];
    }
    t.push_str(s);
    Ok(t)
}
enum Event<'a> {
    Start(&'a str, &'a Map),
    End(&'a str),
    Text(&'a str, &'a str),
}
use Event::*;
fn attr<'a>(a: &'a Map, key: &str) -> &'a str {
    a.get(key).map_or("", String::as_str)
}
fn walk(z: &Zip, file: &str, mut visit: impl FnMut(Event) -> Res<bool>) -> Res<()> {
    let &(data, size, crc, method) = z.get(file).ok_or(BAD)?;
    let mut buf = Vec::new();
    let bytes = match method {
        0 => data,
        8 => {
            flate2::read::DeflateDecoder::new(data).take(size as u64 + 1).read_to_end(&mut buf).map_err(|_| BAD)?;
            &buf[..]
        }
        _ => return Err(BAD.into()),
    };
    if bytes.len() != size || crc32fast::hash(bytes) != crc {
        return Err(BAD.into());
    }
    let xml = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    let mut stack = Vec::new();
    let mut attrs = Map::new();
    for token in Tokenizer::from(xml) {
        match token.map_err(|_| BAD)? {
            Token::ElementStart { prefix, local, .. } => {
                if stack.len() >= 96 {
                    return Err(BIG.into());
                }
                attrs.clear();
                stack.push((prefix.as_str(), local.as_str()));
            }
            Token::Attribute { prefix, local, value, .. } => {
                if attrs.len() >= 256 {
                    return Err(BIG.into());
                }
                let key = if local.as_str() == "id" && !prefix.is_empty() { "r:id" } else { local.as_str() };
                attrs.insert(key.into(), decode(value.as_str())?);
            }
            Token::ElementEnd { end, .. } => {
                let &(p, n) = stack.last().ok_or(BAD)?;
                if let ElementEnd::Close(ns, name) = end {
                    if (ns.as_str(), name.as_str()) != (p, n) {
                        return Err(BAD.into());
                    }
                } else if !visit(Start(n, &attrs))? {
                    return Ok(());
                }
                if end != ElementEnd::Open {
                    stack.pop();
                    if !visit(End(n))? {
                        return Ok(());
                    }
                }
            }
            Token::Text { text } => {
                if let Some(&(_, n)) = stack.last() {
                    if !visit(Text(n, &decode(text.as_str())?))? {
                        break;
                    }
                }
            }
            Token::Cdata { text, .. } => {
                if let Some(&(_, n)) = stack.last() {
                    if !visit(Text(n, text.as_str()))? {
                        break;
                    }
                }
            }
            // Older files name a document type. What it declares is never used, so nothing can grow out of it.
            _ => (),
        }
    }
    if !stack.is_empty() {
        return Err(BAD.into());
    }
    Ok(())
}

pub(super) fn read(k: Kind, b: &[u8], out: &mut Output) -> Res<()> {
    let z = unzip(b)?;
    match k {
        Kind::Word => {
            let mut s = words(&z, "word/document.xml")?;
            if z.contains_key("word/footnotes.xml") {
                s.push_str(&words(&z, "word/footnotes.xml")?)
            }
            out.lines(&s);
            Ok(())
        }
        Kind::Slides => slides(&z, out),
        Kind::Excel => excel(&z, out),
        Kind::OpenDocument => open(&z, out),
        _ => Err(BAD.into()),
    }
}
fn words(z: &Zip, file: &str) -> Res<String> {
    let mut s = String::new();
    let mut skip = 0;
    let mut cell = false;
    let mut bullet = false;
    walk(z, file, |e| {
        if skip > 0 {
            match e {
                Start(..) => skip += 1,
                End(_) => skip -= 1,
                _ => (),
            }
            return Ok(true);
        }
        match e {
            // A text box is in there twice, the second time for old programs.
            Start("del" | "moveFrom" | "pPrChange" | "rPrChange" | "Fallback", _) => skip = 1,
            Start("footnote", a) if !attr(a, "type").is_empty() && attr(a, "type") != "normal" => skip = 1,
            Start("footnote" | "footnoteReference", a) => s.push_str(&format!("[{}] ", attr(a, "r:id"))),
            Start("p", _) => bullet = false,
            Start("pStyle", a) => {
                let style = attr(a, "val").to_ascii_lowercase();
                if style.starts_with("heading") || style == "title" {
                    s.push_str(&"#".repeat(style.chars().last().and_then(|c| c.to_digit(10)).unwrap_or(1) as usize));
                    s.push(' ')
                } else if style.starts_with("list") || style == "point" {
                    bullet = true
                }
            }
            Start("numPr", _) => bullet = true,
            Start("tab", _) => s.push('\t'),
            Start("br" | "cr", _) => s.push('\n'),
            Start("tc", _) => cell = true,
            End("tc") => {
                cell = false;
                s.push_str(" | ")
            }
            End("tr") => {
                if s.ends_with(" | ") {
                    s.truncate(s.len() - 3)
                }
                s.push('\n')
            }
            End("p") => s.push(if cell { ' ' } else { '\n' }),
            Text("t", t) => {
                if bullet {
                    s.push_str("- ");
                    bullet = false
                }
                s.push_str(t)
            }
            _ => (),
        }
        Ok(true)
    })?;
    Ok(s)
}

fn links(z: &Zip, path: &str) -> Res<Map> {
    let (dir, file) = path.rsplit_once('/').ok_or(BAD)?;
    let name = format!("{dir}/_rels/{file}.rels");
    let mut map = Map::new();
    if z.contains_key(name.as_str()) {
        walk(z, &name, |e| {
            if let Start("Relationship", a) = e {
                let dest = attr(a, "Target");
                if attr(a, "TargetMode") != "External" && !dest.contains([':', '\\']) {
                    let mut parts: Vec<_> = if dest.starts_with('/') { vec![] } else { dir.split('/').collect() };
                    for part in dest.split('/') {
                        match part {
                            "" | "." => (),
                            ".." => {
                                parts.pop().ok_or(BAD)?;
                            }
                            _ => parts.push(part),
                        }
                    }
                    let key = if attr(a, "Type").ends_with("/notesSlide") { "notes" } else { attr(a, "Id") };
                    map.insert(key.into(), parts.join("/"));
                }
            }
            Ok(true)
        })?;
    }
    Ok(map)
}
fn slides(z: &Zip, out: &mut Output) -> Res<()> {
    let path = "ppt/presentation.xml";
    let rel = links(z, path)?;
    let mut ids = vec![];
    walk(z, path, |e| {
        if let Start("sldId", a) = e {
            ids.push(attr(a, "r:id").to_owned())
        }
        Ok(true)
    })?;
    for (i, id) in ids.iter().enumerate() {
        if i + 1 < out.p.from {
            continue;
        }
        let file = rel.get(id).ok_or(BAD)?;
        let mut s = words(z, file)?;
        if let Some(note) = links(z, file)?.get("notes") {
            let t = words(z, note)?;
            if !t.trim().is_empty() {
                s.push_str("Notes: ");
                s.push_str(&t)
            }
        }
        if !out.add("Slide", i + 1, ids.len(), "", &s) {
            break;
        }
    }
    Ok(())
}

fn letters(mut n: usize) -> String {
    let mut s = String::new();
    while n > 0 {
        n -= 1;
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26
    }
    s
}
fn date(x: f64, mac: bool) -> Option<String> {
    if !(0.0..=2958465.0).contains(&x) {
        return None;
    }
    let seconds = (x * 86400.).round() as i64;
    let days = seconds / 86400;
    let time = seconds % 86400;
    if days == 0 && !mac && time > 0 {
        return Some(format!("{:02}:{:02}:{:02}", time / 3600, time / 60 % 60, time % 60));
    }
    // Count days from March, so leap days come last.
    let z = days + 719468
        - if mac {
            24107
        } else if days < 60 {
            25568
        } else {
            25569
        };
    let era = z / 146097;
    let d = z % 146097;
    let y = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let day = d - (365 * y + y / 4 - y / 100);
    let m = (5 * day + 2) / 153;
    let mut s = if !mac && days == 60 {
        "1900-02-29".into()
    } else {
        format!("{:04}-{:02}-{:02}", era * 400 + y + (m >= 10) as i64, (m + 2) % 12 + 1, day - (153 * m + 2) / 5 + 1)
    };
    if time != 0 {
        s.push_str(&format!(" {:02}:{:02}:{:02}", time / 3600, time / 60 % 60, time % 60))
    }
    Some(s)
}
fn is_date(code: &str) -> bool {
    let (mut quote, mut bracket, mut escape) = (false, false, false);
    for c in code.chars() {
        if escape {
            escape = false;
            continue;
        }
        match c {
            '"' => quote = !quote,
            '[' => bracket = true,
            ']' => bracket = false,
            '\\' | '_' | '*' => escape = true,
            _ if !quote && !bracket && "ymdhsYMDHS".contains(c) => return true,
            _ => (),
        }
    }
    false
}
fn selected(out: &Output, name: &str, i: usize) -> bool {
    out.p.sheet.as_ref().is_none_or(|s| s.is_empty() || s.to_lowercase() == name.to_lowercase() || *s == i.to_string())
}
fn excel(z: &Zip, out: &mut Output) -> Res<()> {
    let path = "xl/workbook.xml";
    let rel = links(z, path)?;
    let mut mac = false;
    let mut sheets = vec![];
    walk(z, path, |e| {
        match e {
            Start("workbookPr", a) => mac = matches!(attr(a, "date1904"), "true" | "1"),
            Start("sheet", a) => {
                sheets.push((attr(a, "name").to_owned(), attr(a, "r:id").to_owned(), matches!(attr(a, "state"), "hidden" | "veryHidden")))
            }
            _ => (),
        }
        Ok(true)
    })?;
    let mut strings = vec![];
    let mut value = String::new();
    let mut aid = false;
    if z.contains_key("xl/sharedStrings.xml") {
        walk(z, "xl/sharedStrings.xml", |e| {
            match e {
                Start("rPh", _) => aid = true,
                End("rPh") => aid = false,
                Text("t", s) if !aid => value.push_str(s),
                End("si") => strings.push(std::mem::take(&mut value)),
                _ => (),
            }
            Ok(true)
        })?;
    }
    let mut formats = vec![];
    let mut custom = HashMap::new();
    let mut inside = false;
    if z.contains_key("xl/styles.xml") {
        walk(z, "xl/styles.xml", |e| {
            match e {
                Start("cellXfs", _) => inside = true,
                End("cellXfs") => inside = false,
                Start("xf", a) if inside => formats.push(attr(a, "numFmtId").parse::<usize>().unwrap_or(0)),
                Start("numFmt", a) => {
                    if let Ok(i) = attr(a, "numFmtId").parse::<usize>() {
                        custom.insert(i, is_date(attr(a, "formatCode")));
                    }
                }
                _ => (),
            }
            Ok(true)
        })?;
    }
    let mut found = false;
    for (i, (name, id, hidden)) in sheets.iter().enumerate() {
        if !selected(out, name, i + 1) {
            continue;
        }
        found = true;
        let sheet = format!("Sheet {name}{}", if *hidden { " (hidden)" } else { "" });
        let file = rel.get(id).ok_or(BAD)?;
        let (mut row, mut col) = (0usize, 0usize);
        let (mut line, mut address, mut ty, mut formula) = (String::new(), String::new(), String::new(), String::new());
        let mut format = 0;
        let mut has_formula = false;
        let before = out.text.len();
        walk(z, file, |e| {
            match e {
                Start("row", a) => {
                    row = attr(a, "r").parse().unwrap_or(row + 1);
                    if row > 1048576 {
                        return Err(BAD.into());
                    }
                    col = 0;
                    line.clear()
                }
                Start("c", a) => {
                    address = attr(a, "r").into();
                    col = if address.is_empty() {
                        col + 1
                    } else {
                        address
                            .bytes()
                            .take_while(u8::is_ascii_alphabetic)
                            .fold(0usize, |n, c| n.saturating_mul(26).saturating_add((c.to_ascii_uppercase() - 64) as usize))
                    };
                    if col > 16384 {
                        return Err(BAD.into());
                    }
                    if address.is_empty() {
                        address = format!("{}{row}", letters(col))
                    }
                    ty = attr(a, "t").into();
                    format = formats.get(attr(a, "s").parse::<usize>().unwrap_or(0)).copied().unwrap_or(0);
                    value.clear();
                    formula.clear();
                    has_formula = false
                }
                Start("f", _) => has_formula = true,
                Text("f", s) => formula.push_str(s),
                Text("v" | "t", s) => value.push_str(s),
                End("c") => {
                    if ty == "s" && !value.is_empty() {
                        value = strings.get(value.parse::<usize>().map_err(|_| BAD)?).ok_or(BAD)?.clone()
                    } else if ty == "b" {
                        value = if value == "1" { "TRUE" } else { "FALSE" }.into()
                    } else if matches!(ty.as_str(), "" | "n") {
                        if let Ok(x) = value.parse::<f64>() {
                            if custom.get(&format).copied().unwrap_or(matches!(format,14..=22|27..=36|45..=47|50..=58)) {
                                if let Some(d) = date(x, mac) {
                                    value = d
                                }
                            } else if format == 9 || format == 10 {
                                value = format!("{:.*}%", if format == 9 { 0 } else { 2 }, x * 100.)
                            } else if value.len() > 15 {
                                // 0.30000000000000004 is 0.3 for everybody else.
                                value = format!("{x:.14e}").parse::<f64>().unwrap_or(x).to_string()
                            }
                        }
                    }
                    if !value.is_empty() || has_formula {
                        if !line.is_empty() {
                            line.push_str(" | ")
                        }
                        line.push_str(&format!("{address}: {}", value.replace(['\n', '\r', '\t'], " ")));
                        if has_formula {
                            line.push_str(&if formula.is_empty() { " [formula]".into() } else { format!(" [={formula}]") })
                        }
                        if line.len() > 4 << 20 {
                            return Err(BIG.into());
                        }
                    }
                }
                End("row") if !line.is_empty() => return Ok(out.add("Row", row, 0, &sheet, &line)),
                _ => (),
            }
            Ok(true)
        })?;
        if out.cut {
            break;
        }
        if out.text.len() == before && out.find.is_empty() && out.p.from <= 1 {
            out.add("Row", 1, 0, &sheet, "(empty)");
        }
        if out.cut {
            break;
        }
    }
    if !found {
        return Err("I couldn't find that sheet.".into());
    }
    Ok(())
}

fn open(z: &Zip, out: &mut Output) -> Res<()> {
    if z.contains_key("META-INF/manifest.xml") {
        walk(z, "META-INF/manifest.xml", |e| if matches!(e, Start("encryption-data", _)) { Err(LOCK.into()) } else { Ok(true) })?;
    }
    let mut mode = "text";
    let (mut s, mut sheet, mut cells, mut fallback) = (String::new(), String::new(), Vec::new(), String::new());
    let (mut i, mut row, mut col, mut rows, mut cols) = (0, 0usize, 0usize, 1usize, 1usize);
    let mut active = true;
    let (mut paragraph, mut row_in) = (0, 0);
    walk(z, "content.xml", |e| {
        match e {
            Start("spreadsheet", _) => mode = "sheet",
            Start("presentation", _) => mode = "slides",
            Start("page", _) if mode == "slides" => {
                i += 1;
                s.clear()
            }
            End("page") if mode == "slides" => return Ok(out.add("Slide", i, 0, "", &s)),
            Start("table", a) if mode == "sheet" => {
                i += 1;
                row = 0;
                let name = attr(a, "name");
                active = selected(out, name, i);
                sheet = format!("Sheet {name}{}", if attr(a, "display") == "false" { " (hidden)" } else { "" });
            }
            Start("table-row", a) if mode == "sheet" => {
                cells.clear();
                col = 0;
                rows = attr(a, "number-rows-repeated").parse().unwrap_or(1);
                if rows > 1048576 {
                    return Err(BIG.into());
                }
            }
            Start("table-cell" | "covered-table-cell", a) if mode == "sheet" => {
                s.clear();
                cols = attr(a, "number-columns-repeated").parse().unwrap_or(1);
                if col + cols > 16384 {
                    return Err(BIG.into());
                }
                fallback =
                    ["date-value", "string-value", "value", "boolean-value"].iter().find_map(|k| a.get(*k)).cloned().unwrap_or_default()
            }
            End("table-cell" | "covered-table-cell") if mode == "sheet" => {
                let v = if s.trim().is_empty() { &fallback } else { s.trim() };
                if !v.is_empty() {
                    cells.push((col + 1..=col + cols, v.to_owned()))
                }
                col += cols
            }
            End("table-row") if mode == "sheet" => {
                if active && !cells.is_empty() {
                    for r in row + 1..=row + rows {
                        if r < out.p.from {
                            continue;
                        }
                        let mut line = String::new();
                        for (range, v) in &cells {
                            for c in range.clone() {
                                if !line.is_empty() {
                                    line.push_str(" | ")
                                }
                                line.push_str(&format!("{}{r}: {v}", letters(c)));
                                if line.len() > 4 << 20 {
                                    return Err(BIG.into());
                                }
                            }
                        }
                        if !out.add("Row", r, 0, &sheet, &line) {
                            return Ok(false);
                        }
                    }
                }
                row += rows
            }
            Start("p" | "h", _) => paragraph += 1,
            End("p" | "h") => {
                paragraph -= 1;
                s.push(if row_in > 0 { ' ' } else { '\n' })
            }
            End("table-cell") if row_in > 0 => s.push_str(" | "),
            Start("table-row", _) => row_in += 1,
            End("table-row") => {
                row_in -= 1;
                s.truncate(s.trim_end_matches([' ', '|']).len());
                s.push('\n')
            }
            Start("tab", _) => s.push('\t'),
            Start("line-break", _) => s.push('\n'),
            Start("s", a) => s.push_str(&" ".repeat(attr(a, "c").parse::<usize>().unwrap_or(1).min(1024))),
            Start("notes", _) => s.push_str("Notes: "),
            Text(_, t) if paragraph > 0 => s.push_str(t),
            _ => (),
        }
        if s.len() > 16 << 20 {
            return Err(BIG.into());
        }
        Ok(true)
    })?;
    if mode == "text" {
        out.lines(&s)
    }
    Ok(())
}
