use std::fmt::Write;

pub fn render(text: &str, color: u32, plain: bool) -> Vec<u8> {
    let mut r = String::from(r"{\rtf1\ansi\uc1{\fonttbl{\f0 Segoe UI;}{\f1 Consolas;}}{\colortbl;");
    let _ = write!(
        r,
        r"\red{}\green{}\blue{};",
        color & 255,
        color >> 8 & 255,
        color >> 16 & 255
    );
    r.push_str(r"}\cf1\f0\fs23\sa80 ");
    let mut block = false;
    for raw in text.lines() {
        let mut line = raw;
        if !plain && line.starts_with("\x60\x60\x60") {
            block = !block;
            continue;
        }
        r.push('{');
        if block {
            r.push_str(r"\f1\fs21 ")
        }
        if !block && !plain && (line.starts_with("- ") || line.starts_with("* ")) {
            line = &line[2..];
            r.push_str(r"\li330\fi-330\tx330\bullet\tab ");
        }
        let mut bold = false;
        let mut code = false;
        while !line.is_empty() {
            if !plain && !block {
                if !code && line.starts_with("**") {
                    bold = !bold;
                    r.push_str(if bold { r"\b " } else { r"\b0 " });
                    line = &line[2..];
                    continue;
                }
                if line.starts_with('\x60') {
                    code = !code;
                    r.push_str(if code { r"\f1 " } else { r"\f0 " });
                    line = &line[1..];
                    continue;
                }
            }
            let Some(c) = line.chars().next() else { break };
            line = &line[c.len_utf8()..];
            match c {
                '{' | '}' | '\\' => {
                    r.push('\\');
                    r.push(c)
                }
                '\t' => r.push_str(r"\tab "),
                ' '..='~' => r.push(c),
                _ => {
                    for u in c.encode_utf16(&mut [0; 2]) {
                        let _ = write!(r, "\\u{}?", *u as i16);
                    }
                }
            }
        }
        r.push_str(r"}\par ");
    }
    r.push_str("}\0");
    r.into_bytes()
}
#[test]
fn questions_keep_their_marks() {
    let text = "**ok**\n- {x}\\cmd";
    let plain = String::from_utf8(render(text, 0xf0ecea, true)).unwrap();
    assert!(plain.contains("**ok**") && plain.contains(r"- \{x\}\\cmd"));
    let rich = String::from_utf8(render(text, 0x2d221a, false)).unwrap();
    assert!(rich.contains(r"\b ok\b0") && rich.contains(r"\bullet"));
}

#[test]
fn bullet_stop_and_system_color() {
    let rtf = String::from_utf8(render("- hello", 0x123456, false)).unwrap();
    assert!(rtf.contains(r"\red86\green52\blue18;"));
    assert!(rtf.contains(r"\tx330\bullet\tab hello"));
}
