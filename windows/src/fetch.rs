//! Only a complete, checked file gets its final name.
use crate::{
    desk::Res,
    wire::{self, Stop},
};
use std::{
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::Ordering::SeqCst,
    time::Duration,
};

pub struct File {
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}
#[cfg(windows)]
mod platform {
    use super::*;
    use windows::{
        core::HSTRING,
        Win32::{Security::Cryptography::*, Storage::FileSystem::GetDiskFreeSpaceExW},
    };
    pub fn free(p: &Path) -> Res<u64> {
        let mut n = 0;
        unsafe {
            GetDiskFreeSpaceExW(&HSTRING::from(p.as_os_str()), Some(&mut n), None, None)
                .map_err(|_| "Cannot check free space.")?
        }
        Ok(n)
    }
    pub struct Hash(BCRYPT_HASH_HANDLE);
    impl Hash {
        pub fn new() -> Res<Self> {
            let mut h = BCRYPT_HASH_HANDLE::default();
            unsafe {
                BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0)
                    .ok()
                    .map_err(|_| "Cannot start the file check.")?
            }
            Ok(Self(h))
        }
        pub fn add(&mut self, b: &[u8]) -> Res<()> {
            unsafe {
                BCryptHashData(self.0, b, 0)
                    .ok()
                    .map_err(|_| "Cannot check the file.".into())
            }
        }
        pub fn finish(self) -> Res<[u8; 32]> {
            let mut out = [0; 32];
            unsafe {
                BCryptFinishHash(self.0, &mut out, 0)
                    .ok()
                    .map_err(|_| "Cannot finish the file check.")?
            }
            Ok(out)
        }
    }
    impl Drop for Hash {
        fn drop(&mut self) {
            unsafe {
                let _ = BCryptDestroyHash(self.0);
            }
        }
    }
}
#[cfg(not(windows))]
mod platform {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::os::unix::ffi::OsStrExt;
    pub fn free(p: &Path) -> Res<u64> {
        let s = std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| "Invalid folder.")?;
        unsafe {
            let mut v: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(s.as_ptr(), &mut v) != 0 {
                return Err("Cannot check free space.".into());
            }
            Ok((v.f_bavail as u64).saturating_mul(v.f_frsize as u64))
        }
    }
    pub struct Hash(Sha256);
    impl Hash {
        pub fn new() -> Res<Self> {
            Ok(Self(Sha256::new()))
        }
        pub fn add(&mut self, b: &[u8]) -> Res<()> {
            self.0.update(b);
            Ok(())
        }
        pub fn finish(self) -> Res<[u8; 32]> {
            Ok(self.0.finalize().into())
        }
    }
}
/// The SHA-256 of something small.
pub fn sum(b: &[u8]) -> Res<[u8; 32]> {
    let mut h = platform::Hash::new()?;
    h.add(b)?;
    h.finish()
}
fn ioerr(e: io::Error) -> String {
    e.to_string()
}
fn check(stop: &Stop) -> Res<()> {
    if stop.load(SeqCst) {
        Err("Stopped.".into())
    } else {
        Ok(())
    }
}
fn space(dir: &Path, need: u64) -> Res<()> {
    if platform::free(dir)? < need.saturating_add(1_000_000_000) {
        return Err("There is not enough free space for the download and 1 GB to spare.".into());
    }
    Ok(())
}
fn discard(part: &Path) -> Res<()> {
    fs::remove_file(part).map_err(ioerr)?;
    Err("The file had the wrong length or checksum. The partial download was removed.".into())
}
fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    m.is_symlink()
}
pub fn get(f: &File, to: &Path, stop: &Stop, at: &mut dyn FnMut(u64)) -> Res<()> {
    check(stop)?;
    let dir = to
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(ioerr)?;
    let mut name = to.as_os_str().to_owned();
    name.push(".part");
    let part = Path::new(&name);
    for p in [to, part] {
        if let Ok(m) = p.symlink_metadata() {
            if linked(&m) || !m.is_file() {
                return Err("Choose a plain file for the download.".into());
            }
            if p == to && m.len() == f.size {
                at(f.size);
                return Ok(());
            }
        }
    }
    let secure = f.url.starts_with("https://");
    if !(secure || cfg!(test) && f.url.starts_with("http://127.0.0.1:")) {
        return Err("The download needs a secure address.".into());
    }
    let mut pos = part.metadata().map_or(0, |m| m.len());
    if pos > f.size {
        return discard(part);
    }
    space(dir, f.size - pos)?;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(part)
        .map_err(ioerr)?;
    let mut hash = platform::Hash::new()?;
    let mut buf = vec![0; 128 * 1024];
    let mut left = pos;
    while left > 0 {
        check(stop)?;
        let n = left.min(buf.len() as u64) as usize;
        file.read_exact(&mut buf[..n]).map_err(ioerr)?;
        hash.add(&buf[..n])?;
        left -= n as u64;
    }
    at(pos);
    let agent = wire::agent(stop, 5);
    let mut invalid = false;
    for attempt in 0..4 {
        check(stop)?;
        if pos == f.size {
            break;
        }
        if attempt > 0 {
            for _ in 0..if cfg!(test) { 1 } else { 10 * attempt } {
                check(stop)?;
                std::thread::sleep(Duration::from_millis(40))
            }
        }
        let mut req = agent
            .get(f.url)
            .config()
            .https_only(secure)
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build()
            .header("Accept-Encoding", "identity");
        if pos != 0 {
            req = req.header("Range", format!("bytes={pos}-"))
        }
        let Ok(mut response) = req.call() else {
            continue;
        };
        match response.status().as_u16() {
            200 if pos != 0 => {
                file.set_len(0).map_err(ioerr)?;
                file.rewind().map_err(ioerr)?;
                space(dir, f.size)?;
                hash = platform::Hash::new()?;
                pos = 0;
                at(0);
            }
            200 => {}
            206 if response
                .headers()
                .get("Content-Range")
                .and_then(|h| h.to_str().ok())
                == Some(&format!("bytes {pos}-{}/{}", f.size - 1, f.size)) => {}
            206 | 416 => {
                invalid = true;
                break;
            }
            408 | 429 | 500..=599 => continue,
            n => return Err(format!("The download server answered {n}.")),
        }
        if response
            .headers()
            .get("Content-Length")
            .and_then(|s| s.to_str().ok()?.parse::<u64>().ok())
            .is_some_and(|n| n != f.size - pos)
        {
            invalid = true;
            break;
        }
        let mut input = response.body_mut().as_reader();
        loop {
            check(stop)?;
            let n = match input.read(&mut buf) {
                Ok(0) => {
                    invalid = pos != f.size;
                    break;
                }
                Err(_) => break,
                Ok(n) => n,
            };
            if n as u64 > f.size - pos {
                invalid = true;
                break;
            }
            file.write_all(&buf[..n]).map_err(ioerr)?;
            hash.add(&buf[..n])?;
            pos += n as u64;
            at(pos);
        }
        if invalid {
            break;
        }
    }
    check(stop)?;
    drop(file);
    if invalid {
        return discard(part);
    }
    if pos != f.size {
        return Err("The connection broke. Try again to resume the download.".into());
    }
    let actual: String = hash.finish()?.iter().map(|v| format!("{v:02x}")).collect();
    if !actual.eq_ignore_ascii_case(f.sha256) {
        return discard(part);
    }
    check(stop)?;
    fs::rename(part, to).map_err(ioerr)
}

const BAD: &str = "The archive is damaged or unsafe.";
fn word(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn long(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
pub(crate) fn safe(name: &str) -> bool {
    !name.contains(['\\', ':', '\0'])
        && name.trim_end_matches('/').split('/').all(|s| {
            let stem = s
                .split('.')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_uppercase();
            !s.is_empty()
                && !s.ends_with([' ', '.'])
                && !matches!(
                    stem.as_str(),
                    "CON" | "AUX" | "NUL" | "PRN" | "CONIN$" | "CONOUT$"
                )
                && !stem
                    .strip_prefix("COM")
                    .or_else(|| stem.strip_prefix("LPT"))
                    .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
        })
}
fn folder(p: &Path) -> Res<()> {
    if !p.exists() {
        fs::create_dir(p).map_err(ioerr)?
    }
    let m = p.symlink_metadata().map_err(ioerr)?;
    if linked(&m) || !m.is_dir() {
        return Err(BAD.into());
    }
    Ok(())
}
/// Read the directory first. Local headers alone do not tell us about links.
pub fn unzip(zip: &Path, into: &Path, want: &dyn Fn(&str) -> bool) -> Res<()> {
    let mut z = fs::File::open(zip).map_err(ioerr)?;
    let size = z.metadata().map_err(ioerr)?.len();
    let mut tail = vec![0; size.min(65557) as usize];
    z.seek(SeekFrom::End(-(tail.len() as i64))).map_err(ioerr)?;
    z.read_exact(&mut tail).map_err(ioerr)?;
    let e = tail
        .windows(22)
        .rfind(|w| long(w, 0) == 0x06054b50)
        .ok_or(BAD)?;
    let count = word(e, 10);
    if count > 8192 || word(e, 8) != count || long(e, 4) != 0 {
        return Err(BAD.into());
    }
    z.seek(SeekFrom::Start(long(e, 16) as _)).map_err(ioerr)?;
    fs::create_dir_all(into).map_err(ioerr)?;
    folder(into)?;
    let mut total = 0u64;
    for _ in 0..count {
        let mut c = [0; 46];
        z.read_exact(&mut c).map_err(ioerr)?;
        let (method, packed, plain, attrs) = (
            word(&c, 10),
            long(&c, 20) as u64,
            long(&c, 24) as u64,
            long(&c, 38),
        );
        total += plain;
        if long(&c, 0) != 0x02014b50
            || word(&c, 8) & 1 != 0
            || !matches!(method, 0 | 8)
            || !matches!(attrs >> 28, 0 | 4 | 8)
            || attrs & 0x400 != 0
            || total > 2 << 30
            || plain > 1 << 30
            || word(&c, 28) > 4096
        {
            return Err(BAD.into());
        }
        let mut bytes = vec![0; word(&c, 28) as usize];
        z.read_exact(&mut bytes).map_err(ioerr)?;
        let name = std::str::from_utf8(&bytes).map_err(|_| BAD)?;
        if !safe(name) {
            return Err(BAD.into());
        }
        let next = z
            .seek(SeekFrom::Current(word(&c, 30) as i64 + word(&c, 32) as i64))
            .map_err(ioerr)?;
        if name.ends_with('/') || !want(name) {
            continue;
        }
        z.seek(SeekFrom::Start(long(&c, 42) as _)).map_err(ioerr)?;
        let mut l = [0; 30];
        z.read_exact(&mut l).map_err(ioerr)?;
        if long(&l, 0) != 0x04034b50
            || word(&l, 8) != method
            || word(&l, 26) as usize != bytes.len()
        {
            return Err(BAD.into());
        }
        let mut local = vec![0; bytes.len()];
        z.read_exact(&mut local).map_err(ioerr)?;
        if local != bytes {
            return Err(BAD.into());
        }
        z.seek(SeekFrom::Current(word(&l, 28) as i64))
            .map_err(ioerr)?;
        let mut dest = into.to_path_buf();
        let mut parts = name.split('/').peekable();
        while let Some(s) = parts.next() {
            dest.push(s);
            if parts.peek().is_some() {
                folder(&dest)?
            }
        }
        let mut out = fs::File::create_new(&dest).map_err(ioerr)?;
        let input = (&mut z).take(packed);
        let mut stream: Box<dyn Read + '_> = if method == 8 {
            Box::new(flate2::read::DeflateDecoder::new(input))
        } else {
            Box::new(input)
        };
        let result = (|| {
            let mut buf = [0; 32768];
            let mut n = 0u64;
            let mut crc = crc32fast::Hasher::new();
            loop {
                let k = stream.read(&mut buf).map_err(ioerr)?;
                if k == 0 {
                    break;
                }
                n += k as u64;
                if n > plain {
                    return Err(BAD.to_string());
                }
                crc.update(&buf[..k]);
                out.write_all(&buf[..k]).map_err(ioerr)?;
            }
            if n != plain || crc.finalize() != long(&c, 16) {
                return Err(BAD.to_string());
            }
            Ok(())
        })();
        drop(stream);
        drop(out);
        if result.is_err() {
            let _ = fs::remove_file(&dest);
            result?
        }
        z.seek(SeekFrom::Start(next)).map_err(ioerr)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::atomic::AtomicUsize,
    };
    fn temp() -> std::path::PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "fetch-{}-{}",
            std::process::id(),
            N.fetch_add(1, SeqCst)
        ));
        fs::create_dir(&p).unwrap();
        p
    }
    const FULL: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc";
    const CUT: &str = "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\na";
    const REST:&str="HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 1-2/3\r\nContent-Length: 2\r\nConnection: close\r\n\r\nbc";
    fn serve(lines: Vec<(bool, &'static str)>) -> File {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let url =
            Box::leak(format!("http://{}/file", socket.local_addr().unwrap()).into_boxed_str());
        std::thread::spawn(move || {
            for (resume, reply) in lines {
                let (mut stream, _) = socket.accept().unwrap();
                let range = BufReader::new(&stream)
                    .lines()
                    .map(Result::unwrap)
                    .take_while(|s| !s.is_empty())
                    .any(|s| s.eq_ignore_ascii_case("range: bytes=1-"));
                if resume == range {
                    stream.write_all(reply.as_bytes()).unwrap()
                }
            }
        });
        File {
            url,
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        }
    }
    #[test]
    fn download() {
        for (partial, lines) in [
            (false, vec![(false, FULL)]),
            (true, vec![(true, REST)]),
            (true, vec![(true, FULL)]),
            (false, vec![(false, CUT), (true, REST)]),
        ] {
            let dir = temp();
            let path = dir.join("data");
            if partial {
                fs::write(dir.join("data.part"), "a").unwrap()
            }
            let f = serve(lines);
            for _ in 0..2 {
                get(&f, &path, &Stop::default(), &mut |_| {}).unwrap()
            }
            assert_eq!(fs::read(&path).unwrap(), b"abc");
            fs::remove_dir_all(dir).unwrap()
        }
    }
    #[test]
    fn damage_and_stop() {
        let dir = temp();
        let path = dir.join("data");
        let part = dir.join("data.part");
        for bad_size in [true, false] {
            let mut f = serve(vec![(false, FULL)]);
            if bad_size {
                f.size = 4
            } else {
                f.sha256 = "wrong"
            }
            assert!(get(&f, &path, &Stop::default(), &mut |_| {}).is_err());
            assert!(!path.exists() && !part.exists())
        }
        let stop = Stop::default();
        let f = serve(vec![(false, CUT)]);
        assert!(get(&f, &path, &stop, &mut |n| if n > 0 {
            stop.store(true, SeqCst)
        })
        .is_err());
        assert_eq!(fs::read(part).unwrap(), b"a");
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap()
    }
    fn archive(name: &str, link: bool, deflate: bool) -> Vec<u8> {
        let mut data = b"abc".to_vec();
        if deflate {
            let mut enc = flate2::write::DeflateEncoder::new(vec![], Default::default());
            enc.write_all(&data).unwrap();
            data = enc.finish().unwrap()
        }
        let mut l = [0u8; 30];
        l[..4].copy_from_slice(b"PK\x03\x04");
        l[8] = if deflate { 8 } else { 0 };
        l[14..18].copy_from_slice(&crc32fast::hash(b"abc").to_le_bytes());
        l[18] = data.len() as u8;
        l[22] = 3;
        l[26] = name.len() as u8;
        let mut c = [0u8; 46];
        c[..4].copy_from_slice(b"PK\x01\x02");
        c[6..30].copy_from_slice(&l[4..28]);
        if link {
            c[41] = 0xa0
        }
        let mut e = [0u8; 22];
        e[..4].copy_from_slice(b"PK\x05\x06");
        e[8] = 1;
        e[10] = 1;
        e[12] = 46 + name.len() as u8;
        e[16] = 30 + name.len() as u8 + data.len() as u8;
        [&l[..], name.as_bytes(), &data, &c, name.as_bytes(), &e].concat()
    }
    #[test]
    fn archives() {
        let dir = temp();
        let zip = dir.join("test.zip");
        let out = dir.join("out");
        for name in [
            "../x",
            "/tmp/x",
            "a/../x",
            "C:/x",
            "file:stream",
            "a\\b",
            "a/./x",
            "con.txt",
            "x. ",
            "link",
        ] {
            fs::write(&zip, archive(name, name == "link", false)).unwrap();
            assert!(unzip(&zip, &out, &|_| true).is_err(), "{name}");
        }
        for name in ["bin/a", "bin/b"] {
            fs::write(&zip, archive(name, false, name.ends_with('b'))).unwrap();
            unzip(&zip, &out, &|_| false).unwrap();
            assert!(!out.join(name).exists());
            unzip(&zip, &out, &|_| true).unwrap();
            assert_eq!(fs::read(out.join(name)).unwrap(), b"abc")
        }
        fs::remove_dir_all(dir).unwrap()
    }
    #[test]
    fn guards_download_and_zip() {
        let dir = temp();
        // space() requires 1 GB reserve beyond the requested size.
        let free = platform::free(&dir).unwrap();
        assert!(space(&dir, free).is_err());
        // https-only outside loopback test server.
        let plain = File { url: "http://example.invalid/f", size: 3, sha256: "" };
        assert!(get(&plain, &dir.join("x"), &Stop::default(), &mut |_| {}).unwrap_err().contains("secure"));
        // Oversized partial file is discarded.
        let p = dir.join("over");
        let part = dir.join("over.part");
        fs::write(&part, b"abcd").unwrap();
        let f = serve(vec![]);
        assert!(get(&f, &p, &Stop::default(), &mut |_| {}).is_err() && !part.exists());
        // Bad Content-Range on 206 is rejected and discarded.
        fs::write(&part, b"a").unwrap();
        let f = serve(vec![(true, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-2/3\r\nContent-Length: 2\r\nConnection: close\r\n\r\nbc")]);
        assert!(get(&f, &p, &Stop::default(), &mut |_| {}).is_err() && !part.exists());
        // Mismatched Content-Length on 200 is rejected and discarded.
        let f = serve(vec![(false, "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nabc")]);
        assert!(get(&f, &p, &Stop::default(), &mut |_| {}).is_err() && !part.exists());
        // Oversized streamed body without Content-Length is rejected before reporting > size.
        let mut max_seen = 0;
        let f = serve(vec![(false, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabcd")]);
        assert!(get(&f, &p, &Stop::default(), &mut |n| max_seen = max_seen.max(n)).is_err() && !part.exists());
        assert!(max_seen <= 3);

        let zip = dir.join("bad.zip");
        let out = dir.join("out");
        // Entry count > 8192 rejected with BAD (not EOF).
        let mut eocd = [0u8; 22];
        eocd[..4].copy_from_slice(b"PK\x05\x06");
        eocd[8..10].copy_from_slice(&8193u16.to_le_bytes());
        eocd[10..12].copy_from_slice(&8193u16.to_le_bytes());
        fs::write(&zip, eocd).unwrap();
        assert_eq!(unzip(&zip, &out, &|_| true), Err(BAD.into()));
        // Encrypted entry rejected.
        let mut enc = archive("a", false, false);
        let cd = enc.len() - 22 - 47;
        enc[cd + 8] |= 1;
        fs::write(&zip, &enc).unwrap();
        assert!(unzip(&zip, &out, &|_| true).is_err());
        // Bad CRC rejected and extracted file removed.
        let mut bad_crc = archive("a", false, false);
        let cd = bad_crc.len() - 22 - 47;
        bad_crc[cd + 16] ^= 0xff;
        fs::write(&zip, &bad_crc).unwrap();
        assert!(unzip(&zip, &out, &|_| true).is_err() && !out.join("a").exists());
        // Local name mismatch rejected.
        let mut mismatch = archive("a", false, false);
        mismatch[30] = b'b';
        fs::write(&zip, &mismatch).unwrap();
        assert!(unzip(&zip, &out, &|_| true).is_err());
        // Total uncompressed size > 2 GiB rejected before extraction (even when want is false).
        let mut cds = vec![];
        for i in 0..3u8 {
            let mut c = [0u8; 46];
            c[..4].copy_from_slice(b"PK\x01\x02");
            c[24..28].copy_from_slice(&900_000_000u32.to_le_bytes());
            c[28] = 1;
            cds.extend_from_slice(&c);
            cds.push(b'a' + i);
        }
        let mut e = [0u8; 22];
        e[..4].copy_from_slice(b"PK\x05\x06");
        e[8..10].copy_from_slice(&3u16.to_le_bytes());
        e[10..12].copy_from_slice(&3u16.to_le_bytes());
        e[12..16].copy_from_slice(&(cds.len() as u32).to_le_bytes());
        cds.extend_from_slice(&e);
        fs::write(&zip, cds).unwrap();
        assert_eq!(unzip(&zip, &out, &|_| false), Err(BAD.into()));
        fs::remove_dir_all(dir).unwrap();
    }
}
