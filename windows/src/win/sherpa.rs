//! The voice helper. Each model lives in its own copy of Ronin, started on first use.
//! Private pipes carry a sentence or a few seconds of speech in, a row of floats out.
use crate::{desk::Res, served, voice::{self, Pack, Sound}, wire::Stop};
use std::{ffi::{c_char, c_void, CString}, io::{self, Read, Write}, os::windows::io::OwnedHandle, process::{Child, Command, Stdio},
    ptr::null, sync::{atomic::Ordering::SeqCst, mpsc, Mutex}, time::{Duration, Instant}};
use windows::{core::{HSTRING, PCSTR}, Win32::{Foundation::HMODULE, System::LibraryLoader::*}};

struct Host {
    child: Child,
    job: Option<OwnedHandle>,
    ask: mpsc::Sender<(Vec<u8>, mpsc::Sender<Sound>)>,
}
impl Drop for Host {
    fn drop(&mut self) {
        drop(self.job.take());
        let _ = self.child.wait();
    }
}
static HIS: Mutex<Option<Host>> = Mutex::new(None);
static MINE: Mutex<Option<Host>> = Mutex::new(None);
pub fn end() {
    *HIS.lock().unwrap() = None;
    *MINE.lock().unwrap() = None;
}
fn start(pack: Pack) -> Res<Host> {
    let mut cmd = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
    // Relative model names work also when the Windows user name isn't written in English.
    cmd.arg("--voice-host").current_dir(pack.path()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let (mut child, job) = served::contained(&mut cmd, false)?;
    let (mut send, mut read) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let (ask, rx) = mpsc::channel::<(Vec<u8>, mpsc::Sender<Sound>)>();
    // When this thread ends, the input pipe closes and the helper exits.
    std::thread::Builder::new().spawn(move || {
        while let Ok((request, reply)) = rx.recv_timeout(Duration::from_secs(60)) {
            if send.write_all(&request).is_err() { break }
            let Ok((n, rate)) = header(&mut read) else { break };
            if n == 0 || n > 28_800_000 || (pack == Pack::Owner && n > 4096) || (pack == Pack::Ronin && !(8000..=96000).contains(&rate)) { break }
            let mut bytes = vec![0; n * 4];
            if read.read_exact(&mut bytes).is_err() { break }
            let samples = floats(&bytes);
            if !samples.iter().all(|v| v.is_finite()) { break }
            // Nobody may want it any more; the helper stays for the next one.
            let _ = reply.send(Sound { samples, rate });
        }
    }).map_err(|_| "I can't start the voice helper.")?;
    Ok(Host { child, job: Some(job), ask })
}
fn header(r: &mut impl Read) -> io::Result<(usize, u32)> {
    let mut h = [0; 8];
    r.read_exact(&mut h)?;
    Ok((u32::from_le_bytes(h[..4].try_into().unwrap()) as usize, u32::from_le_bytes(h[4..].try_into().unwrap())))
}
fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|v| f32::from_le_bytes(v.try_into().unwrap())).collect()
}
fn ask(pack: Pack, id: u32, data: &[u8], stop: &Stop) -> Res<Sound> {
    let mut g = if pack == Pack::Ronin { &HIS } else { &MINE }.lock().unwrap();
    if !pack.here() { return Err("Get the voice model in Settings, Voice first.".into()) }
    let mut request = (data.len() as u32).to_le_bytes().to_vec();
    request.extend(id.to_le_bytes());
    request.extend(data);
    let (tx, rx) = mpsc::channel();
    if g.as_ref().is_none_or(|h| h.ask.send((request.clone(), tx.clone())).is_err()) {
        *g = Some(start(pack)?);
        let _ = g.as_ref().unwrap().ask.send((request, tx.clone()));
    }
    drop(tx);
    let start = Instant::now();
    let error = loop {
        if stop.load(SeqCst) { return Err("Stopped.".into()) }
        if start.elapsed().as_secs() > 60 { break "The voice helper took too long." }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(sound) => return Ok(sound),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break "The voice helper couldn't use its model. Try getting it again.",
        }
    };
    *g = None;
    Err(error.into())
}
pub fn render(text: &str, c: &crate::config::Config, stop: &Stop) -> Res<Sound> {
    let mut s = ask(Pack::Ronin, c.voice as u32, text.as_bytes(), stop)?;
    s.samples = voice::treat(&s.samples, s.rate, c.pitch, c.metallic);
    Ok(s)
}
pub fn of(sound: &[f32], stop: &Stop) -> Res<Vec<f32>> {
    let bytes: Vec<u8> = sound.iter().flat_map(|v| v.to_le_bytes()).collect();
    Ok(ask(Pack::Owner, 0, &bytes, stop)?.samples)
}

// The C interface of sherpa-onnx 2.0.4 on x64 and ARM64. Unused models and reference inputs stay zero.
type Ptr = *const c_void;
type Name = *const c_char;
#[repr(C)]
struct Tts {
    vits: [usize; 7], threads: i32, debug: i32, provider: Name,
    matcha: [usize; 7], kokoro: [usize; 8], kitten: [usize; 6], zipvoice: [usize; 8], pocket: [usize; 8],
    supertonic: [Name; 7], rules: Name, sentences: i32, more_rules: Name, silence: f32,
}
#[repr(C)]
struct Generate {
    silence: f32, speed: f32, id: i32, reference: Ptr, len: i32, rate: i32, text: Name,
    steps: i32, extra: Name, phonemes: [usize; 3], tokens: [usize; 3],
}
#[repr(C)]
struct Audio { samples: *const f32, n: i32, rate: i32 }
#[repr(C)]
struct Speaker { model: Name, threads: i32, debug: i32, provider: Name }
const _: () = {
    assert!(size_of::<Tts>() == 456 && std::mem::offset_of!(Tts, supertonic) == 368);
    assert!(size_of::<Generate>() == 104 && std::mem::offset_of!(Generate, extra) == 48);
};

/// Load only the two libraries next to each other, and Windows itself. Never search the current folder or PATH.
unsafe fn library() -> Option<HMODULE> {
    let dir = voice::parts::engine();
    let name = HSTRING::from(dir.join("sherpa-onnx-c-api.dll").as_os_str());
    LoadLibraryExW(&name, None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32).ok()
}

macro_rules! call {
    ($lib:expr, $name:ident, $ty:ty) => {{
        let name = PCSTR(concat!("SherpaOnnx", stringify!($name), "\0").as_ptr());
        std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(GetProcAddress($lib, name)?)
    }};
}
unsafe fn speak(lib: HMODULE, model: &mut Ptr, id: i32, data: &[u8]) -> Option<(Vec<f32>, u32)> {
    if model.is_null() {
        let mut c: Tts = std::mem::zeroed();
        c.supertonic = [c"duration_predictor.int8.onnx", c"text_encoder.int8.onnx", c"vector_estimator.int8.onnx", c"vocoder.int8.onnx", c"tts.json", c"unicode_indexer.bin", c"voice.bin"].map(|s| s.as_ptr());
        (c.threads, c.sentences, c.silence, c.provider) = (4, 1, 0.2, c"cpu".as_ptr());
        *model = call!(lib, CreateOfflineTts, unsafe extern "C" fn(*const Tts) -> Ptr)(&c);
        if model.is_null() { return None }
    }
    let text = CString::new(data).ok()?;
    let mut g: Generate = std::mem::zeroed();
    (g.silence, g.speed, g.id, g.steps, g.extra) = (0.2, 1.05, id, 6, c"{\"lang\":\"en\"}".as_ptr());
    let make = call!(lib, OfflineTtsGenerateWithConfig, unsafe extern "C" fn(Ptr, Name, *const Generate, Ptr, Ptr) -> *const Audio);
    let a = make(*model, text.as_ptr(), &g, null(), null()).as_ref()?;
    let out = (!a.samples.is_null() && (1..=28_800_000).contains(&a.n)).then(|| (std::slice::from_raw_parts(a.samples, a.n as usize).to_vec(), a.rate as u32));
    call!(lib, DestroyOfflineTtsGeneratedAudio, unsafe extern "C" fn(*const Audio))(a);
    out
}
unsafe fn identify(lib: HMODULE, model: &mut Ptr, data: &[u8]) -> Option<(Vec<f32>, u32)> {
    if model.is_null() {
        let c = Speaker { model: c"owner.onnx".as_ptr(), threads: 1, debug: 0, provider: c"cpu".as_ptr() };
        *model = call!(lib, CreateSpeakerEmbeddingExtractor, unsafe extern "C" fn(*const Speaker) -> Ptr)(&c);
        if model.is_null() { return None }
    }
    let samples = floats(data);
    let s = call!(lib, SpeakerEmbeddingExtractorCreateStream, unsafe extern "C" fn(Ptr) -> Ptr)(*model);
    if s.is_null() { return None }
    call!(lib, OnlineStreamAcceptWaveform, unsafe extern "C" fn(Ptr, i32, *const f32, i32))(s, 16000, samples.as_ptr(), samples.len() as i32);
    call!(lib, OnlineStreamInputFinished, unsafe extern "C" fn(Ptr))(s);
    let ready = call!(lib, SpeakerEmbeddingExtractorIsReady, unsafe extern "C" fn(Ptr, Ptr) -> i32)(*model, s);
    if ready == 0 { return None }
    let n = call!(lib, SpeakerEmbeddingExtractorDim, unsafe extern "C" fn(Ptr) -> i32)(*model);
    let v = call!(lib, SpeakerEmbeddingExtractorComputeEmbedding, unsafe extern "C" fn(Ptr, Ptr) -> *const f32)(*model, s);
    if v.is_null() || !(1..=4096).contains(&n) { return None }
    let out = std::slice::from_raw_parts(v, n as usize).to_vec();
    call!(lib, SpeakerEmbeddingExtractorDestroyEmbedding, unsafe extern "C" fn(*const f32))(v);
    call!(lib, DestroyOnlineStream, unsafe extern "C" fn(Ptr))(s);
    Some((out, 0))
}

/// Only in the child. The process gives the model and library back to Windows on exit.
pub fn serve() -> io::Result<()> {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    let lib = unsafe { library() }.ok_or(io::ErrorKind::NotFound)?;
    let (mut tts, mut owner) = (null(), null());
    while let Ok((n, id)) = header(&mut input) {
        if n == 0 || n > 40 * 16000 * 4 || !matches!(id, 0 | 6 | 7 | 9) { return Err(io::ErrorKind::InvalidInput.into()) }
        let mut data = vec![0; n];
        input.read_exact(&mut data)?;
        let (v, rate) = unsafe {
            if id == 0 { identify(lib, &mut owner, &data) } else { speak(lib, &mut tts, id as i32, &data) }
        }.ok_or(io::ErrorKind::InvalidData)?;
        output.write_all(&(v.len() as u32).to_le_bytes())?;
        output.write_all(&rate.to_le_bytes())?;
        output.write_all(&v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>())?;
        output.flush()?;
    }
    Ok(())
}
