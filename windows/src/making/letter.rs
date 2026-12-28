//! Creates and edits Word (.docx) files as ECMA-376 WordprocessingML.
use crate::making::{save_new, xml, zip};
use crate::text;
use serde_json::Value;
use std::path::Path;

const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_PACK_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const CT_DOC: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const CT_STYLES: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
const CT_FOOTER: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const DOC_NAMES: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const PAGE_WIDTH_DXA: usize = 9638; // A4 width inside 2cm margins (11906 - 2*1134)

enum Block {
    Title(String),
    Head(usize, String),
    Line(String, bool),
    Gap,
    Point(String),
    Number(String, String),
    Table(Vec<Vec<String>>),
    Rule,
    Page,
}

fn parse_blocks(s: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let flush = |out: &mut Vec<Block>, rows: &mut Vec<Vec<String>>| {
        if !rows.is_empty() {
            let max_cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let full: Vec<Vec<String>> = rows
                .drain(..)
                .map(|mut r| {
                    r.resize(max_cols, String::new());
                    r
                })
                .collect();
            out.push(Block::Table(full));
        }
    };
    for raw in s.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        let t = raw.trim();
        if t.starts_with('|') && t.len() > 1 {
            let inner = t.strip_prefix('|').unwrap_or(t);
            let inner = inner.strip_suffix('|').unwrap_or(inner);
            let cells: Vec<String> = inner
                .replace("\\|", "\x01")
                .split('|')
                .map(|c| c.replace('\x01', "|").trim().to_string())
                .collect();
            let is_sep = !cells.is_empty() && cells.iter().all(|c| text::has(c, r"^:?-{2,}:?$"));
            if !is_sep {
                rows.push(cells);
            }
            continue;
        }
        flush(&mut out, &mut rows);
        if t.is_empty() {
            out.push(Block::Gap);
        } else if text::has(t, r"^={3,}$") {
            out.push(Block::Page);
        } else if text::has(t, r"^(?:-{3,}|\*{3,}|_{3,})$") {
            out.push(Block::Rule);
        } else if let Some(g) = text::groups(t, r"^(#{1,6})\s+(.+?)\s*#*$") {
            let level = g[1].len();
            if level == 1 {
                out.push(Block::Title(g[2].clone()));
            } else {
                out.push(Block::Head(level.min(3), g[2].clone()));
            }
        } else if let Some(g) = text::groups(t, r"^[-*•]\s+(.+)$") {
            out.push(Block::Point(g[1].clone()));
        } else if let Some(g) = text::groups(t, r"^(\d{1,3}[.)])\s+(.+)$") {
            out.push(Block::Number(g[1].clone(), g[2].clone()));
        } else if let Some(g) = text::groups(t, r"^>>\s*(.+)$") {
            out.push(Block::Line(g[1].clone(), true));
        } else {
            out.push(Block::Line(t.to_string(), false));
        }
    }
    flush(&mut out, &mut rows);
    out
}

/// Parses inline `***bold italic***`, `**bold**`, `*italic*`, `` `code` ``, `[text](url)`.
fn inline_spans(s: &str, base_bold: bool, base_italic: bool) -> Vec<(String, bool, bool)> {
    let clean = text::swap(s, r"\[([^\]]+)\]\((https?://[^)]+)\)", "$1 ($2)");
    let clean = text::swap(&clean, r"`([^`]+)`", "$1");
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut bold = base_bold;
    let mut italic = base_italic;
    let b = clean.as_bytes();
    let mut i = 0;
    let flush = |out: &mut Vec<(String, bool, bool)>, buf: &mut String, bo: bool, it: bool| {
        if !buf.is_empty() {
            out.push((std::mem::take(buf), bo, it));
        }
    };
    while i < b.len() {
        if b[i] == b'*' {
            if b.get(i..i + 3) == Some(b"***") && (bold != base_bold && italic != base_italic || clean[i + 3..].contains("***")) {
                flush(&mut out, &mut buf, bold, italic);
                bold = !bold;
                italic = !italic;
                i += 3;
                continue;
            }
            if b.get(i..i + 2) == Some(b"**") && (bold != base_bold || clean[i + 2..].contains("**")) {
                flush(&mut out, &mut buf, bold, italic);
                bold = !bold;
                i += 2;
                continue;
            }
            if b[i] == b'*' {
                let prev_space = i == 0 || b[i - 1].is_ascii_whitespace();
                let next_space = b.get(i + 1).is_none_or(|c| c.is_ascii_whitespace());
                let closing = italic != base_italic && !prev_space;
                let opening = italic == base_italic && !next_space && clean[i + 1..].contains('*');
                if closing || opening {
                    flush(&mut out, &mut buf, bold, italic);
                    italic = !italic;
                    i += 1;
                    continue;
                }
            }
        }
        let ch = clean[i..].chars().next().unwrap();
        buf.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut out, &mut buf, bold, italic);
    out
}

fn runs_xml(s: &str, base_bold: bool, size: usize, color: &str) -> String {
    let mut out = String::new();
    for (seg, b, it) in inline_spans(s, base_bold, false) {
        let mut rpr = format!("<w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\"/>");
        if b {
            rpr.push_str("<w:b/><w:bCs/>");
        }
        if it {
            rpr.push_str("<w:i/><w:iCs/>");
        }
        rpr.push_str(&format!("<w:color w:val=\"{color}\"/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/>"));
        out.push_str(&format!("<w:r><w:rPr>{rpr}</w:rPr>"));
        for (ti, part) in seg.split('\t').enumerate() {
            if ti > 0 {
                out.push_str("<w:tab/>");
            }
            if !part.is_empty() {
                out.push_str(&format!("<w:t xml:space=\"preserve\">{}</w:t>", xml::esc(part)));
            }
        }
        out.push_str("</w:r>");
    }
    out
}

fn para_xml(runs: &str, style: &str, before: usize, after: usize, right: bool, keep_next: bool, tabs: bool, ind_point: bool, rule: bool) -> String {
    // ECMA-376 CT_PPr order: pStyle, keepNext, pBdr, tabs, spacing, ind, jc.
    let mut ppr = String::new();
    if !style.is_empty() {
        ppr.push_str(&format!("<w:pStyle w:val=\"{style}\"/>"));
    }
    if keep_next {
        ppr.push_str("<w:keepNext/>");
    }
    if rule {
        ppr.push_str("<w:pBdr><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"1\" w:color=\"9AA3B0\"/></w:pBdr>");
    }
    if tabs {
        ppr.push_str("<w:tabs><w:tab w:val=\"left\" w:pos=\"400\"/></w:tabs>");
    }
    ppr.push_str(&format!("<w:spacing w:before=\"{before}\" w:after=\"{after}\" w:line=\"276\" w:lineRule=\"auto\"/>"));
    if ind_point {
        ppr.push_str("<w:ind w:left=\"400\" w:hanging=\"280\"/>");
    }
    if right {
        ppr.push_str("<w:jc w:val=\"right\"/>");
    }
    format!("<w:p><w:pPr>{ppr}</w:pPr>{runs}</w:p>")
}

fn is_amount(s: &str) -> bool {
    let bare = s.replace("**", "").replace('*', "");
    text::has(&bare, r"^\s*(?:(?:Rs\.?|INR|EUR|USD|GBP)\s*)?[-−+₹$€£]?\s*(?:Rs\.?\s*)?\d[\d,. ]*\s*(?:%|[a-zA-Z€]{1,3})?\s*$")
}

fn table_xml(rows: &[Vec<String>]) -> String {
    let ncols = rows[0].len();
    let weights: Vec<f64> = (0..ncols)
        .map(|j| {
            let max_len = rows.iter().map(|r| r[j].replace("**", "").replace('*', "").chars().count()).max().unwrap_or(7);
            max_len.clamp(7, 46) as f64
        })
        .collect();
    let sum: f64 = weights.iter().sum();
    let mut widths: Vec<usize> = weights.iter().map(|w| ((w / sum) * PAGE_WIDTH_DXA as f64).round().max(300.0) as usize).collect();
    let total_w: usize = widths.iter().sum();
    if total_w != PAGE_WIDTH_DXA && !widths.is_empty() {
        let diff = PAGE_WIDTH_DXA as isize - total_w as isize;
        let last = widths.len() - 1;
        widths[last] = (widths[last] as isize + diff).max(300) as usize;
    }
    let total_w: usize = widths.iter().sum();
    let right_align: Vec<bool> = (0..ncols)
        .map(|j| {
            let vals: Vec<&str> = rows.iter().skip(1).map(|r| r[j].trim()).filter(|s| !s.is_empty()).collect();
            !vals.is_empty() && vals.iter().all(|v| is_amount(v))
        })
        .collect();
    let edge = |side: &str, sz: usize, color: &str| {
        format!("<w:{side} w:val=\"single\" w:sz=\"{sz}\" w:space=\"0\" w:color=\"{color}\"/>")
    };
    let mut x = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{total_w}\" w:type=\"dxa\"/><w:tblBorders>{}{}{}</w:tblBorders><w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:top w:w=\"60\" w:type=\"dxa\"/><w:left w:w=\"100\" w:type=\"dxa\"/><w:bottom w:w=\"60\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>",
        edge("top", 4, "9AA3B0"),
        edge("bottom", 4, "9AA3B0"),
        edge("insideH", 4, "D8DCE3")
    );
    for w in &widths {
        x.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
    }
    x.push_str("</w:tblGrid>");
    for (i, r) in rows.iter().enumerate() {
        let first_non_empty = r.iter().find(|c| !c.trim().is_empty()).map(String::as_str).unwrap_or("");
        let is_total = is_total(first_non_empty);
        let hdr = if i == 0 { "<w:tblHeader/>" } else { "" };
        x.push_str(&format!("<w:tr><w:trPr><w:cantSplit/>{hdr}</w:trPr>"));
        for (j, cell) in r.iter().enumerate() {
            let shd = if i == 0 { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EEF1F5\"/>" } else { "" };
            let p = para_xml(&runs_xml(cell, i == 0 || is_total, 20, "1B1F27"), "", 0, 0, right_align[j], false, false, false, false);
            x.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>{shd}<w:vAlign w:val=\"center\"/></w:tcPr>{p}</w:tc>", widths[j]));
        }
        x.push_str("</w:tr>");
    }
    x.push_str("</w:tbl>");
    x.push_str(&para_xml("", "", 0, 60, false, false, false, false, false));
    x
}

fn footer_xml() -> String {
    let rpr = "<w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\"/><w:color w:val=\"6B7280\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr>";
    let field = |instr: &str| {
        format!(
            "<w:r>{rpr}<w:fldChar w:fldCharType=\"begin\"/></w:r><w:r>{rpr}<w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r><w:r>{rpr}<w:fldChar w:fldCharType=\"separate\"/></w:r><w:r>{rpr}<w:t>1</w:t></w:r><w:r>{rpr}<w:fldChar w:fldCharType=\"end\"/></w:r>"
        )
    };
    format!(
        "{}<w:ftr {DOC_NAMES}><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r>{rpr}<w:t xml:space=\"preserve\">Page </w:t></w:r>{}<w:r>{rpr}<w:t xml:space=\"preserve\"> of </w:t></w:r>{}</w:p></w:ftr>",
        xml::DECL,
        field("PAGE"),
        field("NUMPAGES")
    )
}

fn styles_xml() -> String {
    let style = |id: &str, name: &str, size: usize, bold: bool, level: Option<usize>| {
        let ppr = match level {
            Some(l) => format!("<w:pPr><w:keepNext/><w:outlineLvl w:val=\"{l}\"/></w:pPr>"),
            None => String::new(),
        };
        let b = if bold { "<w:b/><w:bCs/>" } else { "" };
        format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>{ppr}<w:rPr>{b}<w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr></w:style>")
    };
    format!(
        "{}<w:styles {DOC_NAMES}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault/></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{}{}{}{}{}</w:styles>",
        xml::DECL,
        style("Title", "Title", 40, true, None),
        style("Heading1", "heading 1", 26, true, Some(0)),
        style("Heading2", "heading 2", 24, true, Some(1)),
        style("Heading3", "heading 3", 22, true, Some(2)),
        style("Point", "List Paragraph", 22, false, None)
    )
}

/// The same document as a page, to be printed. Looks as the Word file does.
pub fn page(t: &str) -> String {
    let words = |t: &str| {
        inline_spans(t, false, false).into_iter().map(|(s, b, i)| {
            let s = xml::esc(&s);
            let s = if i { format!("<i>{s}</i>") } else { s };
            if b { format!("<b>{s}</b>") } else { s }
        }).collect::<String>()
    };
    let mut x = String::new();
    let mut had_room = true;
    for b in parse_blocks(t) {
        x += &match &b {
            Block::Title(t) => format!("<h1>{}</h1>", words(t)),
            Block::Head(n, t) => format!("<h{n}>{}</h{n}>", words(t)),
            Block::Line(t, right) => format!("<p{}>{}</p>", if *right { " class=r" } else { "" }, words(t)),
            Block::Gap if had_room => String::new(),
            Block::Gap => "<p>&nbsp;</p>".into(),
            Block::Point(t) => format!("<div class=l><span>•</span><p>{}</p></div>", words(t)),
            Block::Number(n, t) => format!("<div class=l><span>{n}</span><p>{}</p></div>", words(t)),
            Block::Rule => "<hr>".into(),
            Block::Page => "<div class=n></div>".into(),
            Block::Table(rows) => {
                let right: Vec<bool> = (0..rows[0].len()).map(|j| {
                    let l: Vec<&str> = rows.iter().skip(1).map(|r| r[j].trim()).filter(|s| !s.is_empty()).collect();
                    !l.is_empty() && l.iter().all(|v| is_amount(v))
                }).collect();
                let row = |i: usize, r: &Vec<String>| {
                    let sum = r.iter().find(|c| !c.trim().is_empty()).is_some_and(|c| is_total(c));
                    let cells: String = r.iter().enumerate().map(|(j, c)| {
                        let k = if i == 0 { "th" } else { "td" };
                        format!("<{k}{}>{}</{k}>", if right[j] { " class=r" } else { "" }, if sum { format!("<b>{}</b>", words(c)) } else { words(c) })
                    }).collect();
                    format!("<tr>{cells}</tr>")
                };
                format!("<table><thead>{}</thead><tbody>{}</tbody></table>", row(0, &rows[0]), rows.iter().enumerate().skip(1).map(|(i, r)| row(i, r)).collect::<String>())
            }
        };
        had_room = !matches!(b, Block::Line(..) | Block::Point(_) | Block::Number(..) | Block::Rule);
    }
    let title = text::groups(t, r"(?m)^#\s+(.+?)\s*#*$").map_or(String::new(), |g| xml::esc(&g[1].replace('*', "")));
    format!("<!doctype html><meta charset=utf-8><title>{title}</title><style>*{{margin:0;padding:0;box-sizing:border-box}}body{{font:11pt/1.25 Arial,Helvetica,'Segoe UI','Nirmala UI',sans-serif;color:#1b1f27;overflow-wrap:anywhere}}p{{margin-bottom:3pt;white-space:pre-wrap}}h1{{font-size:20pt;margin-bottom:8pt}}h2{{font-size:13pt;margin:12pt 0 5pt}}h3{{font-size:12pt;margin:9pt 0 5pt}}h1,h2,h3{{break-after:avoid;line-height:1.2}}.r{{text-align:right}}.l{{display:flex;padding-left:6pt}}.l span{{min-width:16pt;padding-right:4pt}}hr{{border:0;border-top:.5pt solid #9aa3b0;margin:6pt 0}}.n{{break-after:page}}table{{width:100%;border-collapse:collapse;font-size:10pt;margin:2pt 0 9pt;border-top:.5pt solid #9aa3b0;border-bottom:.5pt solid #9aa3b0}}th,td{{padding:3pt 5pt;text-align:left;border-bottom:.5pt solid #d8dce3}}th.r,td.r{{text-align:right;white-space:nowrap}}th{{background:#eef1f5}}tr{{break-inside:avoid}}</style>{x}")
}
fn is_total(c: &str) -> bool {
    text::has(c, r"^\**\s*(?:grand\s+|sub)?total\b") && !text::has(c, r"^\**\s*sub")
}

/// Creates a new .docx file at `path`. Refuses to overwrite an existing file.
pub fn letter(path: &Path, doc: &Value) -> Result<String, String> {
    if path.exists() {
        return Err(format!("{} already exists. Choose a different name.", path.display()));
    }
    let body_text = match doc {
        Value::String(s) => s.as_str(),
        Value::Object(m) => m.get("text").and_then(Value::as_str).unwrap_or(""),
        _ => "",
    };
    if body_text.trim().is_empty() {
        return Err("Give the text of the document.".into());
    }
    let page_numbers = doc.get("page_numbers").and_then(Value::as_bool).unwrap_or(true);
    let blocks = parse_blocks(body_text);
    let title = doc
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(String::from)
        .or_else(|| {
            blocks.iter().find_map(|b| match b {
                Block::Title(t) => Some(t.replace("**", "").replace('*', "")),
                _ => None,
            })
        })
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Document".into());

    let mut body = String::new();
    let mut had_room = true;
    for b in &blocks {
        match b {
            Block::Title(t) => {
                body.push_str(&para_xml(&runs_xml(t, true, 40, "1B1F27"), "Title", 0, 160, false, false, false, false, false));
                had_room = true;
            }
            Block::Head(level, t) => {
                let (style, sz, before) = match level {
                    2 => ("Heading1", 26, 240),
                    _ => ("Heading2", 24, 180),
                };
                body.push_str(&para_xml(&runs_xml(t, true, sz, "1B1F27"), style, before, 100, false, true, false, false, false));
                had_room = true;
            }
            Block::Line(t, right) => {
                body.push_str(&para_xml(&runs_xml(t, false, 22, "1B1F27"), "", 0, 60, *right, false, false, false, false));
                had_room = false;
            }
            Block::Gap => {
                if !had_room {
                    body.push_str(&para_xml("", "", 0, 0, false, false, false, false, false));
                }
                had_room = true;
            }
            Block::Point(t) => {
                body.push_str(&para_xml(&runs_xml(&format!("•\t{t}"), false, 22, "1B1F27"), "Point", 0, 60, false, false, true, true, false));
                had_room = false;
            }
            Block::Number(n, t) => {
                body.push_str(&para_xml(&runs_xml(&format!("{n}\t{t}"), false, 22, "1B1F27"), "Point", 0, 60, false, false, true, true, false));
                had_room = false;
            }
            Block::Table(rows) => {
                body.push_str(&table_xml(rows));
                had_room = true;
            }
            Block::Rule => {
                body.push_str(&para_xml("", "", 60, 120, false, false, false, false, true));
                had_room = false;
            }
            Block::Page => {
                body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
                had_room = true;
            }
        }
    }

    let footer_ref = if page_numbers { "<w:footerReference w:type=\"default\" r:id=\"rId2\"/>" } else { "" };
    let sect = format!(
        "<w:sectPr>{footer_ref}<w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"600\" w:footer=\"600\" w:gutter=\"0\"/></w:sectPr>"
    );
    let doc_xml = format!("{}<w:document {DOC_NAMES}><w:body>{body}{sect}</w:body></w:document>", xml::DECL);
    let footer_ct = if page_numbers { format!("<Override PartName=\"/word/footer1.xml\" ContentType=\"{CT_FOOTER}\"/>") } else { String::new() };
    let content_types = format!(
        "{}<Types xmlns=\"{NS_CT}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"{CT_CORE}\"/><Override PartName=\"/word/document.xml\" ContentType=\"{CT_DOC}\"/><Override PartName=\"/word/styles.xml\" ContentType=\"{CT_STYLES}\"/>{footer_ct}</Types>",
        xml::DECL
    );
    let root_rels = format!(
        "{}<Relationships xmlns=\"{NS_PACK_REL}\"><Relationship Id=\"rId1\" Type=\"{NS_R}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>",
        xml::DECL
    );
    let footer_rel = if page_numbers { format!("<Relationship Id=\"rId2\" Type=\"{NS_R}/footer\" Target=\"footer1.xml\"/>") } else { String::new() };
    let doc_rels = format!(
        "{}<Relationships xmlns=\"{NS_PACK_REL}\"><Relationship Id=\"rId1\" Type=\"{NS_R}/styles\" Target=\"styles.xml\"/>{footer_rel}</Relationships>",
        xml::DECL
    );
    let core_xml = format!(
        "{}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        xml::DECL,
        xml::esc(&title)
    );

    let mut parts = vec![
        ("[Content_Types].xml".into(), content_types.into_bytes()),
        ("_rels/.rels".into(), root_rels.into_bytes()),
        ("docProps/core.xml".into(), core_xml.into_bytes()),
        ("word/document.xml".into(), doc_xml.into_bytes()),
        ("word/styles.xml".into(), styles_xml().into_bytes()),
        ("word/_rels/document.xml.rels".into(), doc_rels.into_bytes()),
    ];
    if page_numbers {
        parts.push(("word/footer1.xml".into(), footer_xml().into_bytes()));
    }
    let bytes = zip::pack(&parts);
    save_new(path, &bytes)?;
    Ok(format!("Created {} ({} blocks{}).", path.display(), blocks.len(), if page_numbers { ", with page numbers" } else { "" }))
}

// --- Editing existing .docx files across split runs ---

/// Normalizes smart quotes, dashes, and NBSP 1-for-1 for matching.
fn even_chars(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| match c {
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            '–' | '—' | '−' => '-',
            '\u{00A0}' | '\u{202F}' => ' ',
            _ => c,
        })
        .collect()
}

fn is_word_text_part(name: &str) -> bool {
    let Some(f) = name.strip_prefix("word/") else { return false };
    if f.contains('/') || !f.ends_with(".xml") {
        return false;
    }
    matches!(f, "document.xml" | "footnotes.xml" | "endnotes.xml")
        || (f.starts_with("header") && f["header".len()..f.len() - 4].chars().all(|c| c.is_ascii_digit()))
        || (f.starts_with("footer") && f["footer".len()..f.len() - 4].chars().all(|c| c.is_ascii_digit()))
}

struct WtSpan {
    /// Byte span in the XML string for the whole `<w:t ...>...</w:t>` or `<w:t/>`
    start: usize,
    end: usize,
    tag_name: String,
    chars: Vec<char>,
    touched: bool,
}

/// Replaces `old` with `new` inside every paragraph, even when split across multiple runs.
/// A paragraph that holds a text box keeps its own words apart from the words in the box, and
/// a tab or a line break inside a paragraph is never read as if the words touched.
fn replace_in_xml(xml_s: &str, old: &str, new_s: &str) -> (String, usize) {
    let want = even_chars(old);
    if want.is_empty() {
        return (xml_s.to_string(), 0);
    }
    let new_chars: Vec<char> = new_s.chars().collect();
    let toks = xml::scan(xml_s);
    // One open paragraph: its stretches of touching text, and whether it is the old-Word copy of a box.
    let mut open: Vec<(Vec<Vec<WtSpan>>, bool)> = Vec::new();
    let mut copies = 0usize;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut count = 0usize;
    let mut k = 0;
    while k < toks.len() {
        match &toks[k] {
            xml::Tok::Start { name, empty, start, end, .. } => match xml::local_name(name) {
                "Fallback" if !*empty => copies += 1,
                "p" if !*empty && matches!(*name, "w:p" | "p") => open.push((vec![Vec::new()], copies > 0)),
                "tab" | "br" | "cr" | "noBreakHyphen" | "sym" | "ptab" => {
                    if let Some((parts, _)) = open.last_mut() {
                        parts.push(Vec::new());
                    }
                }
                "t" if !*empty && matches!(*name, "w:t" | "t") => {
                    // Only plain text that fills the element. Anything else in it (CDATA, a comment)
                    // is left alone and nothing is matched across it.
                    let (body, close) = match (toks.get(k + 1), toks.get(k + 2)) {
                        (Some(xml::Tok::End { name: n, start: s, end: e }), _) if s == end && n == name => (Some(""), *e),
                        (Some(xml::Tok::Text { start: a, end: b }), Some(xml::Tok::End { name: n, start: s, end: e })) if a == end && s == b && n == name => {
                            (Some(&xml_s[*a..*b]), *e)
                        }
                        _ => (None, 0),
                    };
                    if let Some((parts, _)) = open.last_mut() {
                        match body {
                            Some(t) => {
                                let span = WtSpan { start: *start, end: close, tag_name: (*name).to_string(), chars: xml::unesc(t).chars().collect(), touched: false };
                                if let Some(l) = parts.last_mut() {
                                    l.push(span);
                                }
                            }
                            None => parts.push(Vec::new()),
                        }
                    }
                }
                _ => {}
            },
            xml::Tok::End { name, .. } => match xml::local_name(name) {
                "Fallback" => copies = copies.saturating_sub(1),
                "p" if matches!(*name, "w:p" | "p") => {
                    if let Some((parts, copy)) = open.pop() {
                        for part in parts {
                            let n = replace_in_spans(part, &want, &new_chars, &mut edits);
                            if !copy {
                                count += n;
                            }
                        }
                    }
                }
                _ => {}
            },
            xml::Tok::Text { .. } => {}
        }
        k += 1;
    }
    if edits.is_empty() {
        return (xml_s.to_string(), 0);
    }
    edits.sort_by_key(|(s, _, _)| *s);
    let mut out = String::with_capacity(xml_s.len() + 256);
    let mut at = 0;
    for (s, e, rep) in &edits {
        out.push_str(&xml_s[at..*s]);
        out.push_str(rep);
        at = *e;
    }
    out.push_str(&xml_s[at..]);
    (out, count.max(1))
}

/// Replaces in one stretch of touching text. The new words take the look of the first run they replace.
fn replace_in_spans(mut spans: Vec<WtSpan>, want: &[char], new: &[char], edits: &mut Vec<(usize, usize, String)>) -> usize {
    let flat: String = spans.iter().flat_map(|w| w.chars.iter()).collect();
    let norm = even_chars(&flat);
    let mut spots = Vec::new();
    let mut i = 0;
    while i + want.len() <= norm.len() {
        if norm[i..i + want.len()] == *want {
            spots.push(i);
            i += want.len();
        } else {
            i += 1;
        }
    }
    // Last one first, so the places of the earlier ones stay right.
    for &at in spots.iter().rev() {
        let (mut from, mut left, mut placed, mut offset) = (at, want.len(), false, 0usize);
        for w in &mut spans {
            let len = w.chars.len();
            if left > 0 && from < offset + len {
                let here = from - offset;
                let take = left.min(len - here);
                let rep = if placed { &[][..] } else { new };
                w.chars.splice(here..here + take, rep.iter().copied());
                w.touched = true;
                placed = true;
                from += take;
                left -= take;
            }
            offset += len;
        }
    }
    for w in spans.into_iter().filter(|w| w.touched) {
        let s: String = w.chars.into_iter().collect();
        let tag = &w.tag_name;
        let head = format!("<{tag} xml:space=\"preserve\">");
        let foot = format!("</{tag}>");
        let line = tag.strip_suffix('t').map(|p| format!("{foot}<{p}br/>{head}")).unwrap_or_default();
        let body = s.split('\n').map(|l| xml::esc(l.trim_end_matches('\r'))).collect::<Vec<_>>().join(&line);
        edits.push((w.start, w.end, format!("{head}{body}{foot}")));
    }
    spots.len()
}

/// Replaces each `(old, new)` pair in a .docx across split runs, keeping the first run's formatting.
pub fn change_letter(bytes: &[u8], pairs: &[(String, String)]) -> Result<(Vec<u8>, Vec<usize>), String> {
    let mut parts = zip::unpack(bytes)?;
    if parts.iter().any(|(n, _)| n.to_ascii_lowercase().ends_with("vbaproject.bin")) {
        return Err("This Word file has macros (.docm), so I left it unchanged to avoid breaking them.".into());
    }
    if !parts.iter().any(|(n, _)| n == "word/document.xml") {
        return Err("This isn't a valid Word file.".into());
    }
    let target_indices: Vec<usize> = parts
        .iter()
        .enumerate()
        .filter(|(_, (n, _))| is_word_text_part(n))
        .map(|(i, _)| i)
        .collect();
    let mut texts: Vec<(usize, String, bool)> = Vec::new();
    for idx in target_indices {
        let s = String::from_utf8(parts[idx].1.clone()).map_err(|_| "I can't read the text in that Word file.")?;
        texts.push((idx, s, false));
    }
    let mut counts = Vec::with_capacity(pairs.len());
    for (old, new_s) in pairs {
        if old.is_empty() {
            counts.push(0);
            continue;
        }
        let mut hits = 0usize;
        for (_, txt, dirty) in &mut texts {
            let (next, n) = replace_in_xml(txt, old, new_s);
            if n > 0 {
                *txt = next;
                *dirty = true;
                hits += n;
            }
        }
        counts.push(hits);
    }
    for (idx, txt, dirty) in texts {
        if dirty {
            parts[idx].1 = txt.into_bytes();
        }
    }
    Ok((zip::pack(&parts), counts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_around_a_text_box_are_replaced_too() {
        let x = "<w:p><w:r><w:t>old one</w:t></w:r><w:r><mc:Choice><w:txbxContent><w:p><w:r><w:t>in old box</w:t></w:r></w:p></w:txbxContent></mc:Choice><mc:Fallback><w:txbxContent><w:p><w:r><w:t>in old box</w:t></w:r></w:p></w:txbxContent></mc:Fallback></w:r><w:r><w:t>last old</w:t></w:r></w:p>";
        let (out, n) = replace_in_xml(x, "old", "new");
        assert_eq!(n, 3, "the copy for old versions of Word isn't counted twice");
        assert!(!out.contains("old"), "{out}");
        assert_eq!(out.matches("new").count(), 4);
        // Words on both sides of the box don't touch the words in it.
        assert_eq!(replace_in_xml(x, "onein", "x").1, 0);
    }

    #[test]
    fn a_line_break_or_a_tab_keeps_words_apart() {
        for gap in ["<w:br/>", "<w:tab/>", "<w:cr/>"] {
            let x = format!("<w:p><w:r><w:t>foo</w:t>{gap}<w:t>bar</w:t></w:r></w:p>");
            assert_eq!(replace_in_xml(&x, "foobar", "x"), (x.clone(), 0));
            assert_eq!(replace_in_xml(&x, "bar", "x").1, 1);
        }
        let split = "<w:p><w:r><w:t>foo</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bar</w:t></w:r></w:p>";
        let (out, n) = replace_in_xml(split, "foobar", "x");
        assert_eq!((n, out.contains(">x<"), out.contains("bar")), (1, true, false));
    }

    #[test]
    fn text_he_cannot_read_plainly_is_never_lost() {
        let x = "<w:p><w:r><w:t><![CDATA[keep me]]></w:t></w:r><w:r><w:t>a<!--c-->b</w:t></w:r><w:r><w:t>old</w:t></w:r></w:p>";
        let (out, n) = replace_in_xml(x, "old", "new");
        assert_eq!(n, 1);
        assert_eq!(out, x.replace("<w:t>old<", "<w:t xml:space=\"preserve\">new<"));
    }

    #[test]
    fn a_new_line_in_the_new_words_is_a_line_break() {
        let (out, _) = replace_in_xml("<w:p><w:r><w:t>old</w:t></w:r></w:p>", "old", "a & b\nc");
        assert_eq!(out, "<w:p><w:r><w:t xml:space=\"preserve\">a &amp; b</w:t><w:br/><w:t xml:space=\"preserve\">c</w:t></w:r></w:p>");
    }
}
