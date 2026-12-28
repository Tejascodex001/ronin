//! Tiny WebSocket client on std::net with base64, SHA-1 and stop-aware reads.
use crate::wire::Stop;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

pub const MAX_MSG: usize = 32 * 1024 * 1024;
const WS_GUID: &[u8] = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const POLL: Duration = Duration::from_millis(50);

pub struct Ws {
    stream: TcpStream,
    buf: Vec<u8>,
    frag: Vec<u8>,
    in_frag: bool,
}

impl Ws {
    /// Connects to a loopback DevTools WebSocket and finishes the HTTP upgrade.
    pub fn connect(port: u16, path: &str, stop: &Stop, limit: Duration) -> Result<Ws, String> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let start = Instant::now();
        let mut stream = loop {
            if stop.load(SeqCst) {
                return Err("Stopped by the user.".into());
            }
            match TcpStream::connect_timeout(&addr, Duration::from_millis(200)) {
                Ok(s) => break s,
                Err(_) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(25)),
                Err(e) => return Err(format!("Could not connect to the hidden browser ({e}).")),
            }
        };
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(POLL));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

        let key = b64_encode(&rand_bytes::<16>());
        let req = format!(
            "GET {path} HTTP/1.1\r\n\
             Host: 127.0.0.1:{port}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).map_err(|e| format!("Could not talk to the hidden browser ({e})."))?;

        let mut head = Vec::with_capacity(512);
        let mut tmp = [0u8; 1024];
        let end = loop {
            if stop.load(SeqCst) {
                return Err("Stopped by the user.".into());
            }
            if start.elapsed() > limit {
                return Err("The hidden browser did not answer in time.".into());
            }
            match stream.read(&mut tmp) {
                Ok(0) => return Err("The hidden browser closed the connection.".into()),
                Ok(n) => {
                    head.extend_from_slice(&tmp[..n]);
                    if head.len() > 64 * 1024 {
                        return Err("The hidden browser sent a bad greeting.".into());
                    }
                    if let Some(p) = head.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p + 4;
                    }
                }
                Err(e) if is_timeout(&e) => continue,
                Err(e) => return Err(format!("Lost the hidden browser ({e}).")),
            }
        };

        let header = String::from_utf8_lossy(&head[..end]);
        let expect = accept_key(&key);
        if !header.starts_with("HTTP/1.1 101") && !header.starts_with("HTTP/1.0 101") {
            return Err("The hidden browser refused the control connection.".into());
        }
        let ok_accept = header.lines().any(|l| {
            let Some((k, v)) = l.split_once(':') else { return false };
            k.trim().eq_ignore_ascii_case("sec-websocket-accept") && v.trim() == expect
        });
        if !ok_accept {
            return Err("The hidden browser sent an unexpected handshake.".into());
        }

        let buf = head.split_off(end);
        Ok(Ws { stream, buf, frag: Vec::new(), in_frag: false })
    }

    pub fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.send_frame(0x1, text.as_bytes())
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
        let len = payload.len();
        let mut frame = Vec::with_capacity(len + 14);
        frame.push(0x80 | (opcode & 0x0f));
        if len < 126 {
            frame.push(0x80 | len as u8);
        } else if len <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(len as u64).to_be_bytes());
        }
        let mask = rand_bytes::<4>();
        frame.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i & 3]);
        }
        self.stream.write_all(&frame).map_err(|e| format!("Could not send a command to the browser ({e})."))
    }

    /// Reads the next complete text message. Returns Ok(None) when `deadline` passes with no message.
    pub fn recv_text(&mut self, stop: &Stop, deadline: Instant) -> Result<Option<String>, String> {
        loop {
            if stop.load(SeqCst) {
                return Err("Stopped by the user.".into());
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            let Some((fin, opcode, payload)) = self.try_read_frame()? else {
                self.fill(stop, deadline)?;
                continue;
            };
            match opcode {
                // Continuation.
                0x0 => {
                    if !self.in_frag {
                        return Err("The browser sent an unexpected message part.".into());
                    }
                    if self.frag.len().saturating_add(payload.len()) > MAX_MSG {
                        return Err("The page sent a message larger than 32 MB.".into());
                    }
                    self.frag.extend_from_slice(&payload);
                    if fin {
                        self.in_frag = false;
                        let bytes = std::mem::take(&mut self.frag);
                        return String::from_utf8(bytes).map(Some).map_err(|_| "The browser sent unreadable text.".into());
                    }
                }
                // Text.
                0x1 => {
                    if fin {
                        self.frag.clear();
                        self.in_frag = false;
                        return String::from_utf8(payload).map(Some).map_err(|_| "The browser sent unreadable text.".into());
                    }
                    if payload.len() > MAX_MSG {
                        return Err("The page sent a message larger than 32 MB.".into());
                    }
                    self.frag = payload;
                    self.in_frag = true;
                }
                // Binary: ignored by CDP, skip.
                0x2 => {
                    if !fin {
                        self.frag.clear();
                        self.in_frag = true;
                    }
                }
                // Close.
                0x8 => return Err("The hidden browser closed the page.".into()),
                // Ping -> Pong.
                0x9 => {
                    let _ = self.send_frame(0xA, &payload);
                }
                // Pong.
                0xA => {}
                _ => return Err("The browser sent an unknown frame.".into()),
            }
        }
    }

    pub fn close(&mut self) {
        let _ = self.send_frame(0x8, &[]);
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    fn try_read_frame(&mut self) -> Result<Option<(bool, u8, Vec<u8>)>, String> {
        if self.buf.len() < 2 {
            return Ok(None);
        }
        let b0 = self.buf[0];
        let b1 = self.buf[1];
        let fin = b0 & 0x80 != 0;
        let opcode = b0 & 0x0f;
        let masked = b1 & 0x80 != 0;
        let mut off = 2usize;
        let mut len = (b1 & 0x7f) as u64;
        if len == 126 {
            if self.buf.len() < 4 {
                return Ok(None);
            }
            len = u16::from_be_bytes([self.buf[2], self.buf[3]]) as u64;
            off = 4;
        } else if len == 127 {
            if self.buf.len() < 10 {
                return Ok(None);
            }
            len = u64::from_be_bytes(self.buf[2..10].try_into().unwrap());
            off = 10;
        }
        if len > MAX_MSG as u64 {
            return Err("The page sent a message larger than 32 MB.".into());
        }
        let mask_len = if masked { 4 } else { 0 };
        let total = off + mask_len + len as usize;
        if self.buf.len() < total {
            return Ok(None);
        }
        let mask = if masked { [self.buf[off], self.buf[off + 1], self.buf[off + 2], self.buf[off + 3]] } else { [0; 4] };
        let start = off + mask_len;
        let mut payload = self.buf[start..total].to_vec();
        if masked {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i & 3];
            }
        }
        self.buf.drain(..total);
        Ok(Some((fin, opcode, payload)))
    }

    fn fill(&mut self, stop: &Stop, deadline: Instant) -> Result<(), String> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        let _ = self.stream.set_read_timeout(Some(left.min(POLL).max(Duration::from_millis(1))));
        let mut tmp = [0u8; 16384];
        match self.stream.read(&mut tmp) {
            Ok(0) => Err("The hidden browser stopped unexpectedly.".into()),
            Ok(n) => {
                if self.buf.len().saturating_add(n) > MAX_MSG + 14 {
                    return Err("The page sent a message larger than 32 MB.".into());
                }
                self.buf.extend_from_slice(&tmp[..n]);
                Ok(())
            }
            Err(e) if is_timeout(&e) => {
                if stop.load(SeqCst) {
                    Err("Stopped by the user.".into())
                } else {
                    Ok(())
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(()),
            Err(e) => Err(format!("Lost the hidden browser ({e}).")),
        }
    }
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock)
}

fn rand_bytes<const N: usize>() -> [u8; N] {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = [0u8; N];
    let mut filled = 0;
    while filled < N {
        let v = RandomState::new().build_hasher().finish().to_ne_bytes();
        let take = (N - filled).min(v.len());
        out[filled..filled + take].copy_from_slice(&v[..take]);
        filled += take;
    }
    out
}

pub fn accept_key(client_key: &str) -> String {
    let mut data = Vec::with_capacity(client_key.len() + WS_GUID.len());
    data.extend_from_slice(client_key.as_bytes());
    data.extend_from_slice(WS_GUID);
    b64_encode(&sha1(&data))
}

/// SHA-1 (FIPS 180-4), used only for the WebSocket upgrade check.
pub fn sha1(input: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x67452301;
    let mut h1: u32 = 0xefcdab89;
    let mut h2: u32 = 0x98badcfe;
    let mut h3: u32 = 0x10325476;
    let mut h4: u32 = 0xc3d2e1f0;

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let tmp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (i, v) in [h0, h1, h2, h3, h4].into_iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { B64[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 4 != 0 {
        return Err("The browser sent damaged data.".into());
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for c in clean.chunks_exact(4) {
        let a = val(c[0]).ok_or("The browser sent damaged data.")?;
        let b = val(c[1]).ok_or("The browser sent damaged data.")?;
        let d = if c[2] == b'=' { None } else { Some(val(c[2]).ok_or("The browser sent damaged data.")?) };
        let e = if c[3] == b'=' { None } else { Some(val(c[3]).ok_or("The browser sent damaged data.")?) };
        let n = (a << 18) | (b << 12) | (d.unwrap_or(0) << 6) | e.unwrap_or(0);
        out.push(((n >> 16) & 0xff) as u8);
        if d.is_some() {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if e.is_some() {
            out.push((n & 0xff) as u8);
        }
    }
    Ok(out)
}
