//! Creates and updates Office files (.xlsx, .docx, .pptx) directly as zip + XML.
mod letter;
mod sheet;
mod slides;
mod xml;
mod zip;

use std::io::Write;
use std::path::Path;

pub use letter::{change_letter, letter, page};
pub use sheet::{change_sheet, sheet};
pub use slides::slides;
#[cfg(test)]
pub(crate) use zip::{pack, unpack};

/// Writes bytes to a temporary file beside `path`, then renames. Never overwrites an existing file.
pub(crate) fn save_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if path.exists() {
        return Err(format!("{} already exists. Choose a different name.", path.display()));
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("Couldn't create the folder: {e}"))?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut tmp = None;
    for n in 1..1000 {
        let cand = path.with_file_name(format!(".{name}.ronin-{n}.tmp"));
        match std::fs::File::create_new(&cand) {
            Ok(f) => {
                tmp = Some((cand, f));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Couldn't save {}: {e}", path.display())),
        }
    }
    let (cand, mut file) = tmp.ok_or_else(|| format!("Couldn't create a temporary file beside {}.", path.display()))?;
    let res = file.write_all(bytes).and_then(|_| file.sync_all()).and_then(|_| {
        drop(file);
        if path.exists() {
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "file already exists"));
        }
        std::fs::rename(&cand, path)
    });
    if let Err(e) = res {
        let _ = std::fs::remove_file(&cand);
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            return Err(format!("{} already exists. Choose a different name.", path.display()));
        }
        return Err(format!("Couldn't save {}: {e}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn tmp_dir() -> std::path::PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("ronin-making-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn part_text(bytes: &[u8], name: &str) -> String {
        let parts = unpack(bytes).unwrap();
        let (_, data) = parts.into_iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("missing {name}"));
        String::from_utf8(data).unwrap()
    }

    fn make_tiny_png() -> Vec<u8> {
        let mut out = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n'];
        let mut chunk = |typ: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(typ);
            out.extend_from_slice(data);
            let mut hasher = crc32fast::Hasher::new();
            hasher.update(typ);
            hasher.update(data);
            out.extend_from_slice(&hasher.finalize().to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&2u32.to_be_bytes());
        ihdr.extend_from_slice(&2u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        let raw = [0u8, 255, 0, 0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 0];
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
        enc.write_all(&raw).unwrap();
        chunk(b"IDAT", &enc.finish().unwrap());
        chunk(b"IEND", &[]);
        out
    }

    fn make_tiny_jpeg() -> Vec<u8> {
        // Minimal valid JPEG SOI + SOF0 (4x3) + EOI for header dimension checks.
        vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x03, 0x00, 0x04, 0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]
    }

    #[test]
    fn zip_roundtrip_and_bomb_guards() {
        let parts = vec![
            ("a.txt".to_string(), b"hello world".to_vec()),
            ("dir/b.xml".to_string(), b"<x>".repeat(500)),
        ];
        let z = pack(&parts);
        let got = unpack(&z).unwrap();
        assert_eq!(got, parts);

        // Path traversal rejected
        let bad = pack(&[("../evil.txt".into(), b"x".to_vec())]);
        assert!(unpack(&bad).is_err());

        // Encrypted flag rejected
        let mut enc = z.clone();
        let cd_pos = enc.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        enc[cd_pos + 8] |= 1;
        assert!(unpack(&enc).is_err());

        // Corrupt CRC rejected
        let mut bad_crc = z.clone();
        let cd_pos = bad_crc.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        bad_crc[cd_pos + 16] ^= 0xFF;
        assert!(unpack(&bad_crc).is_err());

        // Duplicate entry rejected
        let dup = pack(&[("a.txt".into(), b"1".to_vec()), ("a.txt".into(), b"2".to_vec())]);
        assert!(unpack(&dup).is_err());

        // Over 8192 entries rejected
        let mut eocd = [0u8; 22];
        eocd[..4].copy_from_slice(b"PK\x05\x06");
        eocd[8..10].copy_from_slice(&8193u16.to_le_bytes());
        eocd[10..12].copy_from_slice(&8193u16.to_le_bytes());
        assert!(unpack(&eocd).is_err());

        // Over 200 MB declared unpacked size rejected before allocation
        let mut c = [0u8; 46];
        c[..4].copy_from_slice(b"PK\x01\x02");
        c[24..28].copy_from_slice(&(201u32 * 1024 * 1024).to_le_bytes());
        c[28] = 1;
        let mut bomb = c.to_vec();
        bomb.push(b'a');
        let mut e = [0u8; 22];
        e[..4].copy_from_slice(b"PK\x05\x06");
        e[8..10].copy_from_slice(&1u16.to_le_bytes());
        e[10..12].copy_from_slice(&1u16.to_le_bytes());
        e[12..16].copy_from_slice(&(bomb.len() as u32).to_le_bytes());
        bomb.extend_from_slice(&e);
        assert!(unpack(&bomb).is_err());

        // Lying deflate bomb (small declared plain, huge actual stream) rejected
        let huge = vec![0u8; 100_000];
        let mut def = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        def.write_all(&huge).unwrap();
        let comp = def.finish().unwrap();
        let mut l = [0u8; 30];
        l[..4].copy_from_slice(b"PK\x03\x04");
        l[8] = 8;
        l[18..22].copy_from_slice(&(comp.len() as u32).to_le_bytes());
        l[22..26].copy_from_slice(&10u32.to_le_bytes());
        l[26] = 1;
        let mut c2 = [0u8; 46];
        c2[..4].copy_from_slice(b"PK\x01\x02");
        c2[8..28].copy_from_slice(&l[6..26]);
        c2[28] = 1;
        let mut e2 = [0u8; 22];
        e2[..4].copy_from_slice(b"PK\x05\x06");
        e2[8] = 1;
        e2[10] = 1;
        e2[12] = 47;
        e2[16..20].copy_from_slice(&((31 + comp.len()) as u32).to_le_bytes());
        let lie = [&l[..], b"x", &comp, &c2, b"x", &e2].concat();
        assert!(unpack(&lie).is_err());
    }

    #[test]
    fn sheet_make_and_change_preserves_parts_and_recalcs() {
        let dir = tmp_dir();
        let p = dir.join("sales.xlsx");
        let spec = json!([
            {
                "name": "Bad:Name/With*Chars?AndVeryLongSuffixThatExceeds31",
                "rows": [
                    ["Item", "Price", "Rate", "Date", "Done"],
                    ["Apple", 12.5, 0.15, "2026-01-15", true],
                    ["Banana", 7.25, 0.25, "2026-01-16", false],
                    ["Total", "=SUM(B2:B3)", "=AVERAGE(C2:C3)", "", ""]
                ],
                "formats": { "B": "money", "C": "percent" },
                "freeze": true,
                "chart": { "type": "bar", "title": "Prices", "labels": "A2:A3", "values": "B2:B3" }
            },
            {
                "name": "Summary",
                "rows": "Metric,Value\nGrand Total,='Bad Name With Chars AndVeryLong'!B4\n"
            }
        ]);
        let msg = sheet(&p, &spec).unwrap();
        assert!(msg.contains("2 sheets"), "{msg}");
        // Refuse overwrite
        assert!(sheet(&p, &spec).is_err());

        let orig = std::fs::read(&p).unwrap();
        let wb = part_text(&orig, "xl/workbook.xml");
        assert!(wb.contains("fullCalcOnLoad=\"1\""));
        assert!(!wb.contains("Bad:Name"));
        let ws1 = part_text(&orig, "xl/worksheets/sheet1.xml");
        assert!(ws1.contains("state=\"frozen\""));
        assert!(ws1.contains("<f>SUM(B2:B3)</f>"));
        assert!(ws1.contains("t=\"b\""));
        assert!(part_text(&orig, "xl/charts/chart1.xml").contains("barChart"));

        // Inject a fake cached value + calcChain + extra untouched picture part, then verify change_sheet!
        let mut parts = unpack(&orig).unwrap();
        let dummy_png = make_tiny_png();
        parts.push(("xl/media/logo.png".into(), dummy_png.clone()));
        parts.push(("xl/calcChain.xml".into(), b"<calcChain/>".to_vec()));
        if let Some((_, d)) = parts.iter_mut().find(|(n, _)| n == "xl/worksheets/sheet1.xml") {
            let s = String::from_utf8(d.clone()).unwrap().replace("<f>SUM(B2:B3)</f>", "<f>SUM(B2:B3)</f><v>19.75</v>");
            *d = s.into_bytes();
        }
        if let Some((_, d)) = parts.iter_mut().find(|(n, _)| n == "[Content_Types].xml") {
            let s = String::from_utf8(d.clone()).unwrap().replace("</Types>", "<Override PartName=\"/xl/calcChain.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml\"/></Types>");
            *d = s.into_bytes();
        }
        if let Some((_, d)) = parts.iter_mut().find(|(n, _)| n == "xl/_rels/workbook.xml.rels") {
            let s = String::from_utf8(d.clone()).unwrap().replace("</Relationships>", "<Relationship Id=\"rId99\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain\" Target=\"calcChain.xml\"/></Relationships>");
            *d = s.into_bytes();
        }
        let with_extras = pack(&parts);
        let styles_before = part_text(&with_extras, "xl/styles.xml");
        let chart_before = part_text(&with_extras, "xl/charts/chart1.xml");

        let (changed, cmsg) = change_sheet(&with_extras, &json!({
            "changes": [
                { "cells": [{ "cell": "B2", "value": 99.5 }] },
                { "add_rows": [["Cherry", 5.0, 0.1, "2026-01-17", true]] },
                { "add_sheet": { "name": "Notes", "rows": [["Note"], ["Hello\x00World"]] } }
            ]
        })).unwrap();
        assert!(cmsg.contains("added sheet"), "{cmsg}");
        let new_parts = unpack(&changed).unwrap();
        assert!(!new_parts.iter().any(|(n, _)| n == "xl/calcChain.xml"));
        assert!(!part_text(&changed, "[Content_Types].xml").contains("calcChain"));
        assert!(!part_text(&changed, "xl/_rels/workbook.xml.rels").contains("calcChain"));
        assert_eq!(new_parts.iter().find(|(n, _)| n == "xl/media/logo.png").unwrap().1, dummy_png);
        assert_eq!(part_text(&changed, "xl/styles.xml"), styles_before);
        assert_eq!(part_text(&changed, "xl/charts/chart1.xml"), chart_before);
        let ws1_after = part_text(&changed, "xl/worksheets/sheet1.xml");
        assert!(ws1_after.contains("99.5"));
        assert!(!ws1_after.contains("<v>19.75</v>"), "stale cached formula value must be dropped");
        assert!(ws1_after.contains("Cherry"));
        let notes = part_text(&changed, "xl/worksheets/sheet3.xml");
        assert!(notes.contains("HelloWorld") && !notes.contains('\x00'));

        // Macros refused
        let mut macro_parts = unpack(&orig).unwrap();
        macro_parts.push(("xl/vbaProject.bin".into(), b"vba".to_vec()));
        let err = change_sheet(&pack(&macro_parts), &json!({"cells":[{"cell":"A1","value":"x"}]})).unwrap_err();
        assert!(err.to_lowercase().contains("macro"), "{err}");

        // Unsafe formulas refused
        assert!(sheet(&dir.join("bad.xlsx"), &json!({"rows": "=WEBSERVICE(\"http://x\")"})).is_err());

        // Hostile row limit
        let too_many = vec!["x"; 100_005].join("\n");
        assert!(sheet(&dir.join("big.xlsx"), &json!({"rows": too_many})).is_err());

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn letter_make_and_change_split_runs() {
        let dir = tmp_dir();
        let p = dir.join("invoice.docx");
        let text = "# Invoice\n>> Date: 2026-01-15\n\nDear **Client Name**, this is *important* and ***both***.\n\n- First item\n- Second item\n1. Step one\n\n---\n\n| Item | Amount |\n|---|---|\n| Work | $100.00 |\n| Total | $100.00 |\n\n===\n## Page Two\nThanks & <regards>!\n";
        let msg = letter(&p, &json!({ "text": text, "page_numbers": true })).unwrap();
        assert!(msg.contains("page numbers"), "{msg}");
        assert!(letter(&p, &json!({ "text": "x" })).is_err());

        let bytes = std::fs::read(&p).unwrap();
        let doc = part_text(&bytes, "word/document.xml");
        assert!(doc.contains("<w:b/>") && doc.contains("<w:i/>"));
        assert!(doc.contains("w:type=\"page\""));
        assert!(doc.contains("<w:footerReference"));
        assert!(part_text(&bytes, "word/footer1.xml").contains("PAGE"));

        // Inject split runs across different formatting to verify change_letter keeps first run style.
        let mut parts = unpack(&bytes).unwrap();
        let custom_doc = doc.replace(
            "Thanks &amp; &lt;regards&gt;!",
            "Hello </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">Wor</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">ld!",
        );
        if let Some((_, d)) = parts.iter_mut().find(|(n, _)| n == "word/document.xml") {
            *d = custom_doc.into_bytes();
        }
        let split_bytes = pack(&parts);
        let (updated, counts) = change_letter(&split_bytes, &[
            ("Hello World!".into(), "Hi Universe!".into()),
            ("Client Name".into(), "Ada Lovelace".into()),
            ("NotPresent".into(), "X".into()),
        ]).unwrap();
        assert_eq!(counts, vec![1, 1, 0]);
        let after = part_text(&updated, "word/document.xml");
        assert!(after.contains("Hi Universe!"));
        assert!(after.contains("Ada Lovelace"));
        assert!(!after.contains("Wor</w:t>"));
        // First run's styling stays untouched (bold stays only on second run, which is now empty).
        assert!(after.contains("<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\"></w:t></w:r>"));

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn slides_all_layouts_and_limits() {
        let dir = tmp_dir();
        let png = dir.join("pic.png");
        let jpg = dir.join("pic.jpg");
        std::fs::write(&png, make_tiny_png()).unwrap();
        std::fs::write(&jpg, make_tiny_jpeg()).unwrap();

        let p = dir.join("deck.pptx");
        let deck = json!({
            "look": "dark",
            "slides": [
                { "title": "Ronin Deck", "text": "Subtitle line", "notes": "Welcome everyone." },
                { "title": "Bullets", "text": "- First point\n- Second point\n- Third very long point that wraps cleanly inside its text box without overflowing any edge" },
                { "title": "Compare", "left_title": "Before", "left": "Manual work\nSlow", "right_title": "After", "right": "Automated\nFast" },
                { "quote": "Simplicity is the ultimate sophistication.", "author": "Leonardo da Vinci", "notes": "Pause here." },
                { "title": "Growth", "number": "805 km", "label": "Total distance", "picture": png.to_string_lossy() },
                { "title": "Data", "table": "City | Pop\nParis | 2.1M\nTokyo | 14M", "chart": "Q1: 10\nQ2: 25" },
                { "title": "Full photo", "picture": jpg.to_string_lossy() }
            ]
        });
        let msg = slides(&p, &deck).unwrap();
        assert!(msg.contains("7 slides") && msg.contains("2 pictures") && msg.contains("2 with notes"), "{msg}");
        assert!(slides(&p, &deck).is_err());

        let bytes = std::fs::read(&p).unwrap();
        assert!(part_text(&bytes, "ppt/presentation.xml").contains("cx=\"12192000\" cy=\"6858000\""));
        assert!(part_text(&bytes, "ppt/notesSlides/notesSlide1.xml").contains("Welcome everyone."));
        assert!(part_text(&bytes, "ppt/notesSlides/notesSlide2.xml").contains("Pause here."));

        // Limit > 200 slides refused
        let too_many = serde_json::Value::Array(vec![json!({"title": "x"}); 201]);
        assert!(slides(&dir.join("many.pptx"), &too_many).is_err());

        std::fs::remove_dir_all(dir).unwrap();
    }
}
