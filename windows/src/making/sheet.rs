//! Creates and edits Excel (.xlsx) workbooks as ECMA-376 SpreadsheetML.
use crate::making::{save_new, xml, zip};
use crate::text;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

const MAX_ROWS: usize = 100_000;
const MAX_COLS: usize = 16_384;
const MAX_ROW_IDX: usize = 1_048_576;

const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_PACK_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const NS_XDR: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const NS_DRAW: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const CT_SHEET_MAIN: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml";
const CT_WORKSHEET: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
const CT_STYLES: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml";
const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
const CT_DRAWING: &str = "application/vnd.openxmlformats-officedocument.drawing+xml";
const CT_CHART: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const CT_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";

/// Excel cell reference like "C12" -> (col 0-based, row 1-based).
pub(crate) fn spot(s: &str) -> Option<(usize, usize)> {
    let clean = s.trim().replace('$', "").to_ascii_uppercase();
    let split = clean.bytes().position(|b| b.is_ascii_digit())?;
    if split == 0 || split > 3 {
        return None;
    }
    let (col_s, row_s) = clean.split_at(split);
    if !col_s.bytes().all(|b| b.is_ascii_uppercase()) || !row_s.bytes().all(|b| b.is_ascii_digit()) || row_s.starts_with('0') {
        return None;
    }
    let row: usize = row_s.parse().ok()?;
    if row == 0 || row > MAX_ROW_IDX {
        return None;
    }
    let col = col_idx(col_s);
    (col < MAX_COLS).then_some((col, row))
}

fn col_idx(letters: &str) -> usize {
    let mut n = 0usize;
    for b in letters.bytes() {
        if !b.is_ascii_uppercase() || n > 20_000 {
            break;
        }
        n = n * 26 + (b - b'A') as usize + 1;
    }
    n.saturating_sub(1)
}

pub(crate) fn col_letters(col_zero: usize) -> String {
    let mut n = col_zero + 1;
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn cell_ref(col: usize, row: usize) -> String {
    format!("{}{row}", col_letters(col))
}

/// Sanitizes a sheet name to Excel rules: <=31 chars, no []:*?/\, no outer quotes, unique.
fn clean_sheet_name(raw: &str, used: &mut HashSet<String>, fallback_idx: usize) -> String {
    let mut s: String = raw
        .chars()
        .filter(|&c| xml::valid_xml_char(c))
        .map(|c| match c {
            '[' | ']' | ':' | '*' | '?' | '/' | '\\' => ' ',
            _ => c,
        })
        .collect();
    s = s.trim().trim_matches('\'').trim().to_string();
    if s.is_empty() {
        s = format!("Sheet{fallback_idx}");
    }
    if s.eq_ignore_ascii_case("history") {
        s.push_str(" 1");
    }
    let base: String = s.chars().take(31).collect::<String>().trim_end_matches('\'').to_string();
    let base = if base.is_empty() { format!("Sheet{fallback_idx}") } else { base };
    if used.insert(base.to_lowercase()) {
        return base;
    }
    for n in 2..1000 {
        let suffix = format!(" {n}");
        let keep = 31usize.saturating_sub(suffix.chars().count());
        let cand = format!("{}{suffix}", base.chars().take(keep).collect::<String>().trim_end());
        if used.insert(cand.to_lowercase()) {
            return cand;
        }
    }
    base
}

/// Formulas that fetch from the web, run something or read another file.
fn unsafe_formula(f: &str) -> bool {
    text::has(
        f,
        r"\||\[|\b(?:WEBSERVICE|HYPERLINK|IMAGE|STOCKHISTORY|TRANSLATE|DETECTLANGUAGE|COPILOT|LABS\.GENERATIVEAI|PY|IMPORT\w*|CALL|EXEC|REGISTER(?:\.ID)?|RTD|DDE\w*|CUBE\w+)\s*\(|_xll\.|_xldudf",
    )
}

/// Functions newer than Excel 2007. In the file they need a prefix, or Excel shows #NAME?.
const NEWER: &[&str] = &[
    "ACOT", "ACOTH", "AGGREGATE", "ARABIC", "ARRAYTOTEXT", "BASE", "BETA.DIST", "BETA.INV", "BINOM.DIST",
    "BINOM.DIST.RANGE", "BINOM.INV", "BITAND", "BITLSHIFT", "BITOR", "BITRSHIFT", "BITXOR", "CEILING.MATH",
    "CEILING.PRECISE", "CHISQ.DIST", "CHISQ.DIST.RT", "CHISQ.INV", "CHISQ.INV.RT", "CHISQ.TEST", "COMBINA", "CONCAT",
    "CONFIDENCE.NORM", "CONFIDENCE.T", "COT", "COTH", "COVARIANCE.P", "COVARIANCE.S", "CSC", "CSCH", "DAYS",
    "DECIMAL", "ENCODEURL", "ERF.PRECISE", "ERFC.PRECISE", "EXPON.DIST", "F.DIST", "F.DIST.RT", "F.INV", "F.INV.RT",
    "F.TEST", "FILTERXML", "FLOOR.MATH", "FLOOR.PRECISE", "FORECAST.ETS", "FORECAST.ETS.CONFINT",
    "FORECAST.ETS.SEASONALITY", "FORECAST.ETS.STAT", "FORECAST.LINEAR", "FORMULATEXT", "GAMMA", "GAMMA.DIST",
    "GAMMA.INV", "GAMMALN.PRECISE", "GAUSS", "HYPGEOM.DIST", "IFNA", "IFS", "IMCOSH", "IMCOT", "IMCSC", "IMCSCH",
    "IMSEC", "IMSECH", "IMSINH", "IMTAN", "ISFORMULA", "ISOWEEKNUM", "LOGNORM.DIST", "LOGNORM.INV", "MAXIFS",
    "MINIFS", "MODE.MULT", "MODE.SNGL", "MUNIT", "NEGBINOM.DIST", "NORM.DIST", "NORM.INV", "NORM.S.DIST",
    "NORM.S.INV", "NUMBERVALUE", "PDURATION", "PERCENTILE.EXC", "PERCENTILE.INC", "PERCENTOF", "PERCENTRANK.EXC",
    "PERCENTRANK.INC", "PERMUTATIONA", "PHI", "POISSON.DIST", "QUARTILE.EXC", "QUARTILE.INC", "RANK.AVG", "RANK.EQ",
    "REGEXREPLACE", "REGEXTEST", "RRI", "SEC", "SECH", "SHEET", "SHEETS", "SKEW.P", "STDEV.P", "STDEV.S", "SWITCH",
    "T.DIST", "T.DIST.2T", "T.DIST.RT", "T.INV", "T.INV.2T", "T.TEST", "TEXTAFTER", "TEXTBEFORE", "TEXTJOIN",
    "UNICHAR", "UNICODE", "VALUETOTEXT", "VAR.P", "VAR.S", "WEIBULL.DIST", "XLOOKUP", "XMATCH", "XOR", "Z.TEST",
];

/// Newer ones that give several values at once.
const SPILLS: &[&str] = &[
    "CHOOSECOLS", "CHOOSEROWS", "DROP", "EXPAND", "FILTER", "GROUPBY", "HSTACK", "PIVOTBY", "RANDARRAY",
    "REGEXEXTRACT", "SEQUENCE", "SORT", "SORTBY", "TAKE", "TEXTSPLIT", "TOCOL", "TOROW", "TRIMRANGE", "UNIQUE",
    "VSTACK", "WRAPCOLS", "WRAPROWS",
];

/// A formula the way Excel keeps it in the file, and whether it works on whole lists at once.
fn stored(f: &str) -> Result<(String, bool), String> {
    let up = f.to_ascii_uppercase();
    let b = up.as_bytes();
    let (mut out, mut at, mut lists) = (String::with_capacity(f.len() + 16), 0, false);
    while at < b.len() {
        let c = b[at];
        if c == b'"' || c == b'\'' {
            // Words in quotes and names of sheets stay as they are. A doubled quote just opens the next piece.
            let end = f[at + 1..].find(c as char).map_or(b.len(), |k| at + 2 + k);
            out.push_str(&f[at..end]);
            at = end;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let end = b[at..].iter().position(|c| !(c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_'))).map_or(b.len(), |k| at + k);
            let name = &up[at..end];
            if b.get(end) == Some(&b'(') {
                if matches!(name, "LET" | "LAMBDA" | "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY") {
                    return Err(format!("I can't write {name} into a file yet. Use ordinary formulas instead."));
                }
                if SPILLS.contains(&name) {
                    if at == 0 {
                        return Err(format!("{name} fills several cells by itself, which I can't write into a file. Give each cell its own formula, or put {name} inside one such as COUNTA or SUM."));
                    }
                    lists = true;
                    out.push_str(if matches!(name, "FILTER" | "SORT") { "_xlfn._xlws." } else { "_xlfn." });
                } else if NEWER.contains(&name) {
                    out.push_str("_xlfn.");
                }
            }
            out.push_str(&f[at..end]);
            at = end;
        } else {
            let n = f[at..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&f[at..at + n]);
            at += n;
        }
    }
    Ok((out, lists))
}

/// The formula's part of a cell in the file. `q` puts the file's own prefix before a name.
fn formula_xml(f: &str, cell: &str, q: impl Fn(&str) -> String) -> Result<String, String> {
    let (text, lists) = stored(f)?;
    let kind = if lists { format!(" t=\"array\" ref=\"{cell}\"") } else { String::new() };
    Ok(format!("<{0}{kind}>{1}</{0}>", q("f"), xml::esc(&text)))
}

/// Parses CSV or TSV rows like the Mac app, keeping commas inside `=SUM(A1,A2)` and quotes.
fn parse_table(s: &str) -> Vec<Vec<String>> {
    let trimmed = s.trim_matches(|c| c == '\r' || c == '\n');
    if trimmed.is_empty() {
        return Vec::new();
    }
    let normalized = trimmed.replace("\r\n", "\n").replace('\r', "\n");
    let sep = if normalized.contains('\t') { '\t' } else { ',' };
    let chars: Vec<char> = normalized.chars().collect();
    let mut out = vec![Vec::new()];
    let mut cell = String::new();
    let mut in_quote = false;
    let mut was_quoted = false;
    let mut i = 0;
    let push_cell = |out: &mut Vec<Vec<String>>, cell: &mut String, was_quoted: &mut bool| {
        let v = if *was_quoted { std::mem::take(cell) } else { std::mem::take(cell).trim().to_string() };
        out.last_mut().unwrap().push(v);
        *was_quoted = false;
    };
    while i < chars.len() {
        let c = chars[i];
        if in_quote {
            if c == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    in_quote = false;
                }
            } else {
                cell.push(c);
            }
        } else if c == '"' && cell.trim().is_empty() {
            in_quote = true;
            was_quoted = true;
            cell.clear();
        } else if c == sep && !(cell.trim_start().starts_with('=') && cell.matches('(').count() > cell.matches(')').count()) {
            push_cell(&mut out, &mut cell, &mut was_quoted);
        } else if c == '\n' {
            push_cell(&mut out, &mut cell, &mut was_quoted);
            if out.len() > MAX_ROWS {
                break;
            }
            out.push(Vec::new());
        } else {
            cell.push(c);
        }
        i += 1;
    }
    push_cell(&mut out, &mut cell, &mut was_quoted);
    out
}

/// Howard Hinnant's civil-to-days (days since 1970-01-01).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = m as i64;
    let d = d as i64;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

/// Parses ISO date `YYYY-MM-DD` or `YYYY-MM-DD HH:MM(:SS)` to Excel 1900 serial + has_time.
fn parse_iso_date(s: &str) -> Option<(f64, bool)> {
    let s = s.trim();
    let (date_p, time_p) = match s.split_once([' ', 'T']) {
        Some((d, t)) => (d, Some(t)),
        None => (s, None),
    };
    let mut dp = date_p.split('-');
    let y_s = dp.next()?;
    let m_s = dp.next()?;
    let d_s = dp.next()?;
    if dp.next().is_some() || y_s.len() != 4 || m_s.len() != 2 || d_s.len() != 2 {
        return None;
    }
    let y: i64 = y_s.parse().ok()?;
    let m: u32 = m_s.parse().ok()?;
    let d: u32 = d_s.parse().ok()?;
    if !(1900..=9999).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let dim = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(y) => 29,
        2 => 28,
        _ => return None,
    };
    if d == 0 || d > dim {
        return None;
    }
    let mut serial = (days_from_civil(y, m, d) + 25_569) as f64;
    if y == 1900 && (m == 1 || m == 2) {
        serial -= 1.0; // Excel 1900 fake Feb 29 offset
    }
    if let Some(tp) = time_p {
        let mut t = tp.trim_end_matches('Z').split(':');
        let h: u32 = t.next()?.parse().ok()?;
        let min: u32 = t.next()?.parse().ok()?;
        let sec: f64 = t.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        if t.next().is_some() || h > 23 || min > 59 || !(0.0..60.0).contains(&sec) {
            return None;
        }
        let frac = (h as f64 * 3600.0 + min as f64 * 60.0 + sec) / 86_400.0;
        return Some((serial + frac, true));
    }
    Some((serial, false))
}

fn parse_num_str(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let body = t.strip_prefix('-').unwrap_or(t);
    let (int_p, frac_p) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    if int_p.is_empty() || int_p.len() > 15 || !int_p.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if int_p.len() > 1 && int_p.starts_with('0') {
        return None;
    }
    if let Some(f) = frac_p {
        if f.is_empty() || f.len() > 14 || !f.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    let x: f64 = t.parse().ok()?;
    x.is_finite().then_some(x)
}

#[derive(Clone)]
enum CellVal {
    Empty,
    Num(f64, String),
    Bool(bool),
    Text(String),
    Formula(String),
}

impl CellVal {
    fn formula(body: &str) -> Result<Self, String> {
        if unsafe_formula(body) {
            return Err(format!("I don't write formulas that reach outside the sheet: ={}", text::first(body, 80)));
        }
        stored(body)?;
        Ok(CellVal::Formula(body.to_string()))
    }

    fn from_json(v: &Value) -> Result<(Self, Option<String>), String> {
        match v {
            Value::Null => Ok((CellVal::Empty, None)),
            Value::Bool(b) => Ok((CellVal::Bool(*b), None)),
            Value::Number(n) => {
                let f = n.as_f64().filter(|x| x.is_finite()).ok_or("A number in the sheet is not valid.")?;
                Ok((CellVal::Num(f, fmt_num(f)), None))
            }
            Value::String(s) => Ok((CellVal::from_str_val(s)?, None)),
            Value::Object(m) => {
                let fmt = m.get("format").or_else(|| m.get("fmt")).and_then(Value::as_str).map(String::from);
                if let Some(f) = m.get("formula").and_then(Value::as_str) {
                    let body = f.strip_prefix('=').unwrap_or(f).trim();
                    if body.is_empty() {
                        return Ok((CellVal::Empty, fmt));
                    }
                    return Ok((CellVal::formula(body)?, fmt));
                }
                let inner = m.get("value").unwrap_or(&Value::Null);
                let (val, _) = CellVal::from_json(inner)?;
                Ok((val, fmt))
            }
            Value::Array(_) => Ok((CellVal::Text(v.to_string()), None)),
        }
    }

    fn from_str_val(s: &str) -> Result<Self, String> {
        let t = s.trim();
        if t.is_empty() {
            return Ok(CellVal::Empty);
        }
        if let Some(f) = t.strip_prefix('=') {
            let body = f.trim();
            if !body.is_empty() {
                return CellVal::formula(body);
            }
        }
        if t.eq_ignore_ascii_case("true") {
            return Ok(CellVal::Bool(true));
        }
        if t.eq_ignore_ascii_case("false") {
            return Ok(CellVal::Bool(false));
        }
        if let Some((serial, _)) = parse_iso_date(t) {
            return Ok(CellVal::Num(serial, t.to_string()));
        }
        if let Some(n) = parse_num_str(t) {
            return Ok(CellVal::Num(n, t.to_string()));
        }
        Ok(CellVal::Text(text::first(s, 32_000).to_string()))
    }

    fn display_width(&self) -> usize {
        match self {
            CellVal::Empty => 0,
            CellVal::Num(_, raw) => raw.chars().count().max(6),
            CellVal::Bool(_) => 5,
            CellVal::Text(t) => t.lines().map(|l| l.chars().count()).max().unwrap_or(0),
            CellVal::Formula(_) => 10,
        }
    }
}

fn fmt_num(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        let s = format!("{x}");
        if s.len() > 15 { format!("{x:.12}") } else { s }
    }
}

fn is_date_str(v: &Value) -> Option<bool> {
    v.as_str().and_then(parse_iso_date).map(|(_, has_time)| has_time)
}

/// A format by its plain name: one Excel has built in, or the code for it.
fn format_code(name: &str) -> Result<u32, &str> {
    Err(match name.trim().to_ascii_lowercase().as_str() {
        "" | "general" => return Ok(0),
        "int" | "integer" => return Ok(3),
        "number" | "float" | "decimal" => return Ok(4),
        "percent" | "pct" | "%" => return Ok(10),
        "text" => return Ok(49),
        "money" | "currency" | "usd" | "$" => "$#,##0.00",
        "inr" | "rs" | "rupee" | "₹" => "\"₹\"#,##0.00",
        "eur" | "euro" | "€" => "\"€\"#,##0.00",
        "gbp" | "pound" | "£" => "\"£\"#,##0.00",
        "date" => "yyyy-mm-dd",
        "datetime" => "yyyy-mm-dd hh:mm",
        _ => name.trim(),
    })
}

/// The looks of the cells in a workbook that is already there. New ones are copies of the old
/// with another number format, so fonts, colours and borders stay.
struct Looks {
    xml: String,
    /// One `<xf …>` each, as it stands in the file, with its number format.
    all: Vec<(String, u32)>,
    codes: HashMap<u32, String>,
    old: usize,
    old_codes: HashSet<u32>,
    made: HashMap<(usize, u32), usize>,
}

impl Looks {
    fn open(xml: String) -> Option<Self> {
        let (a, b) = xml::find_elem(&xml, "cellXfs")?;
        let part = &xml[a..b];
        let (mut all, mut depth, mut from) = (Vec::new(), 0usize, 0usize);
        let mut id = 0;
        for t in xml::scan(part) {
            match t {
                xml::Tok::Start { attrs, empty, start, end, .. } => {
                    if depth == 1 {
                        from = start;
                        id = xml::attr_exact(attrs, "numFmtId").and_then(|n| n.parse().ok()).unwrap_or(0);
                        if empty {
                            all.push((part[start..end].to_string(), id));
                        }
                    }
                    depth += usize::from(!empty);
                }
                xml::Tok::End { end, .. } => {
                    depth = depth.saturating_sub(1);
                    if depth == 1 {
                        all.push((part[from..end].to_string(), id));
                    }
                }
                xml::Tok::Text { .. } => {}
            }
        }
        let mut codes = HashMap::new();
        if let Some((a, b)) = xml::find_elem(&xml, "numFmts") {
            for t in xml::scan(&xml[a..b]) {
                if let xml::Tok::Start { attrs, .. } = t {
                    if let (Some(id), Some(code)) = (xml::attr_exact(attrs, "numFmtId").and_then(|n| n.parse().ok()), xml::attr_exact(attrs, "formatCode")) {
                        codes.insert(id, code);
                    }
                }
            }
        }
        let old = all.len();
        (old > 0).then(|| Self { xml, all, old, old_codes: codes.keys().copied().collect(), codes, made: HashMap::new() })
    }

    /// Whether cells with this look already show dates.
    fn shows_dates(&self, look: usize) -> bool {
        let Some((_, id)) = self.all.get(look) else { return false };
        match self.codes.get(id) {
            // Words in quotes and in brackets aren't part of the date: "days", [Red].
            Some(code) => text::has(&text::swap(code, r#""[^"]*"|\\.|\[[^\]]*\]"#, ""), "[ymdhs]"),
            None => matches!(id, 14..=22 | 27..=36 | 45..=47 | 50..=58),
        }
    }

    fn with(&mut self, look: usize, format: &str) -> usize {
        let look = if look < self.all.len() { look } else { 0 };
        let id = match format_code(format) {
            Ok(id) => id,
            Err(code) => match self.codes.iter().find(|(_, c)| *c == code) {
                Some((id, _)) => *id,
                None => {
                    let id = self.codes.keys().max().map_or(164, |m| (m + 1).max(164));
                    self.codes.insert(id, code.to_string());
                    id
                }
            },
        };
        if self.all[look].1 == id {
            return look;
        }
        *self.made.entry((look, id)).or_insert_with(|| {
            let old = &self.all[look].0;
            let cut = xml::scan(old).first().map_or(old.len(), |t| match t {
                xml::Tok::Start { end, .. } => *end,
                _ => old.len(),
            });
            let head = xml::set_attr(&xml::set_attr(&old[..cut], "numFmtId", &id.to_string()), "applyNumberFormat", "1");
            let new = format!("{head}{}", &old[cut..]);
            self.all.iter().position(|(x, _)| *x == new).unwrap_or_else(|| {
                self.all.push((new, id));
                self.all.len() - 1
            })
        })
    }

    /// The file with the new looks in it, or None when there are none.
    fn done(mut self) -> Option<String> {
        if self.all.len() == self.old {
            return None;
        }
        let (a, b) = xml::find_elem(&self.xml, "cellXfs")?;
        let close = a + self.xml[a..b].rfind("</")?;
        let open = a + self.xml[a..b].find('>')? + 1;
        let new: String = self.all[self.old..].iter().map(|(x, _)| x.as_str()).collect();
        self.xml.insert_str(close, &new);
        let head = xml::set_attr(&self.xml[a..open], "count", &self.all.len().to_string());
        let prefix = head.trim_start_matches('<').split_once(':').filter(|(p, _)| !p.contains(' ')).map_or(String::new(), |(p, _)| format!("{p}:"));
        self.xml.replace_range(a..open, &head);
        let mut fresh: Vec<_> = self.codes.iter().filter(|(id, _)| !self.old_codes.contains(id)).collect();
        fresh.sort();
        if !fresh.is_empty() {
            let new: String = fresh.iter().map(|(id, c)| format!("<{prefix}numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", xml::esc(c))).collect();
            match xml::find_elem(&self.xml, "numFmts") {
                Some((a, b)) if self.xml[a..b].contains("</") => {
                    let close = a + self.xml[a..b].rfind("</")?;
                    let open = a + self.xml[a..b].find('>')? + 1;
                    self.xml.insert_str(close, &new);
                    let head = xml::set_attr(&self.xml[a..open], "count", &self.codes.len().to_string());
                    self.xml.replace_range(a..open, &head);
                }
                found => {
                    let whole = format!("<{prefix}numFmts count=\"{}\">{new}</{prefix}numFmts>", fresh.len());
                    match found {
                        Some((a, b)) => self.xml.replace_range(a..b, &whole),
                        None => {
                            let (at, _) = xml::find_elem(&self.xml, "styleSheet")?;
                            let at = at + self.xml[at..].find('>')? + 1;
                            self.xml.insert_str(at, &whole);
                        }
                    }
                }
            }
        }
        Some(self.xml)
    }
}

#[derive(Default)]
struct Styles {
    custom_fmts: Vec<(u32, String)>,
    fmt_map: HashMap<String, u32>,
    /// (num_fmt_id, bold, header) -> xf index
    xfs: Vec<(u32, bool, bool)>,
    xf_map: HashMap<(u32, bool, bool), usize>,
}

impl Styles {
    fn new() -> Self {
        let mut s = Self::default();
        s.add_xf(0, false, false); // 0: Normal
        s.add_xf(0, true, true);   // 1: Bold header
        s
    }

    fn num_fmt_id(&mut self, name: &str) -> u32 {
        let code = match format_code(name) {
            Ok(id) => return id,
            Err(code) => code,
        };
        if let Some(&id) = self.fmt_map.get(code) {
            return id;
        }
        let id = 164 + self.custom_fmts.len() as u32;
        self.custom_fmts.push((id, code.to_string()));
        self.fmt_map.insert(code.to_string(), id);
        id
    }

    fn add_xf(&mut self, num_fmt_id: u32, bold: bool, header: bool) -> usize {
        if let Some(&i) = self.xf_map.get(&(num_fmt_id, bold, header)) {
            return i;
        }
        let i = self.xfs.len();
        self.xfs.push((num_fmt_id, bold, header));
        self.xf_map.insert((num_fmt_id, bold, header), i);
        i
    }

    fn xml(&self) -> String {
        let mut s = String::from(xml::DECL);
        s.push_str(&format!("<styleSheet xmlns=\"{NS_MAIN}\">"));
        if !self.custom_fmts.is_empty() {
            s.push_str(&format!("<numFmts count=\"{}\">", self.custom_fmts.len()));
            for (id, code) in &self.custom_fmts {
                s.push_str(&format!("<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", xml::esc(code)));
            }
            s.push_str("</numFmts>");
        }
        s.push_str("<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>");
        // Fills 0 (none) and 1 (gray125) are required by Excel.
        s.push_str("<fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFEEF1F5\"/><bgColor indexed=\"64\"/></patternFill></fill></fills>");
        s.push_str("<borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border><border><left/><right/><top/><bottom style=\"thin\"><color rgb=\"FF9AA3B0\"/></bottom><diagonal/></border></borders>");
        s.push_str("<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>");
        s.push_str(&format!("<cellXfs count=\"{}\">", self.xfs.len()));
        for &(fmt_id, bold, header) in &self.xfs {
            let font_id = usize::from(bold);
            let fill_id = if header { 2 } else { 0 };
            let border_id = usize::from(header);
            s.push_str(&format!("<xf numFmtId=\"{fmt_id}\" fontId=\"{font_id}\" fillId=\"{fill_id}\" borderId=\"{border_id}\" xfId=\"0\""));
            if fmt_id != 0 {
                s.push_str(" applyNumberFormat=\"1\"");
            }
            if bold {
                s.push_str(" applyFont=\"1\"");
            }
            if header {
                s.push_str(" applyFill=\"1\" applyBorder=\"1\"");
            }
            s.push_str("/>");
        }
        s.push_str("</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>");
        s
    }
}

struct SheetCell {
    val: CellVal,
    style: usize,
}

struct ChartSpec {
    kind: String, // bar, hbar, line, pie
    title: String,
    labels: Option<String>,
    values: Vec<String>,
    at: Option<(usize, usize)>,
}

fn parse_chart(v: &Value) -> Option<ChartSpec> {
    let m = v.as_object()?;
    let raw_kind = m.get("type").or_else(|| m.get("kind")).and_then(Value::as_str).unwrap_or("bar").trim().to_ascii_lowercase();
    let kind = match raw_kind.as_str() {
        "line" | "lines" => "line",
        "pie" | "doughnut" => "pie",
        "hbar" | "horizontal_bar" | "bar_horizontal" => "hbar",
        "bar" | "column" | "col" | "bars" => "bar",
        _ => "bar",
    }.to_string();
    let title = m.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
    let labels = m.get("labels").or_else(|| m.get("categories")).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let mut values = Vec::new();
    match m.get("values").or_else(|| m.get("data")).or_else(|| m.get("series")) {
        Some(Value::String(s)) if !s.trim().is_empty() => values.push(s.trim().to_string()),
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(s) = item.as_str() {
                    if !s.trim().is_empty() {
                        values.push(s.trim().to_string());
                    }
                }
            }
        }
        _ => {}
    }
    let at = m.get("at").and_then(Value::as_str).and_then(spot);
    Some(ChartSpec { kind, title, labels, values, at })
}

fn quote_sheet(name: &str) -> String {
    format!("'{}'", name.replace('\'', "''"))
}

fn parse_range(s: &str) -> Option<((usize, usize), (usize, usize))> {
    let bare = s.rsplit_once('!').map_or(s, |(_, r)| r);
    let (a, b) = bare.split_once(':').unwrap_or((bare, bare));
    let p1 = spot(a)?;
    let p2 = spot(b)?;
    Some(((p1.0.min(p2.0), p1.1.min(p2.1)), (p1.0.max(p2.0), p1.1.max(p2.1))))
}

fn abs_range(c1: usize, r1: usize, c2: usize, r2: usize) -> String {
    format!("${}${}:${}${}", col_letters(c1), r1, col_letters(c2), r2)
}

fn build_chart_xml(
    chart: &ChartSpec,
    sheet_name: &str,
    cells: &HashMap<(usize, usize), SheetCell>,
    max_col: usize,
    max_row: usize,
    has_header: bool,
) -> Option<(String, (usize, usize))> {
    let data_start_row = if has_header && max_row >= 2 { 2 } else { 1 };
    if max_row < data_start_row {
        return None;
    }
    let qname = quote_sheet(sheet_name);
    let cat_range = chart
        .labels
        .as_deref()
        .and_then(parse_range)
        .unwrap_or(((0, data_start_row), (0, max_row)));
    let val_ranges: Vec<((usize, usize), (usize, usize))> = if !chart.values.is_empty() {
        chart.values.iter().filter_map(|s| parse_range(s)).collect()
    } else {
        // Pick numeric columns after the label column.
        let mut found = Vec::new();
        for c in 0..=max_col {
            if c == cat_range.0 .0 && max_col > 0 {
                continue;
            }
            let has_num = (data_start_row..=max_row).any(|r| {
                matches!(cells.get(&(c, r)).map(|x| &x.val), Some(CellVal::Num(..) | CellVal::Formula(_)))
            });
            if has_num {
                found.push(((c, data_start_row), (c, max_row)));
                if chart.kind == "pie" {
                    break;
                }
            }
        }
        found
    };
    if val_ranges.is_empty() {
        return None;
    }
    let colors = ["4FB3BF", "2563EB", "E2A33B", "D9655B", "6FAE6A", "8A78D6"];
    let mut series_xml = String::new();
    for (idx, &((vc1, vr1), (vc2, vr2))) in val_ranges.iter().enumerate() {
        let ser_name = if vr1 > 1 {
            match cells.get(&(vc1, vr1 - 1)).map(|c| &c.val) {
                Some(CellVal::Text(t)) => Some(t.clone()),
                _ => None,
            }
        } else {
            None
        };
        let tx = match ser_name {
            Some(ref n) => format!(
                "<c:tx><c:strRef><c:f>{}!${}${}</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx>",
                xml::esc(&qname),
                col_letters(vc1),
                vr1 - 1,
                xml::esc(n)
            ),
            None => String::new(),
        };
        let col_hex = colors[idx % colors.len()];
        let sp_pr = if chart.kind == "pie" {
            String::new()
        } else if chart.kind == "line" {
            format!("<c:spPr><a:ln w=\"28575\"><a:solidFill><a:srgbClr val=\"{col_hex}\"/></a:solidFill></a:ln></c:spPr>")
        } else {
            format!("<c:spPr><a:solidFill><a:srgbClr val=\"{col_hex}\"/></a:solidFill></c:spPr>")
        };
        // Build category cache
        let ((cc1, cr1), (cc2, cr2)) = cat_range;
        let mut cat_pts = Vec::new();
        for r in cr1..=cr2 {
            for c in cc1..=cc2 {
                let txt = match cells.get(&(c, r)).map(|x| &x.val) {
                    Some(CellVal::Text(t)) => t.clone(),
                    Some(CellVal::Num(_, raw)) => raw.clone(),
                    Some(CellVal::Bool(b)) => if *b { "TRUE".into() } else { "FALSE".into() },
                    _ => String::new(),
                };
                cat_pts.push(txt);
            }
        }
        let mut cat_cache = format!("<c:strCache><c:ptCount val=\"{}\"/>", cat_pts.len());
        for (i, t) in cat_pts.iter().enumerate() {
            cat_cache.push_str(&format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", xml::esc(t)));
        }
        cat_cache.push_str("</c:strCache>");
        // Build value cache (only include if all points are concrete numbers).
        let mut val_pts = Vec::new();
        let mut all_num = true;
        for r in vr1..=vr2 {
            for c in vc1..=vc2 {
                match cells.get(&(c, r)).map(|x| &x.val) {
                    Some(CellVal::Num(n, _)) => val_pts.push(*n),
                    Some(CellVal::Empty) | None => val_pts.push(0.0),
                    _ => {
                        all_num = false;
                        break;
                    }
                }
            }
        }
        let val_cache = if all_num {
            let mut s = format!("<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", val_pts.len());
            for (i, n) in val_pts.iter().enumerate() {
                s.push_str(&format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", fmt_num(*n)));
            }
            s.push_str("</c:numCache>");
            s
        } else {
            String::new()
        };
        let smooth = if chart.kind == "line" { "<c:smooth val=\"0\"/>" } else { "" };
        series_xml.push_str(&format!(
            "<c:ser><c:idx val=\"{idx}\"/><c:order val=\"{idx}\"/>{tx}{sp_pr}<c:cat><c:strRef><c:f>{}!{}</c:f>{cat_cache}</c:strRef></c:cat><c:val><c:numRef><c:f>{}!{}</c:f>{val_cache}</c:numRef></c:val>{smooth}</c:ser>",
            xml::esc(&qname),
            abs_range(cc1, cr1, cc2, cr2),
            xml::esc(&qname),
            abs_range(vc1, vr1, vc2, vr2),
        ));
    }
    let (plot_elem, axes) = match chart.kind.as_str() {
        "pie" => (
            format!("<c:pieChart><c:varyColors val=\"1\"/>{series_xml}</c:pieChart>"),
            String::new(),
        ),
        "line" => (
            format!("<c:lineChart><c:grouping val=\"standard\"/><c:varyColors val=\"0\"/>{series_xml}<c:marker val=\"1\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:lineChart>"),
            "<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"2\"/><c:crosses val=\"autoZero\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"1\"/><c:crosses val=\"autoZero\"/></c:valAx>".to_string(),
        ),
        k => {
            let dir = if k == "hbar" { "bar" } else { "col" };
            let (cat_pos, val_pos) = if k == "hbar" { ("l", "b") } else { ("b", "l") };
            (
                format!("<c:barChart><c:barDir val=\"{dir}\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>{series_xml}<c:gapWidth val=\"150\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>"),
                format!("<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{cat_pos}\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"2\"/><c:crosses val=\"autoZero\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{val_pos}\"/><c:majorGridlines/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"1\"/><c:crosses val=\"autoZero\"/></c:valAx>"),
            )
        }
    };
    let title_xml = if chart.title.is_empty() {
        "<c:autoTitleDeleted val=\"1\"/>".to_string()
    } else {
        format!(
            "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"1400\" b=\"1\"/></a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"1400\" b=\"1\"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>",
            xml::esc_line(&chart.title)
        )
    };
    let chart_xml = format!(
        "{}<c:chartSpace xmlns:c=\"{NS_CHART}\" xmlns:a=\"{NS_DRAW}\" xmlns:r=\"{NS_REL}\"><c:lang val=\"en-US\"/><c:chart>{title_xml}<c:plotArea><c:layout/>{plot_elem}{axes}</c:plotArea><c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/></c:legend><c:plotVisOnly val=\"1\"/></c:chart></c:chartSpace>",
        xml::DECL
    );
    let anchor = chart.at.unwrap_or((max_col + 2, 2));
    Some((chart_xml, anchor))
}

fn drawing_xml(at_col: usize, at_row: usize) -> String {
    let r0 = at_row.saturating_sub(1);
    let c2 = at_col + 9;
    let r2 = r0 + 16;
    format!(
        "{}<xdr:wsDr xmlns:xdr=\"{NS_XDR}\" xmlns:a=\"{NS_DRAW}\" xmlns:r=\"{NS_REL}\"><xdr:twoCellAnchor><xdr:from><xdr:col>{at_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r0}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>{c2}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r2}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"2\" name=\"Chart 1\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{NS_CHART}\"><c:chart xmlns:c=\"{NS_CHART}\" r:id=\"rId1\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>",
        xml::DECL
    )
}

fn theme_xml() -> String {
    format!(
        "{}<a:theme xmlns:a=\"{NS_DRAW}\" name=\"Office\"><a:themeElements><a:clrScheme name=\"Office\"><a:dk1><a:srgbClr val=\"000000\"/></a:dk1><a:lt1><a:srgbClr val=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"1F2937\"/></a:dk2><a:lt2><a:srgbClr val=\"F3F4F6\"/></a:lt2><a:accent1><a:srgbClr val=\"2563EB\"/></a:accent1><a:accent2><a:srgbClr val=\"4FB3BF\"/></a:accent2><a:accent3><a:srgbClr val=\"E2A33B\"/></a:accent3><a:accent4><a:srgbClr val=\"6FAE6A\"/></a:accent4><a:accent5><a:srgbClr val=\"D9655B\"/></a:accent5><a:accent6><a:srgbClr val=\"8A78D6\"/></a:accent6><a:hlink><a:srgbClr val=\"2563EB\"/></a:hlink><a:folHlink><a:srgbClr val=\"6B7280\"/></a:folHlink></a:clrScheme><a:fontScheme name=\"Office\"><a:majorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Office\"><a:fillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>",
        xml::DECL
    )
}

fn col_format_lookup(spec: &Value, col: usize, header_text: &str) -> Option<String> {
    let fmts = spec.get("formats").or_else(|| spec.get("number_formats"))?;
    match fmts {
        Value::Object(m) => {
            let letter = col_letters(col);
            m.get(&letter)
                .or_else(|| m.get(&letter.to_lowercase()))
                .or_else(|| m.get(&col.to_string()))
                .or_else(|| (!header_text.is_empty()).then(|| m.get(header_text)).flatten())
                .and_then(Value::as_str)
                .map(String::from)
        }
        Value::Array(arr) => arr.get(col).and_then(Value::as_str).map(String::from),
        _ => None,
    }
}

fn render_cell_xml(col: usize, row: usize, val: &CellVal, style: usize) -> String {
    let r = cell_ref(col, row);
    let s_attr = if style > 0 { format!(" s=\"{style}\"") } else { String::new() };
    match val {
        CellVal::Empty => {
            if style > 0 { format!("<c r=\"{r}\"{s_attr}/>") } else { String::new() }
        }
        CellVal::Num(n, _) => format!("<c r=\"{r}\"{s_attr}><v>{}</v></c>", fmt_num(*n)),
        CellVal::Bool(b) => format!("<c r=\"{r}\"{s_attr} t=\"b\"><v>{}</v></c>", usize::from(*b)),
        CellVal::Formula(f) => match formula_xml(f, &r, str::to_string) {
            Ok(f) => format!("<c r=\"{r}\"{s_attr}>{f}</c>"),
            Err(_) => String::new(), // Refused earlier, when the cells were read.
        },
        CellVal::Text(t) => format!(
            "<c r=\"{r}\"{s_attr} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            xml::esc(t)
        ),
    }
}

fn build_worksheet_xml(
    cells: &HashMap<(usize, usize), SheetCell>,
    has_header: bool,
    freeze: bool,
    header_row: usize,
    has_drawing: bool,
) -> (String, usize, usize) {
    let mut rows_map: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut col_widths: HashMap<usize, usize> = HashMap::new();
    let (mut max_col, mut max_row) = (0usize, 0usize);
    for (&(c, r), sc) in cells {
        max_col = max_col.max(c);
        max_row = max_row.max(r);
        rows_map.entry(r).or_default().push(c);
        let w = sc.val.display_width() + if has_header && r == header_row { 2 } else { 0 };
        let e = col_widths.entry(c).or_insert(0);
        *e = (*e).max(w);
    }
    let mut row_nums: Vec<usize> = rows_map.keys().copied().collect();
    row_nums.sort_unstable();
    let mut out = String::from(xml::DECL);
    out.push_str(&format!("<worksheet xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\">"));
    let dim_ref = if cells.is_empty() { "A1".to_string() } else { format!("A1:{}", cell_ref(max_col, max_row)) };
    out.push_str(&format!("<dimension ref=\"{dim_ref}\"/>"));
    if freeze && has_header {
        let top_left = format!("A{}", header_row + 1);
        out.push_str(&format!(
            "<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"{header_row}\" topLeftCell=\"{top_left}\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>"
        ));
    } else {
        out.push_str("<sheetViews><sheetView workbookViewId=\"0\"/></sheetViews>");
    }
    out.push_str("<sheetFormatPr defaultRowHeight=\"15\"/>");
    if !cells.is_empty() {
        out.push_str("<cols>");
        for c in 0..=max_col {
            let w = (col_widths.get(&c).copied().unwrap_or(8) + 3).clamp(10, 60);
            out.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{w}\" customWidth=\"1\"/>", c + 1, c + 1));
        }
        out.push_str("</cols>");
    }
    out.push_str("<sheetData>");
    for r in row_nums {
        let cols = rows_map.get_mut(&r).unwrap();
        cols.sort_unstable();
        let mut row_inner = String::new();
        for &c in cols.iter() {
            if let Some(sc) = cells.get(&(c, r)) {
                row_inner.push_str(&render_cell_xml(c, r, &sc.val, sc.style));
            }
        }
        if !row_inner.is_empty() {
            out.push_str(&format!("<row r=\"{r}\">{row_inner}</row>"));
        }
    }
    out.push_str("</sheetData>");
    out.push_str("<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/>");
    if has_drawing {
        out.push_str("<drawing r:id=\"rId1\"/>");
    }
    out.push_str("</worksheet>");
    (out, max_col, max_row)
}

fn collect_sheet_cells(spec: &Value, styles: &mut Styles, total_rows: &mut usize) -> Result<(HashMap<(usize, usize), SheetCell>, bool, bool, usize), String> {
    let at_str = spec.get("at").and_then(Value::as_str).unwrap_or("A1");
    let (at_col, at_row) = spot(if at_str.trim().is_empty() { "A1" } else { at_str })
        .ok_or_else(|| format!("I don't know the cell {at_str}. Example: B7."))?;
    let mut cells: HashMap<(usize, usize), SheetCell> = HashMap::new();
    let mut header_names: HashMap<usize, String> = HashMap::new();
    let mut has_rows = false;
    let explicit_header = spec.get("header").and_then(Value::as_bool);
    let has_header = explicit_header.unwrap_or(at_row == 1);
    let freeze = spec.get("freeze").and_then(Value::as_bool).unwrap_or(has_header);

    match spec.get("rows") {
        Some(Value::String(s)) if !s.trim().is_empty() => {
            has_rows = true;
            let rows = parse_table(s);
            *total_rows += rows.len();
            if *total_rows > MAX_ROWS {
                return Err(format!("That is too many rows (limit {MAX_ROWS})."));
            }
            for (ri, r) in rows.iter().enumerate() {
                let row = at_row + ri;
                if row > MAX_ROW_IDX {
                    return Err("A row goes past Excel's row limit.".into());
                }
                let is_hdr = has_header && ri == 0;
                for (ci, raw) in r.iter().enumerate() {
                    let col = at_col + ci;
                    if col >= MAX_COLS {
                        return Err("A column goes past Excel's column limit.".into());
                    }
                    if raw.is_empty() {
                        continue;
                    }
                    if is_hdr {
                        header_names.insert(col, raw.trim().to_string());
                    }
                    let val = CellVal::from_str_val(raw)?;
                    let hname = header_names.get(&col).map(String::as_str).unwrap_or("");
                    let col_fmt = if is_hdr { None } else { col_format_lookup(spec, col, hname) };
                    let fmt_id = match col_fmt.as_deref() {
                        Some(f) => styles.num_fmt_id(f),
                        None if !is_hdr => match parse_iso_date(raw) {
                            Some((_, true)) => styles.num_fmt_id("datetime"),
                            Some((_, false)) => styles.num_fmt_id("date"),
                            None => 0,
                        },
                        None => 0,
                    };
                    let style = if is_hdr { styles.add_xf(0, true, true) } else if fmt_id != 0 { styles.add_xf(fmt_id, false, false) } else { 0 };
                    cells.insert((col, row), SheetCell { val, style });
                }
            }
        }
        Some(Value::Array(rows)) if !rows.is_empty() => {
            has_rows = true;
            *total_rows += rows.len();
            if *total_rows > MAX_ROWS {
                return Err(format!("That is too many rows (limit {MAX_ROWS})."));
            }
            for (ri, rv) in rows.iter().enumerate() {
                let row = at_row + ri;
                if row > MAX_ROW_IDX {
                    return Err("A row goes past Excel's row limit.".into());
                }
                let is_hdr = has_header && ri == 0;
                let Some(cols) = rv.as_array() else { continue };
                for (ci, cv) in cols.iter().enumerate() {
                    let col = at_col + ci;
                    if col >= MAX_COLS {
                        return Err("A column goes past Excel's column limit.".into());
                    }
                    let (val, cell_fmt) = CellVal::from_json(cv)?;
                    if matches!(val, CellVal::Empty) {
                        continue;
                    }
                    if is_hdr {
                        if let CellVal::Text(ref t) = val {
                            header_names.insert(col, t.trim().to_string());
                        }
                    }
                    let hname = header_names.get(&col).map(String::as_str).unwrap_or("");
                    let chosen_fmt = if is_hdr { None } else { cell_fmt.or_else(|| col_format_lookup(spec, col, hname)) };
                    let fmt_id = match chosen_fmt.as_deref() {
                        Some(f) => styles.num_fmt_id(f),
                        None if !is_hdr => match is_date_str(cv) {
                            Some(true) => styles.num_fmt_id("datetime"),
                            Some(false) => styles.num_fmt_id("date"),
                            None => 0,
                        },
                        None => 0,
                    };
                    let style = if is_hdr { styles.add_xf(0, true, true) } else if fmt_id != 0 { styles.add_xf(fmt_id, false, false) } else { 0 };
                    cells.insert((col, row), SheetCell { val, style });
                }
            }
        }
        _ => {}
    }

    if let Some(arr) = spec.get("cells").and_then(Value::as_array) {
        for c in arr {
            let ref_s = c.get("cell").and_then(Value::as_str).unwrap_or("");
            let (col, row) = spot(ref_s).ok_or_else(|| format!("I don't know the cell {ref_s}. Example: B7."))?;
            let raw_v = c.get("value").unwrap_or(&Value::Null);
            let (val, cell_fmt) = if let Some(f) = c.get("formula").and_then(Value::as_str) {
                let body = f.strip_prefix('=').unwrap_or(f).trim();
                (CellVal::formula(body)?, c.get("format").and_then(Value::as_str).map(String::from))
            } else {
                let (v, cf) = CellVal::from_json(raw_v)?;
                (v, cf.or_else(|| c.get("format").and_then(Value::as_str).map(String::from)))
            };
            let fmt_id = match cell_fmt.as_deref() {
                Some(f) => styles.num_fmt_id(f),
                None => match is_date_str(raw_v) {
                    Some(true) => styles.num_fmt_id("datetime"),
                    Some(false) => styles.num_fmt_id("date"),
                    None => 0,
                },
            };
            let style = if fmt_id != 0 { styles.add_xf(fmt_id, false, false) } else { 0 };
            cells.insert((col, row), SheetCell { val, style });
        }
    }
    let use_header = has_rows && has_header;
    let use_freeze = use_header && freeze && cells.keys().any(|&(_, r)| r > at_row);
    Ok((cells, use_header, use_freeze, at_row))
}

/// Creates a new .xlsx file at `path`. Refuses to overwrite an existing file.
pub fn sheet(path: &Path, sheets: &Value) -> Result<String, String> {
    if path.exists() {
        return Err(format!("{} already exists. Choose a different name.", path.display()));
    }
    let specs: Vec<&Value> = match sheets {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(m) => match m.get("sheets").and_then(Value::as_array) {
            Some(arr) => arr.iter().collect(),
            None => vec![sheets],
        },
        _ => return Err("Give at least one sheet with rows or cells.".into()),
    };
    if specs.is_empty() {
        return Err("Give at least one sheet with rows or cells.".into());
    }
    let mut styles = Styles::new();
    let mut used_names = HashSet::new();
    let mut total_rows = 0usize;
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut ct_overrides = String::new();
    let mut wb_sheets = String::new();
    let mut wb_rels = String::new();
    let mut chart_idx = 0usize;
    let mut drawing_idx = 0usize;
    let mut total_cells = 0usize;

    for (i, spec) in specs.iter().enumerate() {
        let sn = i + 1;
        let raw_name = spec.get("name").or_else(|| spec.get("sheet")).and_then(Value::as_str).unwrap_or("");
        let name = clean_sheet_name(raw_name, &mut used_names, sn);
        let (cells, use_header, use_freeze, header_row) = collect_sheet_cells(spec, &mut styles, &mut total_rows)?;
        total_cells += cells.len();
        let chart_opt = spec.get("chart").and_then(parse_chart);
        let max_col = cells.keys().map(|&(c, _)| c).max().unwrap_or(0);
        let max_row = cells.keys().map(|&(_, r)| r).max().unwrap_or(0);
        let chart_built = chart_opt.as_ref().and_then(|cs| build_chart_xml(cs, &name, &cells, max_col, max_row, use_header && header_row == 1));
        let (ws_xml, _, _) = build_worksheet_xml(&cells, use_header, use_freeze, header_row, chart_built.is_some());
        parts.push((format!("xl/worksheets/sheet{sn}.xml"), ws_xml.into_bytes()));
        ct_overrides.push_str(&format!("<Override PartName=\"/xl/worksheets/sheet{sn}.xml\" ContentType=\"{CT_WORKSHEET}\"/>"));
        wb_sheets.push_str(&format!("<sheet name=\"{}\" sheetId=\"{sn}\" r:id=\"rId{sn}\"/>", xml::esc(&name)));
        wb_rels.push_str(&format!("<Relationship Id=\"rId{sn}\" Type=\"{NS_REL}/worksheet\" Target=\"worksheets/sheet{sn}.xml\"/>"));

        if let Some((c_xml, (ac, ar))) = chart_built {
            chart_idx += 1;
            drawing_idx += 1;
            parts.push((format!("xl/charts/chart{chart_idx}.xml"), c_xml.into_bytes()));
            parts.push((format!("xl/drawings/drawing{drawing_idx}.xml"), drawing_xml(ac, ar).into_bytes()));
            parts.push((
                format!("xl/drawings/_rels/drawing{drawing_idx}.xml.rels"),
                format!("{}<Relationships xmlns=\"{NS_PACK_REL}\"><Relationship Id=\"rId1\" Type=\"{NS_REL}/chart\" Target=\"../charts/chart{chart_idx}.xml\"/></Relationships>", xml::DECL).into_bytes(),
            ));
            parts.push((
                format!("xl/worksheets/_rels/sheet{sn}.xml.rels"),
                format!("{}<Relationships xmlns=\"{NS_PACK_REL}\"><Relationship Id=\"rId1\" Type=\"{NS_REL}/drawing\" Target=\"../drawings/drawing{drawing_idx}.xml\"/></Relationships>", xml::DECL).into_bytes(),
            ));
            ct_overrides.push_str(&format!("<Override PartName=\"/xl/drawings/drawing{drawing_idx}.xml\" ContentType=\"{CT_DRAWING}\"/>"));
            ct_overrides.push_str(&format!("<Override PartName=\"/xl/charts/chart{chart_idx}.xml\" ContentType=\"{CT_CHART}\"/>"));
        }
    }

    let styles_rid = specs.len() + 1;
    let theme_rid = specs.len() + 2;
    wb_rels.push_str(&format!("<Relationship Id=\"rId{styles_rid}\" Type=\"{NS_REL}/styles\" Target=\"styles.xml\"/>"));
    wb_rels.push_str(&format!("<Relationship Id=\"rId{theme_rid}\" Type=\"{NS_REL}/theme\" Target=\"theme/theme1.xml\"/>"));

    let content_types = format!(
        "{}<Types xmlns=\"{NS_CT}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"{CT_CORE}\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{CT_SHEET_MAIN}\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{CT_STYLES}\"/><Override PartName=\"/xl/theme/theme1.xml\" ContentType=\"{CT_THEME}\"/>{ct_overrides}</Types>",
        xml::DECL
    );
    let root_rels = format!(
        "{}<Relationships xmlns=\"{NS_PACK_REL}\"><Relationship Id=\"rId1\" Type=\"{NS_REL}/officeDocument\" Target=\"xl/workbook.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>",
        xml::DECL
    );
    let title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Workbook".into());
    let core_xml = format!(
        "{}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title></cp:coreProperties>",
        xml::DECL,
        xml::esc(&title)
    );
    let wb_xml = format!(
        "{}<workbook xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\"><sheets>{wb_sheets}</sheets><calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>",
        xml::DECL
    );
    let wb_rels_xml = format!("{}<Relationships xmlns=\"{NS_PACK_REL}\">{wb_rels}</Relationships>", xml::DECL);

    parts.push(("[Content_Types].xml".into(), content_types.into_bytes()));
    parts.push(("_rels/.rels".into(), root_rels.into_bytes()));
    parts.push(("docProps/core.xml".into(), core_xml.into_bytes()));
    parts.push(("xl/workbook.xml".into(), wb_xml.into_bytes()));
    parts.push(("xl/_rels/workbook.xml.rels".into(), wb_rels_xml.into_bytes()));
    parts.push(("xl/styles.xml".into(), styles.xml().into_bytes()));
    parts.push(("xl/theme/theme1.xml".into(), theme_xml().into_bytes()));

    let bytes = zip::pack(&parts);
    save_new(path, &bytes)?;
    let chart_note = if chart_idx > 0 { format!(", {chart_idx} chart{}", if chart_idx == 1 { "" } else { "s" }) } else { String::new() };
    Ok(format!("Created {} with {} sheet{}, {} cell{}{chart_note}.", path.display(), specs.len(), if specs.len() == 1 { "" } else { "s" }, total_cells, if total_cells == 1 { "" } else { "s" }))
}

// --- Editing existing .xlsx workbooks byte-preservingly ---

struct WorkbookSheet {
    name: String,
    sheet_id: u32,
    rel_id: String,
    path: String,
    hidden: bool,
}

fn parse_workbook_sheets(wb_xml: &str, rels_xml: &str) -> (Vec<WorkbookSheet>, u32, u32) {
    let mut targets: HashMap<String, String> = HashMap::new();
    let mut max_rid = 0u32;
    for t in xml::scan(rels_xml) {
        if let xml::Tok::Start { name, attrs, .. } = t {
            if xml::local_name(name) == "Relationship" {
                if let (Some(id), Some(target)) = (xml::attr_exact(attrs, "Id"), xml::attr_exact(attrs, "Target")) {
                    if let Some(n) = id.strip_prefix("rId").and_then(|s| s.parse::<u32>().ok()) {
                        max_rid = max_rid.max(n);
                    }
                    let full = if let Some(s) = target.strip_prefix('/') {
                        s.to_string()
                    } else if target.starts_with("xl/") {
                        target
                    } else {
                        format!("xl/{target}")
                    };
                    targets.insert(id, full);
                }
            }
        }
    }
    let mut sheets = Vec::new();
    let mut max_sid = 0u32;
    for t in xml::scan(wb_xml) {
        if let xml::Tok::Start { name, attrs, .. } = t {
            if xml::local_name(name) == "sheet" {
                let sname = xml::attr_exact(attrs, "name").unwrap_or_default();
                let sid = xml::attr_exact(attrs, "sheetId").and_then(|s| s.parse().ok()).unwrap_or(0);
                max_sid = max_sid.max(sid);
                let rid = xml::attrs_list(attrs)
                    .into_iter()
                    .find(|(k, _)| k != "sheetId" && xml::local_name(k) == "id")
                    .map(|(_, v)| v)
                    .unwrap_or_default();
                let state = xml::attr_exact(attrs, "state").unwrap_or_default();
                if let Some(path) = targets.get(&rid) {
                    sheets.push(WorkbookSheet {
                        name: sname,
                        sheet_id: sid,
                        rel_id: rid,
                        path: path.clone(),
                        hidden: !state.is_empty() && state != "visible",
                    });
                }
            }
        }
    }
    (sheets, max_sid, max_rid)
}

/// Ensures `<calcPr fullCalcOnLoad="1"/>` exists in `xl/workbook.xml` in ECMA-376 order.
fn set_full_calc_on_load(wb_xml: &str) -> String {
    if let Some((s, e)) = xml::find_elem(wb_xml, "calcPr") {
        let elem = &wb_xml[s..e];
        let gt = elem.find('>').unwrap_or(elem.len());
        let open = &elem[..=gt];
        let updated = xml::set_attr(open, "fullCalcOnLoad", "1");
        return format!("{}{updated}{}", &wb_xml[..s], &wb_xml[s + gt + 1..]);
    }
    let after = ["fileVersion", "fileSharing", "workbookPr", "workbookProtection", "bookViews", "sheets", "functionGroups", "externalReferences", "definedNames"];
    let mut insert_at = None;
    let mut depth = 0usize;
    let mut root_prefix = "";
    let mut elem_start = 0usize;
    let mut elem_name = "";
    for t in xml::scan(wb_xml) {
        match t {
            xml::Tok::Start { name, empty, start, end, .. } => {
                if depth == 0 {
                    if let Some((p, _)) = name.split_once(':') {
                        root_prefix = p;
                    }
                    if !empty {
                        depth = 1;
                    }
                } else if depth == 1 {
                    if empty {
                        if after.contains(&xml::local_name(name)) {
                            insert_at = Some(end);
                        }
                    } else {
                        elem_start = start;
                        elem_name = xml::local_name(name);
                        depth = 2;
                    }
                } else if !empty {
                    depth += 1;
                }
            }
            xml::Tok::End { end, .. } => {
                if depth == 2 {
                    if after.contains(&elem_name) {
                        insert_at = Some(end);
                    }
                    depth = 1;
                } else if depth == 1 {
                    if insert_at.is_none() {
                        insert_at = Some(elem_start.max(0));
                    }
                    depth = 0;
                } else if depth > 2 {
                    depth -= 1;
                }
            }
            _ => {}
        }
    }
    let tag = if root_prefix.is_empty() {
        "<calcPr fullCalcOnLoad=\"1\"/>".to_string()
    } else {
        format!("<{root_prefix}:calcPr fullCalcOnLoad=\"1\"/>")
    };
    if let Some(pos) = insert_at {
        format!("{}{tag}{}", &wb_xml[..pos], &wb_xml[pos..])
    } else if let Some(pos) = wb_xml.rfind("</") {
        format!("{}{tag}{}", &wb_xml[..pos], &wb_xml[pos..])
    } else {
        wb_xml.to_string()
    }
}

fn remove_xml_elem_matching(xml_s: &str, tag_local: &str, pred: impl Fn(&str) -> bool) -> String {
    let mut cuts = Vec::new();
    let toks = xml::scan(xml_s);
    let mut i = 0;
    while i < toks.len() {
        if let xml::Tok::Start { name, attrs, empty, start, end } = &toks[i] {
            if xml::local_name(name) == tag_local && pred(attrs) {
                if *empty {
                    cuts.push((*start, *end));
                } else {
                    let mut depth = 1usize;
                    let mut j = i + 1;
                    let mut end_pos = *end;
                    while j < toks.len() && depth > 0 {
                        match &toks[j] {
                            xml::Tok::Start { empty: false, .. } => depth += 1,
                            xml::Tok::End { end: e, .. } => {
                                depth -= 1;
                                end_pos = *e;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    cuts.push((*start, end_pos));
                    i = j;
                    continue;
                }
            }
        }
        i += 1;
    }
    if cuts.is_empty() {
        return xml_s.to_string();
    }
    let mut out = xml_s.to_string();
    for (s, e) in cuts.into_iter().rev() {
        out.replace_range(s..e, "");
    }
    out
}

/// Extracts sheet-qualified and local cell references from an Excel formula.
fn formula_deps(formula: &str, own_sheet: &str) -> Vec<(String, ((usize, usize), (usize, usize)))> {
    let mut deps = Vec::new();
    let bytes = formula.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'"' {
                    i += 1;
                    if bytes.get(i) == Some(&b'"') {
                        i += 1;
                    } else {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            continue;
        }
        let mut sheet = own_sheet.to_string();
        let start = i;
        if bytes[i] == b'\'' {
            if let Some(rel) = formula[i + 1..].find('\'') {
                let mut q = String::new();
                let mut k = i + 1;
                while k < bytes.len() {
                    if bytes[k] == b'\'' {
                        if bytes.get(k + 1) == Some(&b'\'') {
                            q.push('\'');
                            k += 2;
                        } else {
                            k += 1;
                            break;
                        }
                    } else {
                        let ch = formula[k..].chars().next().unwrap();
                        q.push(ch);
                        k += ch.len_utf8();
                    }
                }
                if bytes.get(k) == Some(&b'!') {
                    sheet = q;
                    i = k + 1;
                } else {
                    i = i + 1 + rel + 1;
                    continue;
                }
            } else {
                break;
            }
        } else if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$' {
            let mut k = i;
            while k < bytes.len() && (bytes[k].is_ascii_alphanumeric() || bytes[k] == b'_' || bytes[k] == b'$' || bytes[k] == b'.') {
                k += 1;
            }
            if bytes.get(k) == Some(&b'!') {
                sheet = formula[i..k].to_string();
                i = k + 1;
            } else {
                i = start;
            }
        }
        // Parse cell or range starting at i.
        let cs = i;
        if bytes.get(i) == Some(&b'$') {
            i += 1;
        }
        let col_s = i;
        while i < bytes.len() && bytes[i].is_ascii_uppercase() || i < bytes.len() && bytes[i].is_ascii_lowercase() {
            i += 1;
        }
        if i == col_s || i - col_s > 3 {
            i = i.max(cs + 1);
            continue;
        }
        if bytes.get(i) == Some(&b'$') {
            i += 1;
        }
        let row_s = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == row_s || bytes.get(i) == Some(&b'(') || (cs > 0 && (bytes[cs - 1].is_ascii_alphanumeric() || bytes[cs - 1] == b'_')) {
            continue;
        }
        let Some(p1) = spot(&formula[cs..i]) else { continue };
        let mut p2 = p1;
        if bytes.get(i) == Some(&b':') {
            let r_start = i + 1;
            let mut j = r_start;
            if bytes.get(j) == Some(&b'$') {
                j += 1;
            }
            let c2s = j;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            if bytes.get(j) == Some(&b'$') {
                j += 1;
            }
            let r2s = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > r2s && j > c2s {
                if let Some(end_p) = spot(&formula[r_start..j]) {
                    p2 = end_p;
                    i = j;
                }
            }
        }
        deps.push((sheet.to_lowercase(), ((p1.0.min(p2.0), p1.1.min(p2.1)), (p1.0.max(p2.0), p1.1.max(p2.1)))));
    }
    deps
}

/// Whether a formula may depend on cells that `formula_deps` can't name: whole columns, names, OFFSET.
fn vague(f: &str) -> bool {
    let f = text::swap(f, r#""[^"]*""#, "");
    if text::has(&f, r"\b(?:INDIRECT|OFFSET|NOW|TODAY|RAND\w*|CELL|INFO)\(|:\w+!|\d:\$?\d") {
        return true;
    }
    let rest = text::swap(&f, r"'(?:[^']|'')*'!|\b[\w.]+!|\$?\b[A-Z]{1,3}\$?\d+\b|\b[\w.]+\(|\b(?:TRUE|FALSE)\b|\b\d+(?:\.\d+)?E[+-]?\d+|#[A-Z/0!?]+", "");
    text::has(&rest, r"\p{L}|_")
}

struct ParsedRow {
    num: usize,
    open_tag: String,
    cells: Vec<ParsedCell>,
}

struct ParsedCell {
    col: usize,
    row: usize,
    open_tag: String,
    inner: String,
    empty: bool,
    formula: Option<String>,
    is_shared_master: bool,
    is_shared_follower: bool,
}

fn parse_sheet_data(ws_xml: &str) -> Result<(usize, usize, String, Vec<ParsedRow>, bool), String> {
    let (sd_start, sd_end) = xml::find_elem(ws_xml, "sheetData")
        .ok_or("That sheet holds no cells I can change.")?;
    let sd = &ws_xml[sd_start..sd_end];
    let toks = xml::scan(sd);
    let prefix = match toks.first() {
        Some(xml::Tok::Start { name, .. }) => name.split_once(':').map_or("", |(p, _)| p).to_string(),
        _ => String::new(),
    };
    let mut rows = Vec::new();
    let mut cur_row: Option<ParsedRow> = None;
    let mut last_row_num = 0usize;
    let mut has_shared = false;
    let mut i = 1;
    while i < toks.len() {
        match &toks[i] {
            xml::Tok::Start { name, attrs, empty, start, end } if xml::local_name(name) == "row" => {
                let rnum = xml::attr_exact(attrs, "r").and_then(|s| s.parse().ok()).unwrap_or(last_row_num + 1);
                last_row_num = rnum;
                let tag = xml::remove_attr(&sd[*start..*end], "spans");
                let tag = xml::set_attr(&tag, "r", &rnum.to_string());
                let open_tag = if *empty {
                    tag.replacen("/>", ">", 1)
                } else {
                    tag
                };
                let pr = ParsedRow { num: rnum, open_tag, cells: Vec::new() };
                if *empty {
                    rows.push(pr);
                } else {
                    cur_row = Some(pr);
                }
            }
            xml::Tok::End { name, .. } if xml::local_name(name) == "row" => {
                if let Some(r) = cur_row.take() {
                    rows.push(r);
                }
            }
            xml::Tok::Start { name, attrs, empty, start, end } if xml::local_name(name) == "c" => {
                if let Some(row) = cur_row.as_mut() {
                    let prev_col = row.cells.last().map_or(0, |c| c.col + 1);
                    let col = xml::attr_exact(attrs, "r").and_then(|r| spot(&r).map(|(c, _)| c)).unwrap_or(prev_col);
                    let rref = cell_ref(col, row.num);
                    let open_tag = xml::set_attr(&sd[*start..*end], "r", &rref);
                    if *empty {
                        row.cells.push(ParsedCell {
                            col,
                            row: row.num,
                            open_tag,
                            inner: String::new(),
                            empty: true,
                            formula: None,
                            is_shared_master: false,
                            is_shared_follower: false,
                        });
                    } else {
                        let inner_start = *end;
                        let mut depth = 1usize;
                        let mut inner_end = inner_start;
                        let mut j = i + 1;
                        while j < toks.len() && depth > 0 {
                            match &toks[j] {
                                xml::Tok::Start { empty: false, .. } => depth += 1,
                                xml::Tok::End { end: ce, start: cs, .. } => {
                                    depth -= 1;
                                    if depth == 0 {
                                        inner_end = *cs;
                                    } else {
                                        inner_end = *ce;
                                    }
                                }
                                _ => {}
                            }
                            j += 1;
                        }
                        let inner = sd[inner_start..inner_end].to_string();
                        let (formula, is_master, is_follower) = inspect_formula(&inner);
                        if is_master || is_follower {
                            has_shared = true;
                        }
                        row.cells.push(ParsedCell {
                            col,
                            row: row.num,
                            open_tag,
                            inner,
                            empty: false,
                            formula,
                            is_shared_master: is_master,
                            is_shared_follower: is_follower,
                        });
                        i = j;
                        continue;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    // In order, so a cell can be looked up without going through all of them.
    rows.sort_by_key(|r| r.num);
    for r in &mut rows {
        r.cells.sort_by_key(|c| c.col);
    }
    Ok((sd_start, sd_end, prefix, rows, has_shared))
}

fn inspect_formula(inner: &str) -> (Option<String>, bool, bool) {
    let toks = xml::scan(inner);
    for (idx, t) in toks.iter().enumerate() {
        if let xml::Tok::Start { name, attrs, empty, .. } = t {
            if xml::local_name(name) == "f" {
                let ftype = xml::attr_exact(attrs, "t").unwrap_or_default();
                let place = xml::attr_exact(attrs, "ref");
                let has_ref = place.is_some();
                let is_master = place.is_some_and(|r| r.contains(':')) && (*empty || !ftype.is_empty());
                let is_follower = ftype == "shared" && !has_ref;
                let text = if *empty {
                    String::new()
                } else {
                    let mut buf = String::new();
                    for tok in &toks[idx + 1..] {
                        match tok {
                            xml::Tok::Text { start: ts, end: te } => buf.push_str(&xml::unesc(&inner[*ts..*te])),
                            xml::Tok::End { name: en, .. } if xml::local_name(en) == "f" => break,
                            _ => {}
                        }
                    }
                    buf
                };
                return (Some(text), is_master, is_follower);
            }
        }
    }
    (None, false, false)
}

fn clear_cached_value(cell: &mut ParsedCell) {
    cell.inner = remove_xml_elem_matching(&cell.inner, "v", |_| true);
    // Drop cached result type so Excel recalculates type cleanly (keep formula, drop t=str/b/e/n).
    if let Some(t) = xml::attr_exact(&cell.open_tag, "t") {
        if matches!(t.as_str(), "str" | "b" | "e" | "n" | "d") {
            cell.open_tag = xml::remove_attr(&cell.open_tag, "t");
        }
    }
}

fn apply_cell_value(cell: &mut ParsedCell, val: &CellVal, prefix: &str) -> Result<(), String> {
    if cell.is_shared_master {
        return Err(format!("{} holds a formula that other cells rely on, so I left the file unchanged.", cell_ref(cell.col, cell.row)));
    }
    let q = |n: &str| if prefix.is_empty() { n.to_string() } else { format!("{prefix}:{n}") };
    // Also drops what ties the cell to a list formula or a data type it no longer holds.
    let mut tag = ["t", "cm", "vm"].iter().fold(cell.open_tag.clone(), |tag, a| xml::remove_attr(&tag, a));
    let tag_base = if tag.ends_with("/>") { tag.replacen("/>", ">", 1) } else { tag.clone() };
    match val {
        CellVal::Empty => {
            cell.open_tag = format!("{}/>", &tag_base[..tag_base.len() - 1]);
            cell.inner.clear();
            cell.empty = true;
            cell.formula = None;
        }
        CellVal::Formula(f) => {
            cell.open_tag = tag_base;
            cell.inner = formula_xml(f, &cell_ref(cell.col, cell.row), q)?;
            cell.empty = false;
            cell.formula = Some(f.clone());
        }
        CellVal::Num(n, _) => {
            cell.open_tag = tag_base;
            cell.inner = format!("<{}>{}</{}>", q("v"), fmt_num(*n), q("v"));
            cell.empty = false;
            cell.formula = None;
        }
        CellVal::Bool(b) => {
            tag = xml::set_attr(&tag_base, "t", "b");
            cell.open_tag = tag;
            cell.inner = format!("<{}>{}</{}>", q("v"), usize::from(*b), q("v"));
            cell.empty = false;
            cell.formula = None;
        }
        CellVal::Text(t) => {
            tag = xml::set_attr(&tag_base, "t", "inlineStr");
            cell.open_tag = tag;
            cell.inner = format!(
                "<{is}><{t_tag} xml:space=\"preserve\">{}</{t_tag}></{is}>",
                xml::esc(t),
                is = q("is"),
                t_tag = q("t")
            );
            cell.empty = false;
            cell.formula = None;
        }
    }
    Ok(())
}

fn render_sheet_data(prefix: &str, rows: &mut [ParsedRow]) -> String {
    let q = |n: &str| if prefix.is_empty() { n.to_string() } else { format!("{prefix}:{n}") };
    rows.sort_by_key(|r| r.num);
    let mut out = format!("<{}>", q("sheetData"));
    for r in rows {
        r.cells.sort_by_key(|c| c.col);
        // A row without cells still matters when it has a height, a style or is hidden.
        if r.cells.is_empty() && text::has(&r.open_tag, r#"^<\S+\s+r="\d+"\s*>$"#) {
            continue;
        }
        out.push_str(&r.open_tag);
        for c in &r.cells {
            if c.empty {
                let tag = if c.open_tag.ends_with("/>") { c.open_tag.clone() } else { format!("{}/>", &c.open_tag[..c.open_tag.len() - 1]) };
                out.push_str(&tag);
            } else {
                out.push_str(&c.open_tag);
                out.push_str(&c.inner);
                out.push_str(&format!("</{}>", q("c")));
            }
        }
        out.push_str(&format!("</{}>", q("row")));
    }
    out.push_str(&format!("</{}>", q("sheetData")));
    out
}

/// Puts a value in a cell. `grow` = the cell is under a list, so it takes the look the list has.
fn update_cell_in_rows(rows: &mut Vec<ParsedRow>, col: usize, row_num: usize, val: &(CellVal, Option<String>), prefix: &str, looks: &mut Option<Looks>, grow: bool) -> Result<bool, String> {
    let (val, format) = (&val.0, val.1.as_deref());
    let look_at = |rows: &[ParsedRow], row: usize| -> Option<usize> {
        let r = &rows[rows.binary_search_by_key(&row, |r| r.num).ok()?];
        let c = &r.cells[r.cells.binary_search_by_key(&col, |c| c.col).ok()?];
        Some(look_of(&c.open_tag))
    };
    // Two rows alike above it: a heading alone doesn't pass its look on.
    let above = if grow && row_num > 2 { look_at(rows, row_num - 1).filter(|l| look_at(rows, row_num - 2) == Some(*l)) } else { None };
    let q = |n: &str| if prefix.is_empty() { n.to_string() } else { format!("{prefix}:{n}") };
    let r_idx = match rows.binary_search_by_key(&row_num, |r| r.num) {
        Ok(i) => i,
        Err(i) => {
            rows.insert(i, ParsedRow { num: row_num, open_tag: format!("<{} r=\"{row_num}\">", q("row")), cells: Vec::new() });
            i
        }
    };
    let row = &mut rows[r_idx];
    let c_idx = match row.cells.binary_search_by_key(&col, |c| c.col) {
        Ok(i) => i,
        Err(i) => {
            row.cells.insert(i, ParsedCell {
                col,
                row: row_num,
                open_tag: format!("<{} r=\"{}\"/>", q("c"), cell_ref(col, row_num)),
                inner: String::new(),
                empty: true,
                formula: None,
                is_shared_master: false,
                is_shared_follower: false,
            });
            i
        }
    };
    let cell = &mut row.cells[c_idx];
    let touched_formula = cell.formula.is_some() || matches!(val, CellVal::Formula(_));
    let had = look_of(&cell.open_tag);
    let mut look = if had == 0 { above.unwrap_or(0) } else { had };
    let time = match val {
        CellVal::Num(_, s) => parse_iso_date(s).map(|(_, time)| time),
        _ => None,
    };
    match (looks.as_mut(), format, time) {
        (Some(l), Some(f), _) => look = l.with(look, f),
        (Some(l), None, Some(time)) if !l.shows_dates(look) => look = l.with(look, if time { "datetime" } else { "date" }),
        _ => {}
    }
    match (val, time) {
        // No looks to add to: the date stays readable as words instead of turning into 46019.
        (CellVal::Num(_, s), Some(_)) if looks.is_none() => apply_cell_value(cell, &CellVal::Text(s.clone()), prefix)?,
        _ => apply_cell_value(cell, val, prefix)?,
    }
    if look != had {
        cell.open_tag = xml::set_attr(&cell.open_tag, "s", &look.to_string());
    }
    Ok(touched_formula)
}

fn look_of(tag: &str) -> usize {
    match xml::scan(tag).first() {
        Some(xml::Tok::Start { attrs, .. }) => xml::attr_exact(attrs, "s").and_then(|s| s.parse().ok()).unwrap_or(0),
        _ => 0,
    }
}

/// Moves dates for the workbooks (made on old Macs) that count days from 1904.
fn from_1904(v: &mut (CellVal, Option<String>)) {
    if let CellVal::Num(n, s) = &mut v.0 {
        if parse_iso_date(s).is_some() {
            *n -= 1462.0;
        }
    }
}

fn parse_rows_input(v: &Value) -> Result<Vec<Vec<(CellVal, Option<String>)>>, String> {
    let mut out = Vec::new();
    match v {
        Value::String(s) if !s.trim().is_empty() => {
            for r in parse_table(s) {
                let mut row = Vec::new();
                for cell in r {
                    row.push((CellVal::from_str_val(&cell)?, None));
                }
                out.push(row);
            }
        }
        Value::Array(arr) => {
            if arr.len() > MAX_ROWS {
                return Err(format!("That is too many rows (limit {MAX_ROWS})."));
            }
            for rv in arr {
                let Some(cols) = rv.as_array() else { continue };
                let mut row = Vec::new();
                for cv in cols {
                    row.push(CellVal::from_json(cv)?);
                }
                out.push(row);
            }
        }
        _ => {}
    }
    Ok(out)
}

/// Modifies cells, adds rows, or adds a sheet in an existing .xlsx, keeping all other parts byte-for-byte.
pub fn change_sheet(bytes: &[u8], changes: &Value) -> Result<(Vec<u8>, String), String> {
    let mut parts = zip::unpack(bytes)?;
    let has_macros = parts.iter().any(|(n, _)| {
        let low = n.to_ascii_lowercase();
        low.ends_with("vbaproject.bin") || low.contains("vbadata.xml")
    });
    if has_macros {
        return Err("This workbook has macros (.xlsm), so I left it unchanged to avoid breaking them.".into());
    }
    let ct_idx = parts.iter().position(|(n, _)| n == "[Content_Types].xml").ok_or("This isn't a valid Excel file.")?;
    let ct_orig = String::from_utf8(parts[ct_idx].1.clone()).map_err(|_| "This isn't a valid Excel file.")?;
    if ct_orig.to_ascii_lowercase().contains("macroenabled") {
        return Err("This workbook has macros (.xlsm), so I left it unchanged to avoid breaking them.".into());
    }
    let wb_idx = parts.iter().position(|(n, _)| n == "xl/workbook.xml").ok_or("I can't open that Excel file. It may be damaged or have a password.")?;
    let rels_idx = parts.iter().position(|(n, _)| n == "xl/_rels/workbook.xml.rels").ok_or("I can't open that Excel file. It may be damaged or have a password.")?;
    let mut wb_xml = String::from_utf8(parts[wb_idx].1.clone()).map_err(|_| "I can't read that Excel file.")?;
    let mut rels_xml = String::from_utf8(parts[rels_idx].1.clone()).map_err(|_| "I can't read that Excel file.")?;
    let mut ct_xml = ct_orig;
    let (mut wb_sheets, mut max_sid, mut max_rid) = parse_workbook_sheets(&wb_xml, &rels_xml);
    if wb_sheets.is_empty() {
        return Err("This Excel file has no sheets I can change.".into());
    }

    let ops: Vec<&Value> = match changes {
        Value::Array(a) => a.iter().collect(),
        Value::Object(m) => match m.get("changes").and_then(Value::as_array) {
            Some(a) => a.iter().collect(),
            None => vec![changes],
        },
        _ => return Err("Give cells, rows, add_rows, or add_sheet to change.".into()),
    };
    if ops.is_empty() {
        return Err("Give cells, rows, add_rows, or add_sheet to change.".into());
    }

    let mut looks = parts.iter().find(|(n, _)| n == "xl/styles.xml").and_then(|(_, b)| String::from_utf8(b.clone()).ok()).and_then(Looks::open);
    let old_days = text::has(&wb_xml, r#"date1904\s*=\s*["'](?:1|true)["']"#);
    let mut parsed_sheets: HashMap<String, (usize, usize, String, Vec<ParsedRow>, bool)> = HashMap::new();
    let mut modified_paths: HashSet<String> = HashSet::new();
    let mut changed_cells: HashSet<(String, usize, usize)> = HashSet::new();
    let mut changed_any_formula = false;
    let mut total_changes = 0usize;
    let mut added_sheets = Vec::new();
    let mut total_added_rows = 0usize;

    let load_ws = |path: &str, parts: &[(String, Vec<u8>)], cache: &mut HashMap<String, (usize, usize, String, Vec<ParsedRow>, bool)>| -> Result<(), String> {
        if !cache.contains_key(path) {
            let p_idx = parts.iter().position(|(n, _)| n == path).ok_or("That sheet can't be found inside the file.")?;
            let ws = String::from_utf8(parts[p_idx].1.clone()).map_err(|_| "That sheet can't be read.")?;
            cache.insert(path.to_string(), parse_sheet_data(&ws)?);
        }
        Ok(())
    };

    for op in ops {
        // Handle add_sheet / new_sheet
        if let Some(ns) = op.get("add_sheet").or_else(|| op.get("new_sheet")) {
            let mut used: HashSet<String> = wb_sheets.iter().map(|s| s.name.to_lowercase()).collect();
            let raw_name = match ns {
                Value::String(s) => s.as_str(),
                Value::Object(m) => m.get("name").or_else(|| m.get("sheet")).and_then(Value::as_str).unwrap_or(""),
                _ => "",
            };
            let new_name = clean_sheet_name(raw_name, &mut used, wb_sheets.len() + 1);
            max_sid += 1;
            max_rid += 1;
            let mut file_num = wb_sheets.len() + 1;
            let mut target_rel = format!("worksheets/sheet{file_num}.xml");
            let mut full_path = format!("xl/{target_rel}");
            while parts.iter().any(|(n, _)| n == &full_path) {
                file_num += 1;
                target_rel = format!("worksheets/sheet{file_num}.xml");
                full_path = format!("xl/{target_rel}");
            }
            let spec = if ns.is_object() { ns } else { op };
            let mut cells = HashMap::new();
            let mut own = Styles::new();
            if spec.get("rows").is_some() || spec.get("cells").is_some() {
                let (c, _, _, _) = collect_sheet_cells(spec, &mut own, &mut total_added_rows)?;
                for (k, SheetCell { val, style }) in c {
                    let mut v = (val, None);
                    if old_days {
                        from_1904(&mut v);
                    }
                    let id = own.xfs[style].0;
                    let format = own.custom_fmts.iter().find(|(i, _)| *i == id).map(|(_, c)| c.as_str()).or(match id {
                        3 => Some("int"),
                        4 => Some("number"),
                        10 => Some("percent"),
                        49 => Some("text"),
                        _ => None,
                    });
                    let style = match (looks.as_mut(), format) {
                        (Some(l), Some(f)) => l.with(0, f),
                        _ => 0,
                    };
                    cells.insert(k, SheetCell { val: v.0, style });
                }
            }
            let (ws_xml, _, _) = build_worksheet_xml(&cells, false, false, 1, false);
            parts.push((full_path.clone(), ws_xml.into_bytes()));
            let rid = format!("rId{max_rid}");
            // The file may use its own prefixes; the link's name space is given on the spot.
            let (a, b) = xml::find_elem(&wb_xml, "sheets").ok_or("I couldn't add a sheet to this workbook.")?;
            let pos = a + wb_xml[a..b].rfind("</").ok_or("I couldn't add a sheet to this workbook.")?;
            let own_prefix = wb_xml[pos + 2..b].split_once(':').map_or(String::new(), |(p, _)| format!("{p}:"));
            let sheet_tag = format!("<{own_prefix}sheet xmlns:r=\"{NS_REL}\" name=\"{}\" sheetId=\"{max_sid}\" r:id=\"{rid}\"/>", xml::esc(&new_name));
            wb_xml.insert_str(pos, &sheet_tag);
            let rel_tag = format!("<Relationship Id=\"{rid}\" Type=\"{NS_REL}/worksheet\" Target=\"{target_rel}\"/>");
            if let Some(pos) = rels_xml.rfind("</Relationships>") {
                rels_xml.insert_str(pos, &rel_tag);
            } else {
                return Err("I couldn't update the workbook links.".into());
            }
            let ct_tag = format!("<Override PartName=\"/{full_path}\" ContentType=\"{CT_WORKSHEET}\"/>");
            if let Some(pos) = ct_xml.rfind("</Types>") {
                ct_xml.insert_str(pos, &ct_tag);
            } else {
                return Err("I couldn't update the workbook content types.".into());
            }
            wb_sheets.push(WorkbookSheet { name: new_name.clone(), sheet_id: max_sid, rel_id: rid, path: full_path, hidden: false });
            added_sheets.push(new_name);
            continue;
        }

        // Locate target worksheet
        let want_sheet = op.get("sheet").and_then(Value::as_str).unwrap_or("").trim();
        let target = if want_sheet.is_empty() {
            wb_sheets.iter().find(|s| !s.hidden).or_else(|| wb_sheets.first())
        } else {
            wb_sheets.iter().find(|s| s.name.eq_ignore_ascii_case(want_sheet))
        };
        let Some(ws_info) = target else {
            let names: Vec<&str> = wb_sheets.iter().map(|s| s.name.as_str()).collect();
            return Err(format!("There is no sheet called {want_sheet}. It has: {}.", names.join(", ")));
        };
        if !ws_info.path.contains("worksheets/") || ws_info.path.contains("..") {
            return Err("That sheet can't be changed (it may be a chart sheet).".into());
        }
        let ws_path = ws_info.path.clone();
        let ws_name_low = ws_info.name.to_lowercase();
        load_ws(&ws_path, &parts, &mut parsed_sheets)?;
        let entry = parsed_sheets.get_mut(&ws_path).unwrap();
        let prefix = entry.2.clone();

        // Rows at explicit `at`
        if let Some(rv) = op.get("rows") {
            let parsed = parse_rows_input(rv)?;
            total_added_rows += parsed.len();
            if total_added_rows > MAX_ROWS {
                return Err(format!("That is too many rows (limit {MAX_ROWS})."));
            }
            if !parsed.is_empty() {
                let at_s = op.get("at").and_then(Value::as_str).unwrap_or("A1");
                let (ac, ar) = spot(if at_s.trim().is_empty() { "A1" } else { at_s })
                    .ok_or_else(|| format!("I don't know the cell {at_s}. Example: B7."))?;
                for (ri, r) in parsed.into_iter().enumerate() {
                    let rn = ar + ri;
                    if rn > MAX_ROW_IDX {
                        return Err("A row goes past Excel's row limit.".into());
                    }
                    for (ci, mut cv) in r.into_iter().enumerate() {
                        if old_days {
                            from_1904(&mut cv);
                        }
                        let cn = ac + ci;
                        if cn >= MAX_COLS {
                            return Err("A column goes past Excel's column limit.".into());
                        }
                        changed_any_formula |= update_cell_in_rows(&mut entry.3, cn, rn, &cv, &prefix, &mut looks, true)?;
                        changed_cells.insert((ws_name_low.clone(), cn, rn));
                        modified_paths.insert(ws_path.clone());
                        total_changes += 1;
                    }
                }
            }
        }

        // Appended add_rows
        if let Some(rv) = op.get("add_rows") {
            let parsed = parse_rows_input(rv)?;
            total_added_rows += parsed.len();
            if total_added_rows > MAX_ROWS {
                return Err(format!("That is too many rows (limit {MAX_ROWS})."));
            }
            let start_row = entry.3.iter().filter(|r| !r.cells.is_empty()).map(|r| r.num).max().unwrap_or(0) + 1;
            for (ri, r) in parsed.into_iter().enumerate() {
                let rn = start_row + ri;
                if rn > MAX_ROW_IDX {
                    return Err("A row goes past Excel's row limit.".into());
                }
                for (ci, mut cv) in r.into_iter().enumerate() {
                    if old_days {
                        from_1904(&mut cv);
                    }
                    if ci >= MAX_COLS {
                        return Err("A column goes past Excel's column limit.".into());
                    }
                    if matches!(cv.0, CellVal::Empty) {
                        continue;
                    }
                    changed_any_formula |= update_cell_in_rows(&mut entry.3, ci, rn, &cv, &prefix, &mut looks, true)?;
                    changed_cells.insert((ws_name_low.clone(), ci, rn));
                    modified_paths.insert(ws_path.clone());
                    total_changes += 1;
                }
            }
        }

        // Single cell edits
        if let Some(arr) = op.get("cells").and_then(Value::as_array) {
            for c in arr {
                let ref_s = c.get("cell").and_then(Value::as_str).unwrap_or("");
                let (cn, rn) = spot(ref_s).ok_or_else(|| format!("I don't know the cell {ref_s}. Example: B7."))?;
                let val = if let Some(f) = c.get("formula").and_then(Value::as_str) {
                    let body = f.strip_prefix('=').unwrap_or(f).trim();
                    (CellVal::formula(body)?, None)
                } else {
                    CellVal::from_json(c.get("value").unwrap_or(&Value::Null))?
                };
                let mut val = (val.0, val.1.or_else(|| c.get("format").and_then(Value::as_str).map(String::from)));
                if old_days {
                    from_1904(&mut val);
                }
                changed_any_formula |= update_cell_in_rows(&mut entry.3, cn, rn, &val, &prefix, &mut looks, false)?;
                changed_cells.insert((ws_name_low.clone(), cn, rn));
                modified_paths.insert(ws_path.clone());
                total_changes += 1;
            }
        }
    }

    if total_changes == 0 && added_sheets.is_empty() {
        return Err("Nothing to change: give cells, rows, add_rows, or add_sheet.".into());
    }

    // Load other worksheets only if any changed cells exist, to catch cross-sheet formula dependents.
    if !changed_cells.is_empty() {
        for s in &wb_sheets {
            if s.path.contains("worksheets/") && !s.path.contains("..") {
                let _ = load_ws(&s.path, &parts, &mut parsed_sheets);
            }
        }
        // Build transitive dirty set over formula cells across all sheets.
        let mut dirty: HashSet<(String, usize, usize)> = changed_cells.clone();
        let mut queue: VecDeque<(String, usize, usize)> = changed_cells.iter().cloned().collect();
        let mut any_invalidated = changed_any_formula;

        // Collect all formula cells once.
        let mut unsure = Vec::new();
        let mut formulas: Vec<(String, String, usize, usize, Vec<(String, ((usize, usize), (usize, usize)))>)> = Vec::new();
        for s in &wb_sheets {
            let sname_low = s.name.to_lowercase();
            if let Some(entry) = parsed_sheets.get(&s.path) {
                for r in &entry.3 {
                    for c in &r.cells {
                        if let Some(ref f) = c.formula {
                            if !f.is_empty() {
                                if vague(f) {
                                    unsure.push((s.path.clone(), (sname_low.clone(), c.col, c.row)));
                                }
                                formulas.push((s.path.clone(), sname_low.clone(), c.col, c.row, formula_deps(f, &sname_low)));
                            }
                        }
                    }
                }
            }
        }

        for (path, cell) in unsure {
            if dirty.insert(cell.clone()) {
                queue.push_back(cell);
            }
            modified_paths.insert(path);
            any_invalidated = true;
        }
        // Going through them all for each changed cell takes too long in a big workbook. Then every
        // stored answer goes, and Excel works them all out again.
        let mut steps = 0usize;
        let mut everything = false;
        while let Some((ds, dc, dr)) = queue.pop_front() {
            steps += formulas.len();
            if steps > 3_000_000 {
                everything = true;
                break;
            }
            for (fpath, fsname, fc, fr, deps) in &formulas {
                if dirty.contains(&(fsname.clone(), *fc, *fr)) {
                    continue;
                }
                let hit = deps.iter().any(|(rs, ((c1, r1), (c2, r2)))| {
                    *rs == ds && dc >= *c1 && dc <= *c2 && dr >= *r1 && dr <= *r2
                });
                if hit {
                    dirty.insert((fsname.clone(), *fc, *fr));
                    queue.push_back((fsname.clone(), *fc, *fr));
                    modified_paths.insert(fpath.clone());
                    any_invalidated = true;
                }
            }
        }

        // Clear cached values on dirty formula cells (and all shared-formula cells on touched sheets).
        for s in &wb_sheets {
            if let Some(entry) = parsed_sheets.get_mut(&s.path) {
                let sname_low = s.name.to_lowercase();
                let clear_all_formulas = entry.4 && modified_paths.contains(&s.path);
                let mut touched_here = false;
                for r in &mut entry.3 {
                    for c in &mut r.cells {
                        if c.formula.is_some() && (everything || clear_all_formulas || dirty.contains(&(sname_low.clone(), c.col, c.row))) {
                            clear_cached_value(c);
                            touched_here = true;
                            any_invalidated = true;
                        }
                    }
                }
                if touched_here {
                    modified_paths.insert(s.path.clone());
                }
            }
        }

        if any_invalidated || parts.iter().any(|(n, _)| n.eq_ignore_ascii_case("xl/calcChain.xml")) {
            wb_xml = set_full_calc_on_load(&wb_xml);
            // Drop calcChain.xml cleanly so Excel rebuilds calculation order without repair warnings.
            parts.retain(|(n, _)| !n.eq_ignore_ascii_case("xl/calcChain.xml"));
            ct_xml = remove_xml_elem_matching(&ct_xml, "Override", |a| {
                xml::attr_exact(a, "PartName").is_some_and(|p| p.to_ascii_lowercase().ends_with("calcchain.xml"))
            });
            rels_xml = remove_xml_elem_matching(&rels_xml, "Relationship", |a| {
                xml::attr_exact(a, "Target").is_some_and(|t| t.to_ascii_lowercase().ends_with("calcchain.xml"))
            });
        } else {
            wb_xml = set_full_calc_on_load(&wb_xml);
        }
    }

    // Write back only modified worksheet parts (leaving all other zip entries byte-for-byte intact).
    for path in &modified_paths {
        if let (Some(p_idx), Some((_, _, prefix, rows, _))) = (
            parts.iter().position(|(n, _)| n == path),
            parsed_sheets.get_mut(path),
        ) {
            let orig = String::from_utf8(parts[p_idx].1.clone()).map_err(|_| "That sheet can't be read.")?;
            let (sd_start, sd_end) = xml::find_elem(&orig, "sheetData").ok_or("That sheet holds no cells I can change.")?;
            let new_sd = render_sheet_data(prefix, rows);
            let mut updated = format!("{}{new_sd}{}", &orig[..sd_start], &orig[sd_end..]);
            if let Some((ds, de)) = xml::find_elem(&updated, "dimension") {
                updated.replace_range(ds..de, "");
            }
            parts[p_idx].1 = updated.into_bytes();
        }
    }

    if let (Some(new), Some(i)) = (looks.and_then(Looks::done), parts.iter().position(|(n, _)| n == "xl/styles.xml")) {
        parts[i].1 = new.into_bytes();
    }
    if let Some(i) = parts.iter().position(|(n, _)| n == "xl/workbook.xml") {
        parts[i].1 = wb_xml.into_bytes();
    }
    if let Some(i) = parts.iter().position(|(n, _)| n == "xl/_rels/workbook.xml.rels") {
        parts[i].1 = rels_xml.into_bytes();
    }
    if let Some(i) = parts.iter().position(|(n, _)| n == "[Content_Types].xml") {
        parts[i].1 = ct_xml.into_bytes();
    }

    let out = zip::pack(&parts);
    let mut msg = Vec::new();
    if total_changes > 0 {
        msg.push(format!("Changed {total_changes} cell{}", if total_changes == 1 { "" } else { "s" }));
    }
    if !added_sheets.is_empty() {
        msg.push(format!("added sheet{}: {}", if added_sheets.len() == 1 { "" } else { "s" }, added_sheets.join(", ")));
    }
    Ok((out, format!("{}. Formulas will recalculate when Excel opens it.", msg.join(" and "))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NS: &str = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";

    fn book(sheet: &str, styles: &str, extra: &str) -> Vec<u8> {
        zip::pack(&[
            ("[Content_Types].xml".into(), b"<Types></Types>".to_vec()),
            ("xl/workbook.xml".into(), format!("<x:workbook xmlns:x=\"m\" xmlns:q=\"{NS_REL}\">{extra}<x:sheets><x:sheet name=\"One\" sheetId=\"1\" q:id=\"rId1\"/></x:sheets></x:workbook>").into_bytes()),
            ("xl/_rels/workbook.xml.rels".into(), b"<Relationships><Relationship Id=\"rId1\" Type=\"t/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>".to_vec()),
            ("xl/worksheets/sheet1.xml".into(), format!("<worksheet {NS}><sheetData>{sheet}</sheetData></worksheet>").into_bytes()),
            ("xl/styles.xml".into(), styles.as_bytes().to_vec()),
        ])
    }

    fn part(bytes: &[u8], name: &str) -> String {
        let all = zip::unpack(bytes).unwrap();
        String::from_utf8(all.into_iter().find(|(n, _)| n == name).unwrap().1).unwrap()
    }

    fn one(sheet: &str, change: Value) -> String {
        part(&change_sheet(&book(sheet, "", ""), &change).unwrap().0, "xl/worksheets/sheet1.xml")
    }

    const STYLES: &str = "<styleSheet><fonts/><cellXfs count=\"3\"><xf numFmtId=\"0\" fontId=\"0\"/><xf numFmtId=\"0\" fontId=\"7\"><alignment wrapText=\"1\"/></xf><xf numFmtId=\"14\"/></cellXfs></styleSheet>";

    #[test]
    fn newer_functions_are_kept_the_way_excel_reads_them() {
        for (said, kept) in [
            ("XLOOKUP(A1,B:B,C:C)", "_xlfn.XLOOKUP(A1,B:B,C:C)"),
            ("sum(a1)+ifs(A1>1,2)", "sum(a1)+_xlfn.ifs(A1>1,2)"),
            ("\"IFS(\"&'IFS(x'!A1&TEXTJOIN(\",\",1,A1)", "\"IFS(\"&'IFS(x'!A1&_xlfn.TEXTJOIN(\",\",1,A1)"),
            ("_xlfn.IFS(A1,1)", "_xlfn.IFS(A1,1)"),
            ("STDEV.S(A1:A9)-STDEV(A1:A9)", "_xlfn.STDEV.S(A1:A9)-STDEV(A1:A9)"),
            ("\"é\"&\"a\"\"IFS(\"\"\"&IFNA(é,1)", "\"é\"&\"a\"\"IFS(\"\"\"&_xlfn.IFNA(é,1)"),
        ] {
            assert_eq!(stored(said).unwrap(), (kept.to_string(), false));
        }
        assert_eq!(stored("COUNTA(UNIQUE(SORT(A1:A9)))").unwrap(), ("COUNTA(_xlfn.UNIQUE(_xlfn._xlws.SORT(A1:A9)))".to_string(), true));
        assert!(stored("UNIQUE(A1:A9)").is_err());
        assert!(stored("LET(x,1,x)").is_err());
        assert!(one("", json!({"cells": [{"cell": "B2", "formula": "=COUNTA(UNIQUE(A1:A9))"}]})).contains("<f t=\"array\" ref=\"B2\">COUNTA(_xlfn.UNIQUE(A1:A9))</f>"));
    }

    #[test]
    fn formulas_that_reach_out_are_refused_everywhere() {
        for f in ["IMAGE(\"https://x\")", "webservice (A1)", "SUM(1)+HYPERLINK(\"a\")", "[book.xlsx]One!A1", "cmd|'/c calc'!A0", "STOCKHISTORY(\"A\",1)", "REGISTER.ID(\"a\",\"b\")", "PY(1)"] {
            let f = format!("={f}");
            for change in [
                json!({"cells": [{"cell": "A1", "formula": f}]}),
                json!({"cells": [{"cell": "A1", "value": f}]}),
                json!({"rows": [[f]]}),
                json!({"add_rows": [[{"formula": f}]]}),
                json!({"add_sheet": {"name": "N", "rows": [[f]]}}),
            ] {
                assert!(change_sheet(&book("", STYLES, ""), &change).unwrap_err().contains("reach outside"), "{change}");
            }
        }
    }

    #[test]
    fn dates_put_in_a_book_look_like_dates_and_keep_the_cells_own_look() {
        let rows = "<row r=\"1\"><c r=\"A1\" s=\"1\"><v>5</v></c><c r=\"B1\" s=\"2\"><v>5</v></c><c r=\"C1\" s=\"1\"><v>5</v></c></row>";
        let change = json!({"cells": [{"cell": "A1", "value": "2026-12-28"}, {"cell": "B1", "value": "2026-12-28"}, {"cell": "C1", "value": 7}, {"cell": "D1", "value": "2026-12-28"}, {"cell": "E1", "value": "0.5", "format": "percent"}]});
        let (out, _) = change_sheet(&book(rows, STYLES, ""), &change).unwrap();
        let ws = part(&out, "xl/worksheets/sheet1.xml");
        for want in ["r=\"A1\" s=\"3\"", "r=\"B1\" s=\"2\"", "r=\"C1\" s=\"1\"", "r=\"D1\" s=\"4\"", "r=\"E1\" s=\"5\"", "<v>46384</v>"] {
            assert!(ws.contains(want), "{want} in {ws}");
        }
        let st = part(&out, "xl/styles.xml");
        assert!(st.contains("<numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"yyyy-mm-dd\"/></numFmts><fonts/>"), "{st}");
        assert!(st.contains("<cellXfs count=\"6\">") && st.contains("fontId=\"7\" applyNumberFormat=\"1\"><alignment wrapText=\"1\"/></xf>"), "{st}");
        // Books that count from 1904, and books without looks.
        let (out, _) = change_sheet(&book(rows, STYLES, "<x:workbookPr date1904=\"1\"/>"), &change).unwrap();
        assert!(part(&out, "xl/worksheets/sheet1.xml").contains("<v>44922</v>"));
        assert!(one("", change).contains(">2026-12-28</t>"));
    }

    #[test]
    fn a_row_added_under_a_list_looks_like_the_list() {
        let rows = "<row r=\"1\"><c r=\"A1\" s=\"1\"/></row><row r=\"2\"><c r=\"A2\" s=\"2\"><v>1</v></c></row><row r=\"3\"><c r=\"A3\" s=\"2\"><v>1</v></c></row>";
        assert!(one(rows, json!({"add_rows": [["x"]]})).contains("<c r=\"A4\" t=\"inlineStr\" s=\"2\""));
        let head = "<row r=\"1\"><c r=\"A1\" s=\"1\"/></row>";
        assert!(one(head, json!({"add_rows": [["x"]]})).contains("<c r=\"A2\" t=\"inlineStr\""), "a heading's look isn't passed on");
    }

    #[test]
    fn hidden_and_tall_rows_without_cells_stay() {
        let out = one("<row r=\"2\" hidden=\"1\"/><row r=\"5\" ht=\"40\" customHeight=\"1\"></row>", json!({"cells": [{"cell": "A9", "value": 1}]}));
        assert!(out.contains("<row r=\"2\" hidden=\"1\"></row><row r=\"5\" ht=\"40\" customHeight=\"1\"></row><row r=\"9\">"), "{out}");
    }

    #[test]
    fn a_new_sheet_fits_a_book_with_its_own_prefixes() {
        let (out, _) = change_sheet(&book("", STYLES, ""), &json!({"add_sheet": {"name": "New", "rows": [["Day"], ["2026-12-28"]]}})).unwrap();
        let wb = part(&out, "xl/workbook.xml");
        assert!(wb.contains(&format!("<x:sheet xmlns:r=\"{NS_REL}\" name=\"New\" sheetId=\"2\" r:id=\"rId2\"/></x:sheets>")), "{wb}");
        assert!(part(&out, "xl/worksheets/sheet2.xml").contains("s=\"3\"><v>46384</v>"));
    }

    #[test]
    fn answers_he_cannot_follow_are_worked_out_again() {
        for (f, unsure) in [("A1+$B$2*SUM(C1:D9)", false), ("'My tab'!A1&\"Total\"", false), ("IF(TRUE,1E3,#N/A)", false), ("SUM(A:A)", true), ("SUM(1:3)", true), ("Total*2", true), ("OFFSET(A1,1,1)", true), ("SUM(One:Two!A1)", true)] {
            assert_eq!(vague(f), unsure, "{f}");
        }
        let rows = "<row r=\"1\"><c r=\"A1\"><v>1</v></c><c r=\"B1\"><f>SUM(A:A)</f><v>1</v></c><c r=\"C1\"><f>D1</f><v>8</v></c></row>";
        let out = one(rows, json!({"cells": [{"cell": "A1", "value": 5}]}));
        assert!(out.contains("<f>SUM(A:A)</f></c>") && out.contains("<f>D1</f><v>8</v>"), "{out}");
    }

    #[test]
    fn a_big_book_is_changed_quickly() {
        let mut rows = String::new();
        for r in 1..=20_000 {
            rows.push_str(&format!("<row r=\"{r}\"><c r=\"A{r}\"><v>{r}</v></c><c r=\"B{r}\"><f>A{r}*2</f><v>1</v></c></row>"));
        }
        let new: Vec<Value> = (0..20_000).map(|n| json!([n, "2026-12-28"])).collect();
        let from = std::time::Instant::now();
        let out = one(&rows, json!([{"rows": new}, {"add_rows": new}]));
        assert!(from.elapsed().as_secs() < 5, "{:?}", from.elapsed());
        assert!(out.contains("r=\"A40000\""));
    }
}
