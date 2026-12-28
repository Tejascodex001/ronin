//! Minimal zip writer and bomb-checked reader for Office packages.
use crate::fetch::safe;
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use std::collections::HashSet;
use std::io::{Read, Write};

pub const MAX_ENTRIES: usize = 8192;
pub const MAX_TOTAL: u64 = 200 * 1024 * 1024;
const BAD: &str = "This Office file is damaged or unsafe to open.";
const DOS_DATE: u16 = 0x5421; // 2022-01-01

fn u16_le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// Packs `(path, bytes)` entries into a valid ZIP archive.
pub(crate) fn pack(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    let mut count = 0u16;
    for (raw_name, data) in parts {
        let name = raw_name.trim_start_matches('/').replace('\\', "/");
        if name.is_empty() || name.len() > u16::MAX as usize || count == u16::MAX {
            continue;
        }
        let crc = crc32fast::hash(data);
        let compressed = if data.len() > 64 {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            if enc.write_all(data).is_ok() {
                enc.finish().ok().filter(|c| c.len() < data.len())
            } else {
                None
            }
        } else {
            None
        };
        let (method, body): (u16, &[u8]) = match &compressed {
            Some(c) => (8, c.as_slice()),
            None => (0, data.as_slice()),
        };
        let offset = out.len() as u32;
        let flags: u16 = if name.is_ascii() { 0 } else { 0x0800 };
        let name_b = name.as_bytes();
        // Local file header
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(body);
        // Central directory header
        cd.extend_from_slice(&0x02014b50u32.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&flags.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&DOS_DATE.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&(body.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        cd.extend_from_slice(&[0u8; 8]); // extra, comment, disk, internal attrs
        cd.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        cd.extend_from_slice(&offset.to_le_bytes());
        cd.extend_from_slice(name_b);
        count += 1;
    }
    let cd_offset = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);
    // End of central directory
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Reads all file entries from a ZIP buffer with bomb, CRC, and path-traversal checks.
pub(crate) fn unpack(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if bytes.len() < 22 {
        return Err(BAD.into());
    }
    let tail_start = bytes.len().saturating_sub(65557);
    let eocd_pos = (tail_start..=bytes.len() - 22)
        .rev()
        .find(|&i| {
            u32_le(bytes, i) == Some(0x06054b50)
                && u16_le(bytes, i + 20)
                    .is_some_and(|clen| i + 22 + clen as usize == bytes.len())
        })
        .ok_or(BAD)?;
    let disk = u16_le(bytes, eocd_pos + 4).ok_or(BAD)?;
    let cd_disk = u16_le(bytes, eocd_pos + 6).ok_or(BAD)?;
    let disk_count = u16_le(bytes, eocd_pos + 8).ok_or(BAD)?;
    let total_count = u16_le(bytes, eocd_pos + 10).ok_or(BAD)?;
    let cd_size = u32_le(bytes, eocd_pos + 12).ok_or(BAD)? as usize;
    let cd_offset = u32_le(bytes, eocd_pos + 16).ok_or(BAD)? as usize;
    if disk != 0
        || cd_disk != 0
        || disk_count != total_count
        || total_count as usize > MAX_ENTRIES
    {
        return Err(BAD.into());
    }
    let cd_end = cd_offset.checked_add(cd_size).ok_or(BAD)?;
    if cd_end > eocd_pos {
        return Err(BAD.into());
    }
    let mut pos = cd_offset;
    let mut seen = HashSet::new();
    let mut total_plain = 0u64;
    let mut out = Vec::new();
    for _ in 0..total_count {
        if pos.checked_add(46).is_none_or(|e| e > cd_end) {
            return Err(BAD.into());
        }
        if u32_le(bytes, pos) != Some(0x02014b50) {
            return Err(BAD.into());
        }
        let flags = u16_le(bytes, pos + 8).ok_or(BAD)?;
        let method = u16_le(bytes, pos + 10).ok_or(BAD)?;
        let crc = u32_le(bytes, pos + 16).ok_or(BAD)?;
        let packed = u32_le(bytes, pos + 20).ok_or(BAD)? as usize;
        let plain = u32_le(bytes, pos + 24).ok_or(BAD)? as u64;
        let name_len = u16_le(bytes, pos + 28).ok_or(BAD)? as usize;
        let extra_len = u16_le(bytes, pos + 30).ok_or(BAD)? as usize;
        let comment_len = u16_le(bytes, pos + 32).ok_or(BAD)? as usize;
        let attrs = u32_le(bytes, pos + 38).ok_or(BAD)?;
        let local_off = u32_le(bytes, pos + 42).ok_or(BAD)? as usize;
        if flags & 1 != 0 {
            return Err("This Office file is password-protected, so I can't change it.".into());
        }
        if !matches!(method, 0 | 8)
            || !matches!(attrs >> 28, 0 | 4 | 8)
            || attrs & 0x400 != 0
            || name_len > 4096
            || plain > MAX_TOTAL
        {
            return Err(BAD.into());
        }
        let name_end = pos.checked_add(46).and_then(|s| s.checked_add(name_len)).ok_or(BAD)?;
        let next_pos = name_end
            .checked_add(extra_len)
            .and_then(|s| s.checked_add(comment_len))
            .ok_or(BAD)?;
        if next_pos > cd_end {
            return Err(BAD.into());
        }
        let name_bytes = &bytes[pos + 46..name_end];
        let name = std::str::from_utf8(name_bytes).map_err(|_| BAD)?;
        if !safe(name) {
            return Err(BAD.into());
        }
        pos = next_pos;
        if name.ends_with('/') {
            continue;
        }
        if !seen.insert(name.to_string()) {
            return Err(BAD.into());
        }
        // Check local header and bounds.
        let lh_end = local_off.checked_add(30).ok_or(BAD)?;
        if lh_end > bytes.len() || u32_le(bytes, local_off) != Some(0x04034b50) {
            return Err(BAD.into());
        }
        let l_method = u16_le(bytes, local_off + 8).ok_or(BAD)?;
        let l_name_len = u16_le(bytes, local_off + 26).ok_or(BAD)? as usize;
        let l_extra_len = u16_le(bytes, local_off + 28).ok_or(BAD)? as usize;
        if l_method != method || l_name_len != name_len {
            return Err(BAD.into());
        }
        let l_name_end = lh_end.checked_add(l_name_len).ok_or(BAD)?;
        let data_start = l_name_end.checked_add(l_extra_len).ok_or(BAD)?;
        let data_end = data_start.checked_add(packed).ok_or(BAD)?;
        if data_end > bytes.len() || &bytes[lh_end..l_name_end] != name_bytes {
            return Err(BAD.into());
        }
        let room = MAX_TOTAL.checked_sub(total_plain).ok_or(BAD)?;
        let cap = plain.min(room);
        let raw = &bytes[data_start..data_end];
        let mut data = Vec::new();
        if method == 0 {
            if raw.len() as u64 != plain || raw.len() as u64 > room {
                return Err(BAD.into());
            }
            data.extend_from_slice(raw);
        } else {
            let mut dec = DeflateDecoder::new(raw).take(cap.saturating_add(1));
            dec.read_to_end(&mut data).map_err(|_| BAD)?;
            if data.len() as u64 != plain || data.len() as u64 > room {
                return Err(BAD.into());
            }
        }
        if crc32fast::hash(&data) != crc {
            return Err(BAD.into());
        }
        total_plain = total_plain.checked_add(data.len() as u64).ok_or(BAD)?;
        if total_plain > MAX_TOTAL {
            return Err(BAD.into());
        }
        out.push((name.to_string(), data));
    }
    Ok(out)
}
