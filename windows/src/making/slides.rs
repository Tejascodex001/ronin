//! Creates 16:9 PowerPoint (.pptx) presentations as ECMA-376 PresentationML.
use crate::making::{save_new, xml, zip};
use crate::text;
use serde_json::Value;
use std::path::Path;

const MAX_SLIDES: usize = 200;
const MAX_IMG_BYTES: u64 = 25 * 1024 * 1024;
const SLIDE_W: f64 = 960.0;
const SLIDE_H: f64 = 540.0;
const EMU_PER_PT: f64 = 12_700.0;
const FONT_FACE: &str = "Calibri";

const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const NS_PACK_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const PRES_NAMES: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const NONE_GRP: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
const CT_PRES: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
const CT_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml";
const CT_LAYOUT: &str = "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml";
const CT_SLIDE: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
const CT_NOTES_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
const CT_NOTES_SLIDE: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone)]
struct Palette {
    back: String,
    text: String,
    dim: String,
    hue: String,
    surface: String,
    rule: String,
    light: bool,
}

#[derive(Clone)]
struct Pic {
    data: Vec<u8>,
    ext: &'static str, // "png" or "jpeg"
    w: u32,
    h: u32,
    /// Its maker, named on the slide.
    by: String,
}

struct BoxItem {
    at: Rect,
    text: Vec<String>,
    size: f64,
    bold: bool,
    italic: bool,
    color: String,
    points: bool,
    fill: String,
    align: &'static str, // "l", "ctr", "r"
    valign: &'static str, // "t", "ctr", "b"
    pic: Option<Pic>,
    cells: Vec<Vec<String>>,
    role: &'static str,
}

impl BoxItem {
    fn rect(at: Rect, fill: &str) -> Self {
        Self { at, text: vec![], size: 0.0, bold: false, italic: false, color: String::new(), points: false, fill: fill.into(), align: "l", valign: "t", pic: None, cells: vec![], role: "" }
    }
    fn pic(at: Rect, pic: Pic) -> Self {
        Self { at, text: vec![], size: 0.0, bold: false, italic: false, color: String::new(), points: false, fill: String::new(), align: "l", valign: "t", pic: Some(pic), cells: vec![], role: "" }
    }
}

fn palette(look: &str, colour: &str) -> Palette {
    let custom_hue = text::groups(colour, r"([0-9A-Fa-f]{6})").map(|g| g[1].to_ascii_uppercase());
    match look.trim().to_ascii_lowercase().as_str() {
        "light" | "white" | "clean" => Palette {
            back: "FFFFFF".into(),
            text: "1B1F27".into(),
            dim: "5B6472".into(),
            hue: custom_hue.unwrap_or_else(|| "2563EB".into()),
            surface: "F2F5FA".into(),
            rule: "D5DCE6".into(),
            light: true,
        },
        "sand" | "warm" | "cream" => Palette {
            back: "FAF6F0".into(),
            text: "231F1A".into(),
            dim: "6E655A".into(),
            hue: custom_hue.unwrap_or_else(|| "C2652E".into()),
            surface: "F1EAE0".into(),
            rule: "DFD4C5".into(),
            light: true,
        },
        "ocean" | "navy" | "blue" => Palette {
            back: "0F1F38".into(),
            text: "F0F4FA".into(),
            dim: "9BB0CE".into(),
            hue: custom_hue.unwrap_or_else(|| "5CC8A8".into()),
            surface: "182E4F".into(),
            rule: "26426B".into(),
            light: false,
        },
        _ => Palette {
            back: "14171F".into(),
            text: "F2F3F5".into(),
            dim: "A9B0BC".into(),
            hue: custom_hue.unwrap_or_else(|| "4FB3BF".into()),
            surface: "1E2330".into(),
            rule: "2E3546".into(),
            light: false,
        },
    }
}

/// Conservative character width estimate (em units) so text stays inside its box across fonts.
fn char_width_em(c: char) -> f64 {
    match c {
        ' ' => 0.30,
        'i' | 'j' | 'l' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | '`' => 0.32,
        'I' | 't' | 'f' | 'r' | '(' | ')' | '[' | ']' | '-' => 0.42,
        'W' | 'M' | 'm' | 'w' | '@' | '%' => 0.90,
        c if c.is_ascii_uppercase() => 0.68,
        c if c.is_ascii_digit() => 0.58,
        c if c.is_ascii() => 0.55,
        _ => 0.95, // CJK / emoji / wide Unicode
    }
}

fn measure_word(word: &str, size: f64, bold: bool) -> f64 {
    let base: f64 = word.chars().map(char_width_em).sum::<f64>() * size;
    base * if bold { 1.09 } else { 1.0 } * 1.12
}

/// Counts wrapped lines for a paragraph inside `max_w`.
fn wrap_lines(para: &str, size: f64, max_w: f64, bold: bool) -> usize {
    if para.is_empty() || max_w <= size {
        return 1;
    }
    let space_w = measure_word(" ", size, bold);
    let mut lines = 1usize;
    let mut cur = 0.0f64;
    for w in para.split_whitespace() {
        let ww = measure_word(w, size, bold);
        if cur == 0.0 {
            if ww > max_w {
                lines += ((ww / max_w).ceil() as usize).saturating_sub(1);
                cur = ww % max_w;
            } else {
                cur = ww;
            }
        } else if cur + space_w + ww <= max_w {
            cur += space_w + ww;
        } else {
            lines += 1;
            if ww > max_w {
                lines += ((ww / max_w).ceil() as usize).saturating_sub(1);
                cur = ww % max_w;
            } else {
                cur = ww;
            }
        }
    }
    lines
}

fn text_height(lines: &[String], size: f64, box_w: f64, bold: bool, points: bool) -> f64 {
    let indent = if points { size * 1.15 } else { 0.0 };
    let usable_w = (box_w - indent - 6.0).max(size);
    let line_h = size * 1.24;
    let gap = if points { size * 0.42 } else { size * 0.18 };
    lines
        .iter()
        .map(|l| wrap_lines(l, size, usable_w, bold) as f64 * line_h + gap)
        .sum()
}

/// Picks the largest font size from `from` down to `min_floor` that fits inside `r` (including longest word).
fn fit_size(lines: &[String], r: Rect, from: f64, min_preferred: f64, bold: bool, points: bool) -> (f64, bool) {
    if lines.is_empty() {
        return (from, false);
    }
    let indent = if points { 1.15 } else { 0.0 };
    let target_h = r.h * 0.94;
    let words: Vec<&str> = lines.iter().flat_map(|l| l.split_whitespace()).collect();
    let mut s = from;
    while s >= 6.0 {
        let usable_w = (r.w - s * indent - 6.0).max(1.0);
        let h_ok = text_height(lines, s, r.w, bold, points) <= target_h;
        let w_ok = words.iter().all(|w| measure_word(w, s, bold) <= usable_w);
        if h_ok && w_ok {
            return (s, s < min_preferred);
        }
        s -= if s > 20.0 { 1.0 } else { 0.5 };
    }
    (6.0, true)
}

fn read_image(path_str: &str) -> Result<Pic, String> {
    let p = Path::new(path_str.trim());
    let meta = std::fs::metadata(p).map_err(|_| format!("I couldn't find the picture {}.", p.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a picture file.", p.display()));
    }
    if meta.len() > MAX_IMG_BYTES {
        return Err(format!("{} is too big for a slide picture (limit 25 MB).", p.display()));
    }
    let data = std::fs::read(p).map_err(|e| format!("I couldn't read {}: {e}", p.display()))?;
    if let Some((w, h)) = png_size(&data) {
        return Ok(Pic { data, ext: "png", w, h, by: String::new() });
    }
    if let Some((w, h)) = jpeg_size(&data) {
        return Ok(Pic { data, ext: "jpeg", w, h, by: String::new() });
    }
    Err(format!("{} is not a valid PNG or JPEG picture.", p.display()))
}

fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 24 || &b[..8] != b"\x89PNG\r\n\x1a\n" || &b[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
    let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
    (w > 0 && h > 0).then_some((w, h))
}

fn jpeg_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 4 || b[0] != 0xFF || b[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 3 < b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < b.len() && b[i] == 0xFF {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let marker = b[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > b.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([b[i], b[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > b.len() {
            break;
        }
        // SOF0..SOF15 excluding DHT (C4), JPG (C8), DAC (CC)
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) && seg_len >= 7 {
            let h = u16::from_be_bytes([b[i + 3], b[i + 4]]) as u32;
            let w = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
            return (w > 0 && h > 0).then_some((w, h));
        }
        i += seg_len;
    }
    None
}

fn strip_bullet(s: &str) -> String {
    text::swap(s.trim(), r"^(?:[-•*–]|\d{1,2}[.)])\s+", "").trim().to_string()
}

fn parse_lines(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => s
            .replace("\r\n", "\n")
            .split('\n')
            .map(strip_bullet)
            .filter(|l| !l.is_empty())
            .collect(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|x| x.as_str().map(strip_bullet))
            .filter(|l| !l.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_table(v: Option<&Value>) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    match v {
        Some(Value::String(s)) => {
            for line in s.replace("\r\n", "\n").split('\n') {
                let cells: Vec<String> = line.split('|').map(|c| c.trim().to_string()).collect();
                if cells.iter().any(|c| !c.is_empty()) {
                    rows.push(cells);
                }
            }
        }
        Some(Value::Array(arr)) => {
            for rv in arr {
                if let Some(cols) = rv.as_array() {
                    let row: Vec<String> = cols
                        .iter()
                        .map(|c| match c {
                            Value::String(s) => s.trim().to_string(),
                            Value::Null => String::new(),
                            other => other.to_string(),
                        })
                        .collect();
                    if row.iter().any(|c| !c.is_empty()) {
                        rows.push(row);
                    }
                } else if let Some(line) = rv.as_str() {
                    let cells: Vec<String> = line.split('|').map(|c| c.trim().to_string()).collect();
                    if cells.iter().any(|c| !c.is_empty()) {
                        rows.push(cells);
                    }
                }
            }
        }
        _ => {}
    }
    if rows.is_empty() {
        return rows;
    }
    let max_cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    for r in &mut rows {
        r.resize(max_cols, String::new());
    }
    rows
}

fn parse_bars(v: Option<&Value>) -> Vec<(String, f64, String)> {
    let mut out = Vec::new();
    match v {
        Some(Value::String(s)) => {
            for line in s.replace("\r\n", "\n").split('\n') {
                if let Some(g) = text::groups(line, r"^\s*[-•]?\s*(.+?)\s*[:|=]\s*([^:|=]*?(-?[\d][\d,. ]*)[^:|=]*)$") {
                    let num_s = g[3].replace([',', ' '], "");
                    if let Ok(n) = num_s.parse::<f64>() {
                        if n.is_finite() {
                            out.push((g[1].trim().to_string(), n, g[2].trim().to_string()));
                        }
                    }
                }
            }
        }
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(m) = item.as_object() {
                    let label = m.get("label").or_else(|| m.get("name")).and_then(Value::as_str).unwrap_or("").trim();
                    let val = m.get("value").and_then(Value::as_f64).unwrap_or(0.0);
                    let display = m.get("text").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("{val}"));
                    if !label.is_empty() && val.is_finite() {
                        out.push((label.to_string(), val, display));
                    }
                }
            }
        }
        _ => {}
    }
    out
}

fn val_text(s: &Value, k: &str) -> String {
    s.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string()
}

fn layout_slide(s: &Value, pic: Option<Pic>, idx: usize, pal: &Palette, warnings: &mut Vec<String>) -> Vec<BoxItem> {
    let title = val_text(s, "title");
    let lines = parse_lines(s.get("text").or_else(|| s.get("bullets")));
    let left_lines = parse_lines(s.get("left"));
    let right_lines = parse_lines(s.get("right"));
    let left_title = val_text(s, "left_title");
    let right_title = val_text(s, "right_title");
    let quote = val_text(s, "quote");
    let author = {
        let a = val_text(s, "author");
        if a.is_empty() { val_text(s, "by") } else { a }
    };
    let big = val_text(s, "number");
    let label = val_text(s, "label");
    let table = parse_table(s.get("table"));
    let bars = parse_bars(s.get("chart"));
    let hint = val_text(s, "layout").to_ascii_lowercase();
    let slide_num = idx + 1;
    let mut out = Vec::new();

    let add_num = |out: &mut Vec<BoxItem>, right_edge: f64| {
        out.push(BoxItem {
            at: Rect { x: right_edge - 36.0, y: 506.0, w: 36.0, h: 18.0 },
            text: vec![format!("{slide_num}")],
            size: 10.0,
            bold: false,
            italic: false,
            color: pal.dim.clone(),
            points: false,
            fill: String::new(),
            align: "r",
            valign: "ctr",
            pic: None,
            cells: vec![],
            role: "",
        });
    };

    let has_two_col = !left_lines.is_empty() || !right_lines.is_empty() || hint == "two_column" || hint == "two_columns";
    let has_quote = !quote.is_empty() || hint == "quote";
    let has_more = !bars.is_empty() || !table.is_empty();

    // 1. Title slide (first slide, explicit layout, or bare title + subtitle)
    let is_title_slide = hint == "title"
        || (idx == 0 && !has_two_col && !has_quote && !has_more && big.is_empty())
        || (lines.len() <= 1 && pic.is_none() && !has_two_col && !has_quote && !has_more && big.is_empty());
    if is_title_slide {
        let w = if pic.is_some() { 470.0 } else { 820.0 };
        if let Some(p) = pic {
            out.push(BoxItem::pic(Rect { x: 560.0, y: 0.0, w: 400.0, h: SLIDE_H }, p));
        }
        let tr = Rect { x: 64.0, y: 120.0, w, h: 180.0 };
        let ttext = if title.is_empty() { vec!["Untitled".to_string()] } else { vec![title] };
        let (tz, shrunk) = fit_size(&ttext, tr, 54.0, 26.0, true, false);
        if shrunk {
            warnings.push(format!("Slide {slide_num}: title had to be sized small ({tz:.0} pt)."));
        }
        let th = text_height(&ttext, tz, w, true, false).min(tr.h);
        let ty = 300.0 - th;
        out.push(BoxItem::rect(Rect { x: 64.0, y: ty - 18.0, w: 68.0, h: 5.0 }, &pal.hue));
        out.push(BoxItem {
            at: Rect { x: 64.0, y: ty, w, h: th + 8.0 },
            text: ttext,
            size: tz,
            bold: true,
            italic: false,
            color: pal.text.clone(),
            points: false,
            fill: String::new(),
            align: "l",
            valign: "b",
            pic: None,
            cells: vec![],
            role: "ctrTitle",
        });
        if !lines.is_empty() {
            let sr = Rect { x: 64.0, y: 326.0, w, h: 140.0 };
            let (sz, shrunk) = fit_size(&lines, sr, 24.0, 13.0, false, false);
            if shrunk {
                warnings.push(format!("Slide {slide_num}: subtitle had to be sized small ({sz:.0} pt)."));
            }
            out.push(BoxItem {
                at: sr,
                text: lines,
                size: sz,
                bold: false,
                italic: false,
                color: pal.dim.clone(),
                points: false,
                fill: String::new(),
                align: "l",
                valign: "t",
                pic: None,
                cells: vec![],
                role: "subTitle",
            });
        }
        return out;
    }

    // 2. Picture-only slide
    let pic_only = pic.is_some() && lines.is_empty() && !has_two_col && !has_quote && !has_more && big.is_empty();
    if pic_only {
        if let Some(p) = pic {
            out.push(BoxItem::pic(Rect { x: 0.0, y: 0.0, w: SLIDE_W, h: SLIDE_H }, p));
        }
        out.push(BoxItem::rect(Rect { x: 0.0, y: 444.0, w: SLIDE_W, h: 96.0 }, "101216"));
        let tr = Rect { x: 56.0, y: 460.0, w: 800.0, h: 64.0 };
        let ttext = vec![title];
        let (tz, _) = fit_size(&ttext, tr, 30.0, 16.0, true, false);
        out.push(BoxItem {
            at: tr,
            text: ttext,
            size: tz,
            bold: true,
            italic: false,
            color: "FFFFFF".into(),
            points: false,
            fill: String::new(),
            align: "l",
            valign: "ctr",
            pic: None,
            cells: vec![],
            role: "title",
        });
        out.push(BoxItem {
            at: Rect { x: 868.0, y: 482.0, w: 36.0, h: 20.0 },
            text: vec![format!("{slide_num}")],
            size: 10.0,
            bold: false,
            italic: false,
            color: "B9BEC8".into(),
            points: false,
            fill: String::new(),
            align: "r",
            valign: "ctr",
            pic: None,
            cells: vec![],
            role: "",
        });
        return out;
    }

    // 3. Quote slide
    if has_quote && !has_two_col && !has_more {
        let qtext = if quote.is_empty() { title.clone() } else { quote };
        let has_side_pic = pic.is_some();
        let w = if has_side_pic { 468.0 } else { 780.0 };
        let x0 = if has_side_pic { 56.0 } else { 90.0 };
        if let Some(p) = pic {
            out.push(BoxItem::pic(Rect { x: 560.0, y: 0.0, w: 400.0, h: SLIDE_H }, p));
        }
        // Decorative opening quote mark
        out.push(BoxItem {
            at: Rect { x: x0, y: 74.0, w: 90.0, h: 90.0 },
            text: vec!["\u{201C}".into()],
            size: 84.0,
            bold: true,
            italic: false,
            color: pal.hue.clone(),
            points: false,
            fill: String::new(),
            align: "l",
            valign: "t",
            pic: None,
            cells: vec![],
            role: "",
        });
        let qbox = Rect { x: x0, y: 158.0, w, h: 230.0 };
        let qlines: Vec<String> = qtext.split('\n').map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        let (qz, shrunk) = fit_size(&qlines, qbox, 34.0, 16.0, false, false);
        if shrunk {
            warnings.push(format!("Slide {slide_num}: quote had to be sized small ({qz:.0} pt)."));
        }
        let qh = text_height(&qlines, qz, w, false, false).min(qbox.h);
        out.push(BoxItem {
            at: Rect { x: x0, y: 158.0, w, h: qh + 10.0 },
            text: qlines,
            size: qz,
            bold: false,
            italic: true,
            color: pal.text.clone(),
            points: false,
            fill: String::new(),
            align: "l",
            valign: "t",
            pic: None,
            cells: vec![],
            role: "",
        });
        if !author.is_empty() {
            let ay = (158.0 + qh + 24.0).min(450.0);
            let ar = Rect { x: x0, y: ay, w, h: 42.0 };
            let atext = vec![if author.starts_with('—') || author.starts_with('-') { author } else { format!("— {author}") }];
            let (az, _) = fit_size(&atext, ar, 18.0, 11.0, true, false);
            out.push(BoxItem::rect(Rect { x: x0, y: ay - 10.0, w: 48.0, h: 3.0 }, &pal.hue));
            out.push(BoxItem {
                at: ar,
                text: atext,
                size: az,
                bold: true,
                italic: false,
                color: pal.dim.clone(),
                points: false,
                fill: String::new(),
                align: "l",
                valign: "t",
                pic: None,
                cells: vec![],
                role: "",
            });
        }
        add_num(&mut out, if has_side_pic { 526.0 } else { 904.0 });
        return out;
    }

    // Standard content header
    let has_side_pic = pic.is_some();
    let content_w = if has_side_pic { 470.0 } else { 848.0 };
    if let Some(p) = pic {
        out.push(BoxItem::pic(Rect { x: 560.0, y: 0.0, w: 400.0, h: SLIDE_H }, p));
    }
    let tr = Rect { x: 56.0, y: 34.0, w: content_w, h: 78.0 };
    let ttext = vec![title];
    let (tz, t_shrunk) = fit_size(&ttext, tr, 34.0, 18.0, true, false);
    if t_shrunk {
        warnings.push(format!("Slide {slide_num}: title had to be sized small ({tz:.0} pt)."));
    }
    let th = text_height(&ttext, tz, content_w, true, false).min(tr.h);
    out.push(BoxItem {
        at: Rect { x: 56.0, y: 34.0, w: content_w, h: th + 4.0 },
        text: ttext,
        size: tz,
        bold: true,
        italic: false,
        color: pal.text.clone(),
        points: false,
        fill: String::new(),
        align: "l",
        valign: "t",
        pic: None,
        cells: vec![],
        role: "title",
    });
    let bar_y = 34.0 + th + 8.0;
    out.push(BoxItem::rect(Rect { x: 56.0, y: bar_y, w: 52.0, h: 4.0 }, &pal.hue));
    let mut y = bar_y + 22.0;
    let bottom_limit = 492.0;
    let mut room = Rect { x: 56.0, y, w: content_w, h: (bottom_limit - y).max(40.0) };

    // 4. Two columns layout
    if has_two_col {
        let gap = 32.0;
        let col_w = (content_w - gap) / 2.0;
        let lx = 56.0;
        let rx = 56.0 + col_w + gap;
        out.push(BoxItem::rect(Rect { x: 56.0 + col_w + gap / 2.0 - 0.5, y: room.y, w: 1.0, h: room.h }, &pal.rule));
        let draw_col = |out: &mut Vec<BoxItem>, cx: f64, heading: &str, items: &[String], col_name: &str, warnings: &mut Vec<String>| {
            let mut cy = room.y;
            if !heading.is_empty() {
                let hr = Rect { x: cx, y: cy, w: col_w, h: 38.0 };
                let ht = vec![heading.to_string()];
                let (hz, _) = fit_size(&ht, hr, 21.0, 12.0, true, false);
                let hh = text_height(&ht, hz, col_w, true, false).min(hr.h);
                out.push(BoxItem {
                    at: Rect { x: cx, y: cy, w: col_w, h: hh + 4.0 },
                    text: ht,
                    size: hz,
                    bold: true,
                    italic: false,
                    color: pal.hue.clone(),
                    points: false,
                    fill: String::new(),
                    align: "l",
                    valign: "t",
                    pic: None,
                    cells: vec![],
                    role: "",
                });
                cy += hh + 12.0;
            }
            if !items.is_empty() {
                let br = Rect { x: cx, y: cy, w: col_w, h: (bottom_limit - cy).max(30.0) };
                let (bz, shrunk) = fit_size(items, br, 20.0, 11.0, false, true);
                if shrunk {
                    warnings.push(format!("Slide {slide_num}: {col_name} column text had to be sized small ({bz:.0} pt)."));
                }
                out.push(BoxItem {
                    at: br,
                    text: items.to_vec(),
                    size: bz,
                    bold: false,
                    italic: false,
                    color: pal.text.clone(),
                    points: true,
                    fill: String::new(),
                    align: "l",
                    valign: "t",
                    pic: None,
                    cells: vec![],
                    role: "",
                });
            }
        };
        draw_col(&mut out, lx, &left_title, &left_lines, "left", warnings);
        draw_col(&mut out, rx, &right_title, &right_lines, "right", warnings);
        add_num(&mut out, if has_side_pic { 526.0 } else { 904.0 });
        return out;
    }

    // 5. Big number banner (optional, composes cleanly with bullets/label)
    if !big.is_empty() {
        let nr = Rect { x: 56.0, y, w: content_w, h: if lines.is_empty() && !has_more { 170.0 } else { 116.0 } };
        let btext = vec![big];
        let (nz, _) = fit_size(&btext, nr, 88.0, 28.0, true, false);
        let nh = text_height(&btext, nz, content_w, true, false).min(nr.h);
        let ny = if lines.is_empty() && !has_more && label.is_empty() {
            y + (room.h - nh) * 0.35
        } else {
            y
        };
        out.push(BoxItem {
            at: Rect { x: 56.0, y: ny, w: content_w, h: nh + 8.0 },
            text: btext,
            size: nz,
            bold: true,
            italic: false,
            color: pal.hue.clone(),
            points: false,
            fill: String::new(),
            align: "l",
            valign: "t",
            pic: None,
            cells: vec![],
            role: "",
        });
        y = ny + nh + 10.0;
        if !label.is_empty() {
            let lr = Rect { x: 56.0, y, w: content_w, h: 44.0 };
            let lt = vec![label];
            let (lz, _) = fit_size(&lt, lr, 22.0, 12.0, false, false);
            let lh = text_height(&lt, lz, content_w, false, false).min(lr.h);
            out.push(BoxItem {
                at: Rect { x: 56.0, y, w: content_w, h: lh + 4.0 },
                text: lt,
                size: lz,
                bold: false,
                italic: false,
                color: pal.dim.clone(),
                points: false,
                fill: String::new(),
                align: "l",
                valign: "t",
                pic: None,
                cells: vec![],
                role: "",
            });
            y += lh + 14.0;
        }
        room = Rect { x: 56.0, y, w: content_w, h: (bottom_limit - y).max(30.0) };
    }

    // 6. Bullets (full width or beside table/chart)
    if !lines.is_empty() {
        let br = if has_more {
            if has_side_pic {
                Rect { x: 56.0, y: room.y, w: content_w, h: room.h * 0.40 }
            } else {
                Rect { x: 56.0, y: room.y, w: 300.0, h: room.h }
            }
        } else {
            room
        };
        let (bz, shrunk) = fit_size(&lines, br, if has_more { 19.0 } else { 24.0 }, 11.5, false, true);
        if shrunk {
            warnings.push(format!("Slide {slide_num}: text had to be sized small ({bz:.0} pt)."));
        }
        out.push(BoxItem {
            at: br,
            text: lines,
            size: bz,
            bold: false,
            italic: false,
            color: pal.text.clone(),
            points: true,
            fill: String::new(),
            align: "l",
            valign: "t",
            pic: None,
            cells: vec![],
            role: "body",
        });
        if has_more {
            if has_side_pic {
                let ny = br.y + br.h + 14.0;
                room = Rect { x: 56.0, y: ny, w: content_w, h: (bottom_limit - ny).max(40.0) };
            } else {
                room = Rect { x: 384.0, y: room.y, w: 520.0, h: room.h };
            }
        }
    }

    // 7. Table
    if !table.is_empty() {
        let ncols = table[0].len();
        let nrows = table.len();
        let cw = room.w / ncols as f64;
        let rh = (room.h / nrows as f64).min(48.0);
        let mut tsz = 17.0;
        while tsz > 7.5 {
            let fits = table.iter().enumerate().all(|(ri, r)| {
                r.iter().all(|cell| {
                    let h = text_height(&[cell.clone()], tsz, (cw - 14.0).max(16.0), ri == 0, false);
                    let w_ok = cell.split_whitespace().all(|w| measure_word(w, tsz, ri == 0) <= (cw - 16.0).max(12.0));
                    h <= rh - 4.0 && w_ok
                })
            });
            if fits {
                break;
            }
            tsz -= 0.5;
        }
        if tsz < 11.0 {
            warnings.push(format!("Slide {slide_num}: table text had to be sized small ({tsz:.0} pt)."));
        }
        out.push(BoxItem {
            at: Rect { x: room.x, y: room.y, w: room.w, h: rh * nrows as f64 },
            text: vec![],
            size: tsz,
            bold: false,
            italic: false,
            color: pal.text.clone(),
            points: false,
            fill: String::new(),
            align: "l",
            valign: "ctr",
            pic: None,
            cells: table,
            role: "",
        });
    } else if !bars.is_empty() {
        // 8. Simple bar chart drawn with shapes
        // Bars below zero hang down from the line at zero.
        let max_v = bars.iter().map(|b| b.1).fold(0.0f64, f64::max);
        let min_v = bars.iter().map(|b| b.1).fold(0.0f64, f64::min);
        let span = (max_v / 2.0 - min_v / 2.0).max(1e-9);
        let slot_w = room.w / bars.len() as f64;
        let bar_area_h = (room.h - 62.0).max(30.0);
        let lbl_sz = bars
            .iter()
            .map(|b| fit_size(&[b.0.clone()], Rect { x: 0.0, y: 0.0, w: (slot_w - 8.0).max(12.0), h: 34.0 }, 14.0, 8.0, false, false).0)
            .fold(14.0f64, f64::min);
        for (j, (blabel, bval, bdisp)) in bars.iter().enumerate() {
            let bh = (bar_area_h * (bval.abs() / 2.0 / span)).max(3.0);
            let bx = room.x + slot_w * (j as f64 + 0.18);
            let bw = slot_w * 0.64;
            let zero = room.y + 24.0 + bar_area_h * (max_v / 2.0 / span);
            let bar_y = if *bval < 0.0 { zero } else { (zero - bh).max(room.y + 24.0) };
            out.push(BoxItem::rect(Rect { x: bx, y: bar_y, w: bw, h: bh }, &pal.hue));
            let val_r = Rect { x: room.x + slot_w * j as f64 + 2.0, y: bar_y - 22.0, w: (slot_w - 4.0).max(12.0), h: 20.0 };
            let (vz, _) = fit_size(&[bdisp.clone()], val_r, 14.0, 8.0, true, false);
            out.push(BoxItem {
                at: val_r,
                text: vec![bdisp.clone()],
                size: vz,
                bold: true,
                italic: false,
                color: pal.text.clone(),
                points: false,
                fill: String::new(),
                align: "ctr",
                valign: "b",
                pic: None,
                cells: vec![],
                role: "",
            });
            out.push(BoxItem {
                at: Rect { x: room.x + slot_w * j as f64 + 2.0, y: room.y + bar_area_h + 28.0, w: (slot_w - 4.0).max(12.0), h: 32.0 },
                text: vec![blabel.clone()],
                size: lbl_sz,
                bold: false,
                italic: false,
                color: pal.dim.clone(),
                points: false,
                fill: String::new(),
                align: "ctr",
                valign: "t",
                pic: None,
                cells: vec![],
                role: "",
            });
        }
    }

    add_num(&mut out, if has_side_pic { 526.0 } else { 904.0 });
    out
}

fn emu(pt: f64) -> i64 {
    (pt * EMU_PER_PT).round() as i64
}

fn xfrm_xml(r: Rect, ns: &str) -> String {
    format!(
        "<{ns}:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></{ns}:xfrm>",
        emu(r.x),
        emu(r.y),
        emu(r.w.max(0.0)),
        emu(r.h.max(0.0))
    )
}

fn fill_xml(hex: &str) -> String {
    format!("<a:solidFill><a:srgbClr val=\"{hex}\"/></a:solidFill>")
}

fn run_xml(t: &str, size: f64, bold: bool, italic: bool, color: &str) -> String {
    let sz = (size * 100.0).round() as i64;
    let b_attr = if bold { " b=\"1\"" } else { " b=\"0\"" };
    let i_attr = if italic { " i=\"1\"" } else { "" };
    format!(
        "<a:r><a:rPr lang=\"en-US\" sz=\"{sz}\"{b_attr}{i_attr} dirty=\"0\">{}</a:rPr><a:t>{}</a:t></a:r>",
        format!("{}<a:latin typeface=\"{FONT_FACE}\"/>", fill_xml(color)),
        xml::esc_line(t)
    )
}

fn draw_box(b: &BoxItem, id: usize, rel_id: &str, pal: &Palette) -> String {
    if let Some(ref p) = b.pic {
        let pw = p.w as f64;
        let ph = p.h as f64;
        let scale = (b.at.w / pw).max(b.at.h / ph);
        let crop_x = (((1.0 - b.at.w / (pw * scale)) / 2.0) * 100_000.0).round().clamp(0.0, 49_000.0) as i64;
        let crop_y = (((1.0 - b.at.h / (ph * scale)) / 2.0) * 100_000.0).round().clamp(0.0, 49_000.0) as i64;
        return format!(
            "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Picture {id}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{rel_id}\"/><a:srcRect l=\"{crop_x}\" t=\"{crop_y}\" r=\"{crop_x}\" b=\"{crop_y}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>",
            xfrm_xml(b.at, "a")
        );
    }
    if !b.cells.is_empty() {
        let ncols = b.cells[0].len();
        let nrows = b.cells.len();
        let cw = emu(b.at.w / ncols as f64);
        let rh = emu(b.at.h / nrows as f64);
        let mut s = format!(
            "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"Table {id}\"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr>{}<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"1\"/><a:tblGrid>",
            xfrm_xml(b.at, "p")
        );
        for _ in 0..ncols {
            s.push_str(&format!("<a:gridCol w=\"{cw}\"/>"));
        }
        s.push_str("</a:tblGrid>");
        for (ri, row) in b.cells.iter().enumerate() {
            s.push_str(&format!("<a:tr h=\"{rh}\">"));
            let line_col = if ri == 0 { pal.hue.as_str() } else { pal.rule.as_str() };
            let line_w = if ri == 0 { 19_050 } else { 9_525 };
            let tc_fill = if ri == 0 { fill_xml(&pal.surface) } else { "<a:noFill/>".into() };
            let text_col = if ri == 0 { pal.hue.as_str() } else { b.color.as_str() };
            for cell in row {
                s.push_str(&format!(
                    "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p>{}</a:p></a:txBody><a:tcPr marL=\"101600\" marR=\"101600\" marT=\"38100\" marB=\"38100\" anchor=\"ctr\"><a:lnL w=\"0\"><a:noFill/></a:lnL><a:lnR w=\"0\"><a:noFill/></a:lnR><a:lnT w=\"0\"><a:noFill/></a:lnT><a:lnB w=\"{line_w}\">{}</a:lnB>{tc_fill}</a:tcPr></a:tc>",
                    run_xml(cell, b.size, ri == 0, false, text_col),
                    fill_xml(line_col)
                ));
            }
            s.push_str("</a:tr>");
        }
        s.push_str("</a:tbl></a:graphicData></a:graphic></p:graphicFrame>");
        return s;
    }
    let ph = if b.role.is_empty() {
        String::new()
    } else if matches!(b.role, "body" | "subTitle") {
        format!("<p:ph type=\"{}\" idx=\"1\"/>", b.role)
    } else {
        format!("<p:ph type=\"{}\"/>", b.role)
    };
    let name_prefix = if !b.role.is_empty() {
        if b.role.ends_with("itle") { "Title" } else { "Text" }
    } else if b.text.is_empty() {
        "Shape"
    } else {
        "Text"
    };
    let fill = if b.fill.is_empty() { "<a:noFill/>".to_string() } else { fill_xml(&b.fill) };
    let mar_l = if b.points { emu(b.size * 1.15) } else { 0 };
    let indent = if b.points { -emu(b.size * 1.15) } else { 0 };
    let paras = if b.text.is_empty() {
        "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".to_string()
    } else {
        let mut p = String::new();
        for line in &b.text {
            let spc_aft = if b.points { (b.size * 42.0).round() as i64 } else { (b.size * 16.0).round() as i64 };
            let bullet = if b.points {
                format!("<a:buClr><a:srgbClr val=\"{}\"/></a:buClr><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>", pal.hue)
            } else {
                "<a:buNone/>".to_string()
            };
            p.push_str(&format!(
                "<a:p><a:pPr marL=\"{mar_l}\" indent=\"{indent}\" algn=\"{}\"><a:lnSpc><a:spcPct val=\"112000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"0\"/></a:spcBef><a:spcAft><a:spcPts val=\"{spc_aft}\"/></a:spcAft>{bullet}</a:pPr>{}</a:p>",
                b.align,
                run_xml(line, b.size, b.bold, b.italic, &b.color)
            ));
        }
        p
    };
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name_prefix} {id}\"/><p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill}<a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap=\"square\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"{}\"><a:noAutofit/></a:bodyPr><a:lstStyle/>{paras}</p:txBody></p:sp>",
        xfrm_xml(b.at, "a"),
        b.valign
    )
}

fn rels_xml(items: &[(String, String, String)]) -> String {
    let mut s = format!("{}<Relationships xmlns=\"{NS_PACK_REL}\">", xml::DECL);
    for (id, typ, target) in items {
        let full_type = if typ.starts_with("http") { typ.clone() } else { format!("{NS_R}/{typ}") };
        s.push_str(&format!("<Relationship Id=\"{id}\" Type=\"{full_type}\" Target=\"{target}\"/>"));
    }
    s.push_str("</Relationships>");
    s
}

fn notes_master_xml() -> String {
    format!(
        "{}<p:notesMaster {PRES_NAMES}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>{NONE_GRP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image Placeholder 1\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"685800\" y=\"1143000\"/><a:ext cx=\"5486400\" cy=\"3086100\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"en-US\"/></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes Placeholder 2\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"685800\" y=\"4400550\"/><a:ext cx=\"5486400\" cy=\"3600450\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"en-US\"/></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:notesStyle><a:lvl1pPr><a:defRPr sz=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"{FONT_FACE}\"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>",
        xml::DECL
    )
}

fn notes_slide_xml(notes_text: &str, slide_num: usize) -> String {
    let mut paras = String::new();
    for line in notes_text.replace("\r\n", "\n").split('\n') {
        if line.trim().is_empty() {
            paras.push_str("<a:p><a:endParaRPr lang=\"en-US\" sz=\"1200\"/></a:p>");
        } else {
            paras.push_str(&format!(
                "<a:p><a:r><a:rPr lang=\"en-US\" sz=\"1200\" dirty=\"0\"><a:latin typeface=\"{FONT_FACE}\"/></a:rPr><a:t>{}</a:t></a:r></a:p>",
                xml::esc_line(line)
            ));
        }
    }
    format!(
        "{}<p:notes {PRES_NAMES}><p:cSld><p:spTree>{NONE_GRP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Slide Image Placeholder 1\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notes Placeholder 2\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{paras}</p:txBody></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"4\" name=\"Slide Number Placeholder 3\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldNum\" sz=\"quarter\" idx=\"10\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"en-US\" sz=\"1000\"/><a:t>{slide_num}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>",
        xml::DECL
    )
}

fn theme_xml(pal: &Palette) -> String {
    let dk1 = if pal.light { pal.text.as_str() } else { pal.back.as_str() };
    let lt1 = if pal.light { pal.back.as_str() } else { pal.text.as_str() };
    let look = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let line = "<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>".repeat(3);
    let plain = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    let letters = format!("<a:latin typeface=\"{FONT_FACE}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>");
    let mut clr = String::new();
    for (k, v) in [
        ("dk1", dk1),
        ("lt1", lt1),
        ("dk2", "2A303C"),
        ("lt2", "E7EAEF"),
        ("accent1", pal.hue.as_str()),
        ("accent2", "E2A33B"),
        ("accent3", "D9655B"),
        ("accent4", "6FAE6A"),
        ("accent5", "8A78D6"),
        ("accent6", "7F8794"),
        ("hlink", pal.hue.as_str()),
        ("folHlink", pal.dim.as_str()),
    ] {
        clr.push_str(&format!("<a:{k}><a:srgbClr val=\"{v}\"/></a:{k}>"));
    }
    format!(
        "{}<a:theme xmlns:a=\"{NS_A}\" name=\"Ronin\"><a:themeElements><a:clrScheme name=\"Ronin\">{clr}</a:clrScheme><a:fontScheme name=\"Ronin\"><a:majorFont>{letters}</a:majorFont><a:minorFont>{letters}</a:minorFont></a:fontScheme><a:fmtScheme name=\"Ronin\"><a:fillStyleLst>{look}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{plain}</a:effectStyleLst><a:bgFillStyleLst>{look}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>",
        xml::DECL
    )
}

/// Creates a new 16:9 .pptx file at `path`. Refuses to overwrite an existing file.
pub fn slides(path: &Path, deck: &Value) -> Result<String, String> {
    if path.exists() {
        return Err(format!("{} already exists. Choose a different name.", path.display()));
    }
    let slide_list: &[Value] = match deck {
        Value::Array(arr) => arr.as_slice(),
        Value::Object(m) => match m.get("slides").and_then(Value::as_array) {
            Some(arr) => arr.as_slice(),
            None => return Err("Give a list of slides.".into()),
        },
        _ => return Err("Give a list of slides.".into()),
    };
    if slide_list.is_empty() || slide_list.len() > MAX_SLIDES {
        return Err(format!("Give between 1 and {MAX_SLIDES} slides."));
    }
    let look = deck.get("look").or_else(|| deck.get("theme")).and_then(Value::as_str).unwrap_or("dark");
    let colour = deck.get("colour").or_else(|| deck.get("color")).and_then(Value::as_str).unwrap_or("");
    let pal = palette(look, colour);

    let mut built_slides: Vec<(Vec<BoxItem>, String)> = Vec::with_capacity(slide_list.len());
    let mut warnings = Vec::new();
    let mut pic_count = 0usize;
    let mut any_notes = false;
    for (i, s) in slide_list.iter().enumerate() {
        let pic_path = s.get("picture").or_else(|| s.get("image")).and_then(Value::as_str).unwrap_or("").trim();
        let pic = if !pic_path.is_empty() {
            match read_image(pic_path) {
                Ok(mut p) => {
                    pic_count += 1;
                    p.by = val_text(s, "picture_by");
                    Some(p)
                }
                Err(e) => {
                    warnings.push(format!("Slide {}: {e}", i + 1));
                    None
                }
            }
        } else {
            None
        };
        let notes = val_text(s, "notes");
        if !notes.is_empty() {
            any_notes = true;
        }
        let mut boxes = layout_slide(s, pic, i, &pal, &mut warnings);
        if let Some((at, by)) = boxes.iter().find_map(|b| b.pic.as_ref().filter(|p| !p.by.is_empty()).map(|p| (b.at, p.by.clone()))) {
            let line = Rect { x: at.x, y: at.y + at.h - 14.0, w: at.w, h: 14.0 };
            let mut b = BoxItem::rect(line, "101216");
            (b.text, b.size, b.color, b.align, b.valign) = (vec![format!("Picture: {by}")], 7.0, "F2F3F5".into(), "r", "ctr");
            boxes.push(b);
        }
        built_slides.push((boxes, notes));
    }

    let n = built_slides.len();
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut ct_overrides = String::new();
    let mut pres_rels: Vec<(String, String, String)> = vec![("rId1".into(), "slideMaster".into(), "slideMasters/slideMaster1.xml".into())];
    let mut notes_master_lst = String::new();
    let mut next_pres_rid = 2usize;

    if any_notes {
        let nm_rid = format!("rId{next_pres_rid}");
        next_pres_rid += 1;
        pres_rels.push((nm_rid.clone(), "notesMaster".into(), "notesMasters/notesMaster1.xml".into()));
        notes_master_lst = format!("<p:notesMasterIdLst><p:notesMasterId r:id=\"{nm_rid}\"/></p:notesMasterIdLst>");
        ct_overrides.push_str(&format!("<Override PartName=\"/ppt/notesMasters/notesMaster1.xml\" ContentType=\"{CT_NOTES_MASTER}\"/>"));
        parts.push(("ppt/notesMasters/notesMaster1.xml".into(), notes_master_xml().into_bytes()));
        parts.push(("ppt/notesMasters/_rels/notesMaster1.xml.rels".into(), rels_xml(&[("rId1".into(), "theme".into(), "../theme/theme2.xml".into())]).into_bytes()));
        // PowerPoint wants a theme of its own for the notes.
        ct_overrides.push_str(&format!("<Override PartName=\"/ppt/theme/theme2.xml\" ContentType=\"{CT_THEME}\"/>"));
        parts.push(("ppt/theme/theme2.xml".into(), theme_xml(&pal).into_bytes()));
    }

    let mut sld_id_lst = String::new();
    let ground = format!("<p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg>", fill_xml(&pal.back));
    let mut notes_idx = 0usize;
    let mut img_idx = 0usize;
    for (i, (boxes, notes)) in built_slides.iter().enumerate() {
        let sn = i + 1;
        let s_rid = format!("rId{next_pres_rid}");
        next_pres_rid += 1;
        pres_rels.push((s_rid.clone(), "slide".into(), format!("slides/slide{sn}.xml")));
        sld_id_lst.push_str(&format!("<p:sldId id=\"{}\" r:id=\"{s_rid}\"/>", 255 + sn));
        ct_overrides.push_str(&format!("<Override PartName=\"/ppt/slides/slide{sn}.xml\" ContentType=\"{CT_SLIDE}\"/>"));

        let mut s_rels = vec![("rId1".into(), "slideLayout".into(), "../slideLayouts/slideLayout1.xml".into())];
        let mut next_s_rid = 2usize;
        let mut tree = String::new();
        for (bi, b) in boxes.iter().enumerate() {
            let rid = if let Some(ref p) = b.pic {
                img_idx += 1;
                let r = format!("rId{next_s_rid}");
                next_s_rid += 1;
                let fname = format!("image{img_idx}.{}", p.ext);
                parts.push((format!("ppt/media/{fname}"), p.data.clone()));
                s_rels.push((r.clone(), "image".into(), format!("../media/{fname}")));
                r
            } else {
                String::new()
            };
            tree.push_str(&draw_box(b, bi + 2, &rid, &pal));
        }

        if !notes.is_empty() {
            notes_idx += 1;
            let nr = format!("rId{next_s_rid}");
            s_rels.push((nr, "notesSlide".into(), format!("../notesSlides/notesSlide{notes_idx}.xml")));
            ct_overrides.push_str(&format!("<Override PartName=\"/ppt/notesSlides/notesSlide{notes_idx}.xml\" ContentType=\"{CT_NOTES_SLIDE}\"/>"));
            parts.push((format!("ppt/notesSlides/notesSlide{notes_idx}.xml"), notes_slide_xml(notes, sn).into_bytes()));
            parts.push((
                format!("ppt/notesSlides/_rels/notesSlide{notes_idx}.xml.rels"),
                rels_xml(&[
                    ("rId1".into(), "notesMaster".into(), "../notesMasters/notesMaster1.xml".into()),
                    ("rId2".into(), "slide".into(), format!("../slides/slide{sn}.xml")),
                ]).into_bytes(),
            ));
        }

        let sld_xml = format!(
            "{}<p:sld {PRES_NAMES}><p:cSld>{ground}<p:spTree>{NONE_GRP}{tree}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>",
            xml::DECL
        );
        parts.push((format!("ppt/slides/slide{sn}.xml"), sld_xml.into_bytes()));
        parts.push((format!("ppt/slides/_rels/slide{sn}.xml.rels"), rels_xml(&s_rels).into_bytes()));
    }

    pres_rels.push((format!("rId{next_pres_rid}"), "theme".into(), "theme/theme1.xml".into()));

    let title = deck
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(String::from)
        .or_else(|| slide_list.first().map(|s| val_text(s, "title")).filter(|s| !s.is_empty()))
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Presentation".into());

    let content_types = format!(
        "{}<Types xmlns=\"{NS_CT}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"{CT_CORE}\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"{CT_PRES}\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"{CT_MASTER}\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"{CT_LAYOUT}\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"{CT_THEME}\"/>{ct_overrides}</Types>",
        xml::DECL
    );
    let root_rels = rels_xml(&[
        ("rId1".into(), "officeDocument".into(), "ppt/presentation.xml".into()),
        ("rId2".into(), "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties".into(), "docProps/core.xml".into()),
    ]);
    let core_xml = format!(
        "{}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        xml::DECL,
        xml::esc(&title)
    );
    // ECMA-376 CT_Presentation order: sldMasterIdLst, notesMasterIdLst, sldIdLst, sldSz, notesSz.
    let pres_xml = format!(
        "{}<p:presentation {PRES_NAMES}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst>{notes_master_lst}<p:sldIdLst>{sld_id_lst}</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>",
        xml::DECL,
        emu(SLIDE_W),
        emu(SLIDE_H)
    );
    let title_ph = draw_box(&BoxItem { at: Rect { x: 56.0, y: 40.0, w: 848.0, h: 64.0 }, text: vec!["Title".into()], size: 34.0, bold: true, italic: false, color: pal.text.clone(), points: false, fill: String::new(), align: "l", valign: "t", pic: None, cells: vec![], role: "title" }, 2, "", &pal);
    let body_ph = draw_box(&BoxItem { at: Rect { x: 56.0, y: 130.0, w: 848.0, h: 350.0 }, text: vec!["Text".into()], size: 22.0, bold: false, italic: false, color: pal.text.clone(), points: true, fill: String::new(), align: "l", valign: "t", pic: None, cells: vec![], role: "body" }, 3, "", &pal);
    let lvl = |sz: usize, b: usize| {
        format!("<a:lvl1pPr><a:buNone/><a:defRPr sz=\"{sz}\" b=\"{b}\">{}<a:latin typeface=\"{FONT_FACE}\"/></a:defRPr></a:lvl1pPr>", fill_xml(&pal.text))
    };
    let (bg1, tx1, bg2, tx2) = if pal.light { ("lt1", "dk1", "lt2", "dk2") } else { ("dk1", "lt1", "dk2", "lt2") };
    let master_xml = format!(
        "{}<p:sldMaster {PRES_NAMES}><p:cSld>{ground}<p:spTree>{NONE_GRP}{title_ph}{body_ph}</p:spTree></p:cSld><p:clrMap bg1=\"{bg1}\" tx1=\"{tx1}\" bg2=\"{bg2}\" tx2=\"{tx2}\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle>{}</p:titleStyle><p:bodyStyle>{}</p:bodyStyle><p:otherStyle/></p:txStyles></p:sldMaster>",
        xml::DECL,
        lvl(3400, 1),
        lvl(2200, 0)
    );
    let layout_xml = format!(
        "{}<p:sldLayout {PRES_NAMES} type=\"obj\"><p:cSld name=\"Title and Content\"><p:spTree>{NONE_GRP}{title_ph}{body_ph}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>",
        xml::DECL
    );

    parts.push(("[Content_Types].xml".into(), content_types.into_bytes()));
    parts.push(("_rels/.rels".into(), root_rels.into_bytes()));
    parts.push(("docProps/core.xml".into(), core_xml.into_bytes()));
    parts.push(("ppt/presentation.xml".into(), pres_xml.into_bytes()));
    parts.push(("ppt/_rels/presentation.xml.rels".into(), rels_xml(&pres_rels).into_bytes()));
    parts.push(("ppt/slideMasters/slideMaster1.xml".into(), master_xml.into_bytes()));
    parts.push(("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), rels_xml(&[("rId1".into(), "slideLayout".into(), "../slideLayouts/slideLayout1.xml".into()), ("rId2".into(), "theme".into(), "../theme/theme1.xml".into())]).into_bytes()));
    parts.push(("ppt/slideLayouts/slideLayout1.xml".into(), layout_xml.into_bytes()));
    parts.push(("ppt/slideLayouts/_rels/slideLayout1.xml.rels".into(), rels_xml(&[("rId1".into(), "slideMaster".into(), "../slideMasters/slideMaster1.xml".into())]).into_bytes()));
    parts.push(("ppt/theme/theme1.xml".into(), theme_xml(&pal).into_bytes()));

    let bytes = zip::pack(&parts);
    save_new(path, &bytes)?;

    let mut summary = format!("Created {} with {n} slide{}, {pic_count} picture{}", path.display(), if n == 1 { "" } else { "s" }, if pic_count == 1 { "" } else { "s" });
    if any_notes {
        summary.push_str(&format!(", {notes_idx} with notes"));
    }
    summary.push('.');
    if !warnings.is_empty() {
        summary.push(' ');
        summary.push_str(&warnings.join(" "));
    }
    Ok(summary)
}
