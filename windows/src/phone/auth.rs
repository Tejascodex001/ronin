use super::*;
#[cfg(windows)]
use windows::Win32::Security::Cryptography::*;

pub(crate) fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut data = [0; N];
    #[cfg(windows)]
    unsafe {
        BCryptGenRandom(None, &mut data, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().map_err(io::Error::other)?;
    }
    #[cfg(unix)]
    fs::File::open("/dev/urandom")?.read_exact(&mut data)?;
    Ok(data)
}
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}
#[cfg(windows)]
pub(crate) fn digest(key: Option<&[u8; 32]>, data: &[u8]) -> io::Result<[u8; 32]> {
    let mut out = [0; 32];
    let alg = if key.is_some() { BCRYPT_HMAC_SHA256_ALG_HANDLE } else { BCRYPT_SHA256_ALG_HANDLE };
    unsafe {
        BCryptHash(alg, key.map(|k| k.as_slice()), data, &mut out).ok().map_err(io::Error::other)?;
    }
    Ok(out)
}
#[cfg(unix)]
pub(crate) fn digest(key: Option<&[u8; 32]>, data: &[u8]) -> io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let Some(key) = key else {
        return Ok(Sha256::digest(data).into());
    };
    let pad = |x| {
        let mut b = [x; 64];
        for (a, k) in b.iter_mut().zip(key) {
            *a ^= k;
        }
        b
    };
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(data).finalize();
    Ok(Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize().into())
}
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | std::hint::black_box(x ^ y)) == 0
}
fn now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs()
}

#[derive(Clone)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub added: u64,
    pub seen: u64,
    print: [u8; 32],
}
pub(super) struct Code {
    text: String,
    pub until: Instant,
    tries: u8,
}

pub(super) fn load(file: &Path) -> io::Result<Vec<Device>> {
    let bytes = match fs::read(file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        r => r?,
    };
    let data: Value = serde_json::from_slice(&bytes)?;
    let bad = || io::Error::other("Cannot read the list of phones.");
    let mut devices = vec![];
    for d in data.as_array().ok_or_else(bad)? {
        devices.push(Device {
            id: d["id"].as_str().ok_or_else(bad)?.into(),
            name: d["name"].as_str().ok_or_else(bad)?.into(),
            added: d["added"].as_u64().ok_or_else(bad)?,
            seen: d["seen"].as_u64().ok_or_else(bad)?,
            print: serde_json::from_value(d["print"].clone())?,
        });
    }
    Ok(devices)
}
impl Phone {
    fn save(&self, devices: &[Device]) -> io::Result<()> {
        let data: Vec<_> = devices.iter().map(|d| json!({"id":d.id,"name":d.name,"added":d.added,"seen":d.seen,"print":d.print})).collect();
        let tmp = self.file.with_extension(hex(&random::<8>()?));
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let mut f = opts.create_new(true).write(true).open(&tmp)?;
        let result = f.write_all(&serde_json::to_vec(&data)?).and_then(|_| f.sync_all());
        drop(f);
        let r = result.and_then(|_| fs::rename(&tmp, &self.file));
        if r.is_err() {
            let _ = fs::remove_file(tmp);
        }
        r
    }
    pub fn devices(&self) -> Vec<Device> {
        lock(&self.state).devices.clone()
    }
    pub fn forget(&self, id: &str) -> Result<(), String> {
        let mut s = lock(&self.state);
        self.remove(&mut s, id).map_err(|e| e.to_string())
    }
    fn remove(&self, s: &mut State, id: &str) -> io::Result<()> {
        s.devices.retain(|d| d.id != id);
        for l in &s.lines {
            if l.device.get().is_some_and(|d| d == id) {
                l.close();
            }
        }
        self.signal.notify_all();
        self.save(&s.devices)
    }
    pub fn new_code(&self) -> Result<String, String> {
        let chars = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
        let text: String = random::<12>().map_err(|e| e.to_string())?.iter().map(|b| chars[(b & 31) as usize] as char).collect();
        lock(&self.state).code = Some(Code { text: text.clone(), until: Instant::now() + Duration::from_secs(300), tries: 0 });
        Ok(text)
    }
    pub fn cancel_code(&self) {
        lock(&self.state).code = None;
    }
    pub fn pairing(&self) -> bool {
        lock(&self.state).code.as_ref().is_some_and(|c| Instant::now() < c.until)
    }

    pub(super) fn pair(&self, s: &mut State, j: &Value) -> Answer {
        let Some(c) = s.code.as_mut().filter(|c| Instant::now() < c.until) else {
            return Err((403, "There is no code open. On the PC, right-click Ronin's icon beside the clock, open Phone, and click Connect a phone."));
        };
        let said: String = field(j, "code").to_uppercase().chars().filter(|c| c.is_alphanumeric()).collect();
        if !same(said.as_bytes(), c.text.as_bytes()) {
            c.tries += 1;
            if c.tries >= 7 {
                s.code = None;
            }
            return Err((403, "That code isn't right."));
        }
        if s.devices.len() >= 12 {
            return Err((403, "Twelve phones are connected already. Remove one in the menu at Ronin's icon."));
        }
        let name: String =
            field(j, "name").chars().filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')).collect();
        let name = if name.trim().is_empty() { "Phone" } else { name.trim() };
        let id = hex(&random::<8>().map_err(failed)?);
        let secret = hex(&random::<32>().map_err(failed)?);
        let print = digest(None, secret.as_bytes()).map_err(failed)?;
        s.devices.push(Device { id: id.clone(), name: name.chars().take(40).collect(), print, added: now(), seen: now() });
        if let Err(e) = self.save(&s.devices) {
            s.devices.pop();
            return Err(failed(e));
        }
        s.code = None;
        Ok(json!({"key":format!("{id}.{secret}"),"mac":self.name}))
    }
    pub(super) fn hello(&self, s: &State, j: &Value, at: SocketAddr) -> Answer {
        let n = field(j, "nonce");
        let d = s
            .devices
            .iter()
            .find(|d| d.id == field(j, "id") && (16..=128).contains(&n.chars().count()))
            .ok_or((404, "I don't know this phone."))?;
        let proof = digest(Some(&d.print), format!("{n}|{at}").as_bytes()).map_err(failed)?;
        Ok(json!({"proof":hex(&proof),"mac":self.name}))
    }
    pub(super) fn owner(&self, s: &mut State, auth: &str) -> Option<String> {
        let (id, secret) = auth.strip_prefix("Bearer ")?.split_once('.')?;
        if id.len() != 16 || secret.len() != 64 {
            return None;
        }
        let d = s.devices.iter_mut().find(|d| d.id == id)?;
        if !same(&digest(None, secret.as_bytes()).ok()?, &d.print) {
            return None;
        }
        let age = now().saturating_sub(d.seen);
        if age >= 30 * 86400 {
            let _ = self.remove(s, id);
            return None;
        }
        if age > 600 {
            d.seen = now();
            let _ = self.save(&s.devices);
        }
        Some(id.into())
    }
}
