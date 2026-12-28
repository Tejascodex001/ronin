//! Small XML helpers: escaping, control-char cleanup, and span-preserving token scanning.

pub const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// True when `c` is legal in XML 1.0.
#[inline]
pub fn valid_xml_char(c: char) -> bool {
    matches!(c as u32, 0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

pub fn strip_ctrl(s: &str) -> String {
    s.chars().filter(|&c| valid_xml_char(c)).collect()
}

/// Escapes text or attribute values while dropping illegal XML 1.0 control characters.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if valid_xml_char(c) => out.push(c),
            _ => {}
        }
    }
    out
}

/// Escapes text for single-line contexts (attributes, slide text runs).
pub fn esc_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\r' | '\n' | '\t' => out.push(' '),
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if valid_xml_char(c) => out.push(c),
            _ => {}
        }
    }
    out
}

/// Unescapes standard XML entities and numeric character references.
pub fn unesc(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push_str(rest.get(amp..).unwrap_or(""));
            return out;
        };
        let ent = &after[..semi];
        match ent {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                if let Some(c) = u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32) {
                    out.push(c);
                } else {
                    out.push('&');
                    out.push_str(ent);
                    out.push(';');
                }
            }
            _ if ent.starts_with('#') => {
                if let Some(c) = ent[1..].parse::<u32>().ok().and_then(char::from_u32) {
                    out.push(c);
                } else {
                    out.push('&');
                    out.push_str(ent);
                    out.push(';');
                }
            }
            _ => {
                out.push('&');
                out.push_str(ent);
                out.push(';');
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}

/// Strips a namespace prefix (`w:p` -> `p`).
pub fn local_name(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

#[derive(Debug, Clone)]
pub enum Tok<'a> {
    Start { name: &'a str, attrs: &'a str, empty: bool, start: usize, end: usize },
    End { name: &'a str, start: usize, end: usize },
    Text { start: usize, end: usize },
}

fn find_tag_end(s: &str, from: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = from;
    let mut quote = 0u8;
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == quote {
                quote = 0;
            }
        } else if c == b'"' || c == b'\'' {
            quote = c;
        } else if c == b'>' {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

/// Tokenizes XML into start/end/text spans without allocating DOM trees.
pub fn scan(xml: &str) -> Vec<Tok<'_>> {
    let mut toks = Vec::new();
    let b = xml.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let Some(rel) = xml[i..].find('<') else {
            toks.push(Tok::Text { start: i, end: b.len() });
            break;
        };
        let lt = i + rel;
        if lt > i {
            toks.push(Tok::Text { start: i, end: lt });
        }
        let rest = &xml[lt..];
        if rest.starts_with("<!--") {
            i = rest.find("-->").map_or(b.len(), |k| lt + k + 3);
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            i = rest.find("]]>").map_or(b.len(), |k| lt + k + 3);
            continue;
        }
        if rest.starts_with("<?") {
            i = rest.find("?>").map_or(b.len(), |k| lt + k + 2);
            continue;
        }
        if rest.starts_with("<!") {
            i = find_tag_end(xml, lt + 2).unwrap_or(b.len());
            continue;
        }
        let Some(end) = find_tag_end(xml, lt + 1) else {
            break;
        };
        let inner = &xml[lt + 1..end - 1];
        if let Some(stripped) = inner.strip_prefix('/') {
            let name = stripped.trim_end();
            toks.push(Tok::End { name, start: lt, end });
        } else {
            let (body, empty) = match inner.strip_suffix('/') {
                Some(x) => (x, true),
                None => (inner, false),
            };
            let split = body.find(|c: char| c.is_ascii_whitespace()).unwrap_or(body.len());
            let name = &body[..split];
            let attrs = body[split..].trim();
            toks.push(Tok::Start { name, attrs, empty, start: lt, end });
        }
        i = end;
    }
    toks
}

/// Parses XML attributes as `(name, raw_value)` spans (with value unescaped).
pub fn attrs_list(attrs: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    let b = attrs.as_bytes();
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let ns = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' {
            i += 1;
        }
        if i == ns {
            break;
        }
        let name = &attrs[ns..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let q = b[i];
        if q != b'"' && q != b'\'' {
            let vs = i;
            while i < b.len() && !b[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push((name.to_string(), unesc(&attrs[vs..i])));
        } else {
            i += 1;
            let vs = i;
            while i < b.len() && b[i] != q {
                i += 1;
            }
            out.push((name.to_string(), unesc(&attrs[vs..i])));
            if i < b.len() {
                i += 1;
            }
        }
    }
    out
}

/// Looks up an attribute by exact name, or local name if `want` has no `:`.
pub fn attr(attrs: &str, want: &str) -> Option<String> {
    let list = attrs_list(attrs);
    if want.contains(':') {
        list.into_iter().find(|(k, _)| k == want).map(|(_, v)| v)
    } else {
        list.iter()
            .find(|(k, _)| k == want)
            .or_else(|| list.iter().find(|(k, _)| local_name(k) == want))
            .map(|(_, v)| v.clone())
    }
}

/// Returns attribute value matching exact name (does not conflate `r:id` with `id`).
pub fn attr_exact(attrs: &str, want: &str) -> Option<String> {
    attrs_list(attrs).into_iter().find(|(k, _)| k == want).map(|(_, v)| v)
}

/// Updates or inserts an attribute on an opening (or self-closing) XML tag.
pub fn set_attr(tag: &str, name: &str, val: &str) -> String {
    let Some(gt) = tag.rfind('>') else { return tag.to_string() };
    let empty = tag[..gt].ends_with('/');
    let inner_end = if empty { gt - 1 } else { gt };
    let inner = &tag[1..inner_end];
    let split = inner.find(|c: char| c.is_ascii_whitespace()).unwrap_or(inner.len());
    let elem = &inner[..split];
    let mut list = attrs_list(inner[split..].trim());
    let mut found = false;
    for (k, v) in &mut list {
        if k == name {
            *v = val.to_string();
            found = true;
            break;
        }
    }
    if !found {
        list.push((name.to_string(), val.to_string()));
    }
    let mut out = String::with_capacity(tag.len() + val.len() + name.len() + 8);
    out.push('<');
    out.push_str(elem);
    for (k, v) in list {
        out.push(' ');
        out.push_str(&k);
        out.push_str("=\"");
        out.push_str(&esc(&v));
        out.push('"');
    }
    if empty {
        out.push('/');
    }
    out.push('>');
    out
}

/// Removes an attribute by exact name from an opening tag.
pub fn remove_attr(tag: &str, name: &str) -> String {
    let Some(gt) = tag.rfind('>') else { return tag.to_string() };
    let empty = tag[..gt].ends_with('/');
    let inner_end = if empty { gt - 1 } else { gt };
    let inner = &tag[1..inner_end];
    let split = inner.find(|c: char| c.is_ascii_whitespace()).unwrap_or(inner.len());
    let elem = &inner[..split];
    let list: Vec<_> = attrs_list(inner[split..].trim())
        .into_iter()
        .filter(|(k, _)| k != name)
        .collect();
    let mut out = String::with_capacity(tag.len());
    out.push('<');
    out.push_str(elem);
    for (k, v) in list {
        out.push(' ');
        out.push_str(&k);
        out.push_str("=\"");
        out.push_str(&esc(&v));
        out.push('"');
    }
    if empty {
        out.push('/');
    }
    out.push('>');
    out
}

/// Finds the byte span `(start, end)` of the first element with matching local name inside `xml`.
pub fn find_elem(xml: &str, want: &str) -> Option<(usize, usize)> {
    let toks = scan(xml);
    let mut depth = 0usize;
    let mut start = None;
    for t in toks {
        match t {
            Tok::Start { name, empty, start: s, end: e, .. } => {
                if start.is_none() && local_name(name) == want {
                    if empty {
                        return Some((s, e));
                    }
                    start = Some(s);
                    depth = 1;
                } else if start.is_some() && !empty {
                    depth += 1;
                }
            }
            Tok::End { end: e, .. } => {
                if let Some(st) = start {
                    depth -= 1;
                    if depth == 0 {
                        return Some((st, e));
                    }
                }
            }
            _ => {}
        }
    }
    None
}
