//! The models for his voice, for yours and for hearing use the same small CPU library. The MT build includes the Microsoft C++ runtime.
use crate::{config, desk::Res, fetch::{self, File}, wire::Stop};
use std::{fs, io::Read, path::{Path, PathBuf}, sync::{atomic::Ordering::SeqCst, Mutex}, time::Instant};

#[cfg(not(target_arch = "aarch64"))]
const ENGINE: File = File {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-MinSizeRel-lib.tar.bz2",
    size: 7_360_023,
    sha256: "dc8e8538f9687a0339898f9221c7d38c75d30295ca338bdc7ce3eec0225b55e5",
};
#[cfg(target_arch = "aarch64")]
const ENGINE: File = File {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-arm64-shared-MT-MinSizeRel-lib.tar.bz2",
    size: 7_110_513,
    sha256: "f439ab02170c1781fa3da8fc41626ff9725b50b33d5dfb6462f20b50eda6989b",
};
const RONIN: File = File {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2",
    size: 128_774_318,
    sha256: "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
};
const OWNER: File = File {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_zh_en_16k-common_advanced.onnx",
    size: 28_281_165,
    sha256: "53cab20ba8f2eb2f6e2d89ecc18e88ef3222169b61b4419cbc13666744a4574b",
};
/// Parakeet Ultra by Moondream, made from NVIDIA's Parakeet TDT 0.6B v3, CC-BY-4.0.
const EARS: File = File {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-ultra-int8.tar.bz2",
    size: 487_805_035,
    sha256: "daf0c8a415d98707b4d0815387d9fce02449725710f7447062578a5dd823d50b",
};
const DLLS: &[&str] = &["sherpa-onnx-c-api.dll", "onnxruntime.dll", "onnxruntime_providers_shared.dll"];
const FILES: &[&str] = &["duration_predictor.int8.onnx", "text_encoder.int8.onnx", "vector_estimator.int8.onnx", "vocoder.int8.onnx", "tts.json", "unicode_indexer.bin", "voice.bin", "LICENSE"];
const HEARS: &[&str] = &["encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt", "ort.config", "README.md"];
static BUSY: Mutex<()> = Mutex::new(());

pub fn folder() -> PathBuf {
    config::trial().map_or_else(real, |t| t.join("voice"))
}
fn real() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(p) if cfg!(windows) => PathBuf::from(p).join("Ronin"),
        _ => config::dir(),
    }.join("voice")
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pack { Ronin, Owner, Ears }
fn complete(dir: &Path, files: &[&str]) -> bool {
    files.iter().all(|name| dir.join(name).metadata().is_ok_and(|m| m.is_file() && m.len() > 0))
}
/// A test that talks to him uses the real one, as it does the real hearing.
pub fn engine() -> PathBuf { if std::env::var_os("RONIN_MIC").is_some() { real() } else { folder() }.join("sherpa-2.0.4") }
impl Pack {
    pub fn path(self) -> PathBuf {
        match self {
            Self::Ronin => folder().join("supertonic"),
            Self::Owner => folder().join("owner"),
            Self::Ears => crate::ear::dir().join("parakeet"),
        }
    }
    fn ready(self) -> bool {
        match self {
            Self::Ronin => complete(&self.path(), FILES),
            Self::Ears => complete(&self.path(), HEARS),
            Self::Owner => self.path().join("owner.onnx").metadata().is_ok_and(|m| m.len() == OWNER.size),
        }
    }
    pub fn here(self) -> bool { self.ready() && complete(&engine(), DLLS) }
    fn bytes(self, need_engine: bool, need_model: bool) -> u64 {
        let model = match self { Self::Ronin => RONIN.size, Self::Owner => OWNER.size, Self::Ears => EARS.size };
        need_engine as u64 * ENGINE.size + need_model as u64 * model
    }
    pub fn size(self) -> String {
        format!("{} MB", self.bytes(!complete(&engine(), DLLS), !self.ready()).div_ceil(1_000_000))
    }
    /// Only from the Get button or the Windows build's probe. A stopped download can be resumed.
    pub fn get(self, stop: &Stop, tell: &mut dyn FnMut(f64)) -> Res<()> {
        let _guard = BUSY.try_lock().map_err(|_| "He is getting another voice model. Try again in a moment.")?;
        let need = !complete(&engine(), DLLS);
        let total = self.bytes(need, !self.ready()).max(1);
        let mut last = None::<Instant>;
        let mut far = |n: u64| {
            if last.is_none_or(|t| t.elapsed().as_millis() >= 400) || n == total {
                last = Some(Instant::now());
                tell(n as f64 / total as f64)
            }
        };
        if need { install(&ENGINE, &engine(), DLLS, stop, &mut far)? }
        if !self.ready() {
            let mut progress = |n| far(n + if need { ENGINE.size } else { 0 });
            match self {
                Self::Ronin => install(&RONIN, &self.path(), FILES, stop, &mut progress)?,
                Self::Ears => install(&EARS, &self.path(), HEARS, stop, &mut progress)?,
                Self::Owner => fetch::get(&OWNER, &self.path().join("owner.onnx"), stop, &mut progress)?,
            }
        }
        Ok(())
    }
}

/// Take only regular files by name. Nothing in the archive gets to choose where we write.
fn install(f: &File, dir: &Path, names: &[&str], stop: &Stop, far: &mut dyn FnMut(u64)) -> Res<()> {
    let archive = dir.join("download");
    fetch::get(f, &archive, stop, far)?;
    let unpack = || -> std::io::Result<()> {
        let input = bzip2::read::BzDecoder::new(fs::File::open(&archive)?);
        let mut buf = vec![0; 128 * 1024];
        for file in tar::Archive::new(input).entries()? {
            let mut file = file?;
            if !file.header().entry_type().is_file() { continue }
            let path = file.path()?;
            let Some(name) = path.file_name().and_then(|s| s.to_str()).filter(|s| names.contains(s)) else { continue };
            let to = dir.join(name);
            let tmp = dir.join("unpacking");
            let _ = fs::remove_file(&tmp);
            let mut out = fs::File::create_new(&tmp)?;
            loop {
                if stop.load(SeqCst) { return Err(std::io::Error::other("Stopped.")) }
                let n = file.read(&mut buf)?;
                if n == 0 { break }
                std::io::Write::write_all(&mut out, &buf[..n])?;
            }
            drop(out);
            fs::rename(tmp, to)?;
        }
        Ok(())
    };
    let r = unpack();
    let _ = fs::remove_file(dir.join("unpacking"));
    if stop.load(SeqCst) { return Err("Stopped.".into()) }
    let _ = fs::remove_file(archive);
    r.map_err(|e| format!("I can't unpack the voice model: {e}"))?;
    complete(dir, names).then_some(()).ok_or("Part of the voice model is missing.".into())
}

#[test]
fn the_two_share_one_engine() {
    assert_eq!(Pack::Ronin.bytes(true, true) + Pack::Owner.bytes(false, true), ENGINE.size + 157_055_483);
    assert_eq!(Pack::Owner.bytes(true, false), ENGINE.size);
    assert_eq!(Pack::Owner.bytes(false, false), 0);
    for f in [ENGINE, RONIN, OWNER, EARS] {
        assert!(f.url.starts_with("https://github.com/k2-fsa/") && f.sha256.len() == 64);
    }
}
