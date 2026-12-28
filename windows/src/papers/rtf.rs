use super::*;

pub(super) fn ansi(c: u8) -> char {
    if (128..160).contains(&c) {
        "€�‚ƒ„…†‡ˆ‰Š‹Œ�Ž��‘’“”•–—˜™š›œ�žŸ".chars().nth((c - 128) as usize).unwrap_or('�')
    } else {
        c as char
    }
}
pub(super) fn parse(b: &[u8]) -> Res<String> {
    if !b.starts_with(b"{\\rtf") {
        return Err(BAD.into());
    }
    let mut stack = vec![];
    let (mut ignore, mut uc, mut skip) = (false, 1, 0);
    let mut s = Vec::<u16>::new();
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        i += 1;
        let ch = match c {
            b'{' => {
                if stack.len() >= 128 {
                    return Err(BIG.into());
                }
                stack.push((ignore, uc));
                skip = 0;
                continue;
            }
            b'}' => {
                (ignore, uc) = stack.pop().ok_or(BAD)?;
                skip = 0;
                continue;
            }
            b'\r' | b'\n' => continue,
            b'\\' => {
                let token = *b.get(i).ok_or(BAD)?;
                i += 1;
                match token {
                    b'*' => {
                        ignore = true;
                        continue;
                    }
                    b'\'' => {
                        let hex = std::str::from_utf8(b.get(i..i + 2).ok_or(BAD)?).map_err(|_| BAD)?;
                        i += 2;
                        ansi(u8::from_str_radix(hex, 16).map_err(|_| BAD)?)
                    }
                    b'{' | b'}' | b'\\' => token as char,
                    b'~' => ' ',
                    b'_' => '-',
                    _ if token.is_ascii_alphabetic() => {
                        let start = i - 1;
                        while b.get(i).is_some_and(u8::is_ascii_alphabetic) {
                            i += 1
                        }
                        let word = &b[start..i];
                        let start = i;
                        if b.get(i) == Some(&b'-') {
                            i += 1
                        }
                        while b.get(i).is_some_and(u8::is_ascii_digit) {
                            i += 1
                        }
                        let n = if i == start {
                            1
                        } else {
                            std::str::from_utf8(&b[start..i]).map_err(|_| BAD)?.parse::<i32>().map_err(|_| BAD)?
                        };
                        if b.get(i) == Some(&b' ') {
                            i += 1
                        }
                        match word {
                            b"fonttbl" | b"colortbl" | b"stylesheet" | b"info" | b"pict" | b"object" | b"fldinst" | b"deleted"
                            | b"listtable" | b"listoverridetable" | b"filetbl" | b"datastore" => {
                                ignore = true;
                                continue;
                            }
                            b"bin" => {
                                if n < 0 || n as usize > b.len() - i {
                                    return Err(BAD.into());
                                }
                                i += n as usize;
                                continue;
                            }
                            b"uc" => {
                                uc = n.clamp(0, 255);
                                continue;
                            }
                            b"u" => {
                                if !ignore {
                                    s.push(n as u16)
                                }
                                skip = uc;
                                continue;
                            }
                            b"line" | b"par" | b"row" => '\n',
                            b"tab" | b"cell" => '\t',
                            b"bullet" => '•',
                            b"emdash" => '—',
                            b"endash" => '–',
                            b"lquote" => '‘',
                            b"rquote" => '’',
                            b"ldblquote" => '“',
                            b"rdblquote" => '”',
                            _ => continue,
                        }
                    }
                    b'\n' | b'\r' => '\n',
                    _ => continue,
                }
            }
            _ => ansi(c),
        };
        if skip > 0 {
            skip -= 1
        } else if !ignore {
            s.push(ch as u16)
        }
    }
    if !stack.is_empty() {
        return Err(BAD.into());
    }
    Ok(String::from_utf16_lossy(&s))
}
