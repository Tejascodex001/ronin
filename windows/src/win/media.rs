//! Media Foundation. Read one track at a time and write H.264 and AAC together.
use super::{err, letters, Apartment};
use crate::{desk::Res, film::{self, paint::{self, Frame, Ink, Painter, Reel}, Cuts, Facts, Picture, Plan, Size, Sound, View}, text::first, wire::Stop};
use std::{collections::HashMap, fs, path::Path, time::Instant};
use windows::{core::{GUID, HSTRING, Result as WinResult}, Win32::{Media::MediaFoundation::*, {Foundation::*, Graphics::Gdi::*, System::Com::COINIT_MULTITHREADED}}};

pub struct Media(Option<Apartment>);
impl Media {
    pub fn start() -> Res<Self> {
        const NONE: &str = "This Windows has no parts for video. They come with the Media Feature Pack: Settings, System, Optional features.";
        use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        for part in [windows::core::w!("mfplat.dll"),windows::core::w!("mfreadwrite.dll")] {
            unsafe { LoadLibraryExW(part,None,LOAD_LIBRARY_SEARCH_SYSTEM32) }.map_err(|_| NONE)?;
        }
        let com = Apartment::enter(COINIT_MULTITHREADED).ok();
        unsafe { MFStartup(MF_VERSION,MFSTARTUP_FULL) }.map_err(|_| NONE)?;
        Ok(Self(com))
    }
}
impl Drop for Media {
    fn drop(&mut self) { unsafe { let _ = MFShutdown(); } }
}
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as _;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as _;
const SECOND: f64 = 10_000_000.;
fn pair(n: u64) -> Size { ((n>>32) as u32,n as u32) }
fn packed(a: u32,b: u32) -> u64 { (a as u64)<<32 | b as u64 }
unsafe fn kind(major: GUID, sub: GUID) -> WinResult<IMFMediaType> {
    let m = MFCreateMediaType()?;
    m.SetGUID(&MF_MT_MAJOR_TYPE,&major)?;
    m.SetGUID(&MF_MT_SUBTYPE,&sub)?;
    Ok(m)
}
unsafe fn options(key: GUID) -> WinResult<IMFAttributes> {
    let mut a = None;
    MFCreateAttributes(&mut a,1)?;
    let a = a.unwrap();
    a.SetUINT32(&key,1)?;
    Ok(a)
}
unsafe fn reader(p: &Path) -> WinResult<IMFSourceReader> {
    let a = options(MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING)?;
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(p.as_os_str()), &a)?;
    r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as _,false)?;
    Ok(r)
}
unsafe fn next(r: &IMFSourceReader, stream: u32, stop: &Stop) -> Res<Option<(f64,IMFSample)>> {
    loop {
        film::stopped(stop)?;
        let (mut flags,mut time,mut s) = (0,0,None);
        r.ReadSample(stream,0,None,Some(&mut flags),Some(&mut time),Some(&mut s)).map_err(err)?;
        if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 { return Err("Windows couldn't read the rest of the file.".into()) }
        if let Some(s) = s { return Ok(Some((time as f64/SECOND,s))) }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { return Ok(None) }
    }
}
unsafe fn bytes(s: &IMFSample) -> WinResult<Vec<u8>> {
    let b = s.ConvertToContiguousBuffer()?;
    let (mut ptr,mut len) = (std::ptr::null_mut(),0);
    b.Lock(&mut ptr,None,Some(&mut len))?;
    let v = if len == 0 { vec![] } else { std::slice::from_raw_parts(ptr,len as usize).to_vec() };
    b.Unlock()?;
    Ok(v)
}
/// Decoders fill the last lines up to a multiple of 16. This much of it is the picture.
unsafe fn seen(m: &IMFMediaType, film: &IMFMediaType, all: Size) -> Size {
    let own = film.GetUINT64(&MF_MT_FRAME_SIZE).map_or(all,pair);
    let all = (all.0.min(own.0),all.1.min(own.1));
    let mut b = [0; size_of::<MFVideoArea>()];
    if m.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE,&mut b,None).is_err() { return all }
    let a = std::ptr::read_unaligned(b.as_ptr() as *const MFVideoArea).Area;
    if a.cx > 0 && a.cy > 0 { ((a.cx as u32).min(all.0),(a.cy as u32).min(all.1)) } else { all }
}
/// The way its colours are written down: what the decoder says, or the file, or else what is usual for this size.
unsafe fn paper(m: &IMFMediaType, film: &IMFMediaType, h: u32) -> paint::Paper {
    let say = |k: &GUID| m.GetUINT32(k).or_else(|_| film.GetUINT32(k)).unwrap_or(0) as i32;
    let how = say(&MF_MT_YUV_MATRIX);
    let (red,blue) = match () {
        _ if how == MFVideoTransferMatrix_BT601.0 => (0.299,0.114),
        _ if how == MFVideoTransferMatrix_BT2020_10.0 || how == MFVideoTransferMatrix_BT2020_12.0 => (0.2627,0.0593),
        _ if how == 0 && h < 720 => (0.299,0.114),
        _ => (0.2126,0.0722),
    };
    paint::Paper { red,blue,full: say(&MF_MT_VIDEO_NOMINAL_RANGE) == MFNominalRange_0_255.0 }
}
unsafe fn audio(r: &IMFSourceReader, stop: &Stop) -> Res<Sound> {
    r.SetStreamSelection(AUDIO,true).map_err(err)?;
    let pcm = kind(MFMediaType_Audio,MFAudioFormat_PCM).map_err(err)?;
    pcm.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE,16).map_err(err)?;
    r.SetCurrentMediaType(AUDIO,None,&pcm).map_err(|_| "Windows can't read the sound in this file.")?;
    let form = r.GetCurrentMediaType(AUDIO).map_err(err)?;
    let channels = form.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).map_err(err)? as usize;
    let rate = form.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).map_err(err)?;
    if !(1..=8).contains(&channels) || !(8000..=192000).contains(&rate) || form.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).map_err(err)? != 16 {
        return Err("Windows can't read the sound in this file.".into());
    }
    let mut samples = vec![];
    while let Some((time,s)) = next(r,AUDIO,stop)? {
        let b = bytes(&s).map_err(err)?;
        let at = (time*rate as f64).round() as usize;
        if at.max(samples.len()) > 256_000_000 { return Err("This sound track is too long to hold in memory.".into()) }
        if at > samples.len() + rate as usize/100 { samples.resize(at,[0;2]) }
        samples.extend(b.chunks_exact(2*channels).map(|p| {
            let at = |c: usize| i16::from_le_bytes([p[c*2],p[c*2+1]]);
            // Of cinema sound the two in front, with what the one in the middle says.
            let middle = if channels > 2 { at(2) as f32*0.7 } else { 0. };
            [0,1.min(channels-1)].map(|c| (at(c) as f32+middle) as i16)
        }));
    }
    if samples.is_empty() { return Err("Windows found a sound track but couldn't read it.".into()) }
    Ok(Sound::new(rate,samples))
}
fn still(p: &Path) -> Res<(Frame,Size)> {
    let b = fs::read(p).map_err(|_| "I can't open this picture.")?;
    let (raw,w,h) = letters::open(&b,|w,h| (4096./w.max(h) as f64).min(1.))?;
    let frame = Frame::from_raw(raw.w,raw.h,raw.px).ok_or("I can't read this picture.")?;
    Ok((frame,(w,h)))
}
/// Read forward from the key frame before the cut. Keep just the picture at this time and the next one.
pub struct Video {
    source: Option<IMFSourceReader>,
    turn: u32,
    frame: Option<Frame>,
    ahead: Option<(f64,Frame)>,
    ended: bool,
}
impl Video {
    pub fn open(f: &Facts, from: f64) -> Res<Self> {
        let mut v = Self { source:None,turn:0,frame:None,ahead:None,ended:false };
        if f.seconds == 0. {
            v.frame = Some(still(&f.path)?.0);
            v.ended = true;
            return Ok(v);
        }
        unsafe {
            let r = reader(&f.path).map_err(err)?;
            r.SetStreamSelection(VIDEO,true).map_err(err)?;
            v.turn = r.GetNativeMediaType(VIDEO,0).map_err(err)?.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0);
            // As the film has it, for Windows mixes up the two ways of writing colours down when it turns them into red, green and blue.
            let ask = |sub: GUID| kind(MFMediaType_Video,sub).and_then(|m| r.SetCurrentMediaType(VIDEO,None,&m));
            ask(MFVideoFormat_NV12).or_else(|_| ask(MFVideoFormat_RGB32)).map_err(|_| "Windows can't read the pictures in this video. For films of an iPhone it needs the HEVC extension from the Microsoft Store.")?;
            if from > 0. {
                r.SetCurrentPosition(&GUID::zeroed(),&((from*SECOND) as i64).into()).map_err(err)?;
            }
            v.source = Some(r);
        }
        Ok(v)
    }
    fn read(&self, stop: &Stop) -> Res<Option<(f64,Frame)>> {
        let Some(r) = &self.source else { return Ok(None) };
        unsafe {
            let Some((t,s)) = next(r,VIDEO,stop)? else { return Ok(None) };
            let m = r.GetCurrentMediaType(VIDEO).map_err(err)?;
            let (w,h) = pair(m.GetUINT64(&MF_MT_FRAME_SIZE).map_err(err)?);
            let mut b = bytes(&s).map_err(err)?;
            let plain = m.GetGUID(&MF_MT_SUBTYPE).map_err(err)? == MFVideoFormat_NV12;
            let pitch = m.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|x| x as i32).unwrap_or(if plain { w as i32 } else { -(w as i32).saturating_mul(4) });
            const PART: &str = "Windows gave an incomplete picture.";
            let mut frame = if plain {
                let film = r.GetNativeMediaType(VIDEO,0).map_err(err)?;
                paint::unpacked(&b,pitch.unsigned_abs() as usize,h as usize,seen(&m,&film,(w,h)),paper(&m,&film,h)).ok_or(PART)?
            } else {
                let stride = pitch.unsigned_abs() as usize;
                let row = w as usize*4;
                if w == 0 || h == 0 || stride < row || b.len() < stride*h as usize { return Err(PART.into()) }
                for y in 0..h as usize {
                    if row != stride { b.copy_within(y*stride..y*stride+row,y*row) }
                    b[y*row+3..(y+1)*row].iter_mut().step_by(4).for_each(|a| *a=255);
                }
                b.truncate(row*h as usize);
                Frame::from_raw(w,h,b).ok_or("I can't read this picture.")?
            };
            use image::imageops::*;
            if pitch < 0 && !plain { flip_vertical_in_place(&mut frame) }
            frame = match self.turn { 90 => rotate90(&frame), 180 => rotate180(&frame), 270 => rotate270(&frame), _ => frame };
            Ok(Some((t,frame)))
        }
    }
    pub fn at(&mut self,t: f64,stop: &Stop) -> Res<&Frame> {
        while !self.ended {
            if self.ahead.is_none() { self.ahead = self.read(stop)? }
            if self.ahead.is_none() { self.ended = true; break }
            if self.frame.is_some() && self.ahead.as_ref().unwrap().0 > t + 0.0005 { break }
            self.frame = self.ahead.take().map(|(_,frame)|frame);
        }
        self.frame.as_ref().ok_or("Windows couldn't read a frame at this cut.".into())
    }
}
fn small(frame: &Frame, name: String) -> Picture {
    let k = (272./frame.width() as f64).min(480./frame.height() as f64);
    let size = ((frame.width() as f64*k).max(1.) as u32,(frame.height() as f64*k).max(1.) as u32);
    let pixels = image::imageops::thumbnail(frame,size.0,size.1).into_raw();
    Picture { name,size,pixels }
}
fn scan(f: &mut Facts,v: View,stop: &Stop) -> Res<()> {
    let video = Video::open(f,0.)?;
    let mut cuts = Cuts::default();
    let to = v.to.min(f.seconds);
    let mut count = 0;
    let mut last = None;
    let title = if v.many { format!("{} ", first(&f.path.file_name().unwrap_or_default().to_string_lossy(),14)) } else { String::new() };
    let moment = |n: usize| v.from+(to-v.from)*(n as f64+0.5)/v.count as f64;
    while let Some((t,frame)) = video.read(stop)? {
        if cuts.changed(&frame,frame.dimensions()) { f.cuts.push(t) }
        while count < v.count && to > v.from && t >= moment(count) {
            f.pictures.push(small(&frame,format!("{title}{} s",film::clock(moment(count)))));
            count += 1;
        }
        last = Some((t,frame));
    }
    let (t,frame) = last.ok_or("There are no pictures in that video.")?;
    if count < v.count && to > v.from { f.pictures.push(small(&frame,format!("{title}{} s",film::clock(t)))) }
    Ok(())
}
pub fn open(p: &Path, v: Option<View>, stop: &Stop) -> Res<Facts> {
    const BAD: &str = "not there, or no video or sound this PC can open.";
    let _media = Media::start()?;
    if !p.is_file() { return Err(BAD.into()) }
    let mut f = Facts { path:p.to_owned(), ..Default::default() };
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if matches!(ext.as_str(),"png"|"jpg"|"jpeg"|"heic"|"webp"|"tiff"|"gif"|"bmp") {
        let (frame,size) = still(p)?;
        f.size = size;
        if v.is_some_and(|v| v.count > 0) { f.pictures.push(small(&frame,first(&p.file_name().unwrap_or_default().to_string_lossy(),24).into())) }
        return Ok(f);
    }
    unsafe {
        let r = reader(p).map_err(|_| BAD)?;
        let d = r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as _,&MF_PD_DURATION).map_err(|_| BAD)?;
        f.seconds = u64::try_from(&d).map_err(|_| BAD)? as f64/SECOND;
        if f.seconds <= 0. { return Err(BAD.into()) }
        if let Ok(m) = r.GetNativeMediaType(VIDEO,0) {
            let (w,h) = pair(m.GetUINT64(&MF_MT_FRAME_SIZE).map_err(err)?);
            f.size = if matches!(m.GetUINT32(&MF_MT_VIDEO_ROTATION),Ok(90|270)) { (h,w) } else { (w,h) };
            let (a,b) = pair(m.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0));
            if b > 0 { f.rate = a as f64/b as f64 }
        }
        if r.GetNativeMediaType(AUDIO,0).is_ok() { f.sound = Some(audio(&r,stop)?) }
    }
    if f.size.0 == 0 && f.sound.is_none() { return Err(BAD.into()) }
    if let Some(v) = v.filter(|_| f.size.0 > 0) { scan(&mut f,v,stop)? }
    f.recipe = film::recipe(p);
    Ok(f)
}
/// The new file: H.264 and AAC, what every phone and program plays.
pub struct Film {
    to: IMFSinkWriter,
    sound: Option<u32>,
    pub size: Size,
    /// How many samples of sound are in it.
    pub heard: u64,
}
impl Film {
    pub fn new(p: &Path, size: Size, rate: f64, sound: bool) -> Res<Self> {
        // The graphics card writes it quicker. Some can't do every size; then the processor does it.
        unsafe { Self::with(p,size,rate,sound,1).or_else(|_| Self::with(p,size,rate,sound,0)) }.map_err(|e| format!("Windows can't write this video: {}",err(e)))
    }
    unsafe fn with(p: &Path, size: Size, rate: f64, sound: bool, card: u32) -> WinResult<Self> {
        let a = options(MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS)?;
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,card)?;
        let to = MFCreateSinkWriterFromURL(&HSTRING::from(p.as_os_str()),None,&a)?;
        let picture = |sub: GUID| -> WinResult<IMFMediaType> {
            let m = kind(MFMediaType_Video,sub)?;
            m.SetUINT64(&MF_MT_FRAME_SIZE,packed(size.0,size.1))?;
            m.SetUINT64(&MF_MT_FRAME_RATE,packed((rate*1000.).round() as u32,1000))?;
            m.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO,packed(1,1))?;
            m.SetUINT32(&MF_MT_INTERLACE_MODE,MFVideoInterlace_Progressive.0 as _)?;
            // The colours of ordinary video, said in the file, or a player has to guess.
            m.SetUINT32(&MF_MT_VIDEO_PRIMARIES,MFVideoPrimaries_BT709.0 as _)?;
            m.SetUINT32(&MF_MT_TRANSFER_FUNCTION,MFVideoTransFunc_709.0 as _)?;
            m.SetUINT32(&MF_MT_YUV_MATRIX,MFVideoTransferMatrix_BT709.0 as _)?;
            m.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE,MFNominalRange_16_235.0 as _)?;
            Ok(m)
        };
        let out = picture(MFVideoFormat_H264)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE,(size.0 as f64*size.1 as f64*rate*0.15).clamp(1_000_000.,60_000_000.) as _)?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE,100)?;
        let v = to.AddStream(&out)?;
        // Without pictures that wait for later ones: with them, all would come one picture too late.
        let plain = options(CODECAPI_AVEncMPVDefaultBPictureCount)?;
        plain.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount,0)?;
        to.SetInputMediaType(v,&picture(MFVideoFormat_NV12)?,&plain)?;
        let sound = if sound {
            let tone = |sub: GUID, bytes: u32| -> WinResult<IMFMediaType> {
                let m = kind(MFMediaType_Audio,sub)?;
                m.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE,16)?;
                m.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND,48000)?;
                m.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS,2)?;
                m.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND,bytes)?;
                Ok(m)
            };
            let s = to.AddStream(&tone(MFAudioFormat_AAC,24000)?)?;
            let pcm = tone(MFAudioFormat_PCM,192000)?;
            pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT,4)?;
            to.SetInputMediaType(s,&pcm,None)?;
            Some(s)
        } else { None };
        to.BeginWriting()?;
        Ok(Self { to,sound,size,heard:0 })
    }
    unsafe fn put(&self, stream: u32, bytes: &[u8], at: f64, long: f64) -> WinResult<()> {
        let b = MFCreateMemoryBuffer(bytes.len() as _)?;
        let mut to = std::ptr::null_mut();
        b.Lock(&mut to,None,None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(),to,bytes.len());
        b.Unlock()?;
        b.SetCurrentLength(bytes.len() as _)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&b)?;
        s.SetSampleTime((at*SECOND).round() as _)?;
        s.SetSampleDuration((long*SECOND).round() as _)?;
        self.to.WriteSample(stream,&s)
    }
    pub fn picture(&self, f: &Frame, at: f64, long: f64) -> Res<()> {
        unsafe { self.put(0,&paint::packed(f),at,long) }.map_err(err)
    }
    pub fn sound(&mut self, s: &[i16]) -> Res<()> {
        let (Some(stream),false) = (self.sound,s.is_empty()) else { return Ok(()) };
        let b: Vec<u8> = s.iter().flat_map(|v| v.to_le_bytes()).collect();
        let n = s.len() as u64/2;
        unsafe { self.put(stream,&b,self.heard as f64/48000.,n as f64/48000.) }.map_err(err)?;
        self.heard += n;
        Ok(())
    }
    pub fn end(self) -> Res<()> {
        unsafe { self.to.Finalize() }.map_err(|e| format!("Windows couldn't finish the video: {}",err(e)))
    }
}
/// The files of a plan, open only while a piece of them shows.
struct Open<'a> {
    plan: &'a Plan,
    stop: &'a Stop,
    now: HashMap<usize,Video>,
}
impl Reel for Open<'_> {
    fn at(&mut self, i: usize, t: f64) -> Res<&Frame> {
        let p = &self.plan.pieces;
        if !self.now.contains_key(&i) {
            // The same film goes on a little later: read on, instead of looking for the place again.
            let before = i.checked_sub(1).filter(|&b| p[b].file == p[i].file && p[i].melt == 0. && (0. ..5.).contains(&(p[i].from-p[b].to)));
            let v = match before.and_then(|b| self.now.remove(&b)) {
                Some(v) => v,
                None => Video::open(&self.plan.files[p[i].file],p[i].from)?,
            };
            self.now.retain(|&k,_| k+1 >= i);
            self.now.insert(i,v);
        }
        self.now.get_mut(&i).expect("just opened").at(t,self.stop)
    }
}
pub fn render(plan: &Plan, file: &Path, stop: &Stop, front: &dyn crate::tools::Front) -> Res<()> {
    let _media = Media::start()?;
    let mut film = Film::new(file,plan.size,plan.rate,plan.sound())?;
    let mut reel = Open { plan,stop,now:HashMap::new() };
    let mut painter = Painter::new(plan,&ink);
    let n = (plan.long*plan.rate).round().max(1.) as u64;
    let time = |i: u64| i as f64/plan.rate;
    let mut told = Instant::now();
    for i in 0..n {
        film::stopped(stop)?;
        film.picture(&painter.picture(time(i),&mut reel)?,time(i),1./plan.rate)?;
        if plan.sound() { film.sound(&plan.mix(time(i),if i+1 == n { plan.long } else { time(i+1) }))? }
        if told.elapsed().as_secs() >= 2 {
            told = Instant::now();
            front.step(&format!("Making the video, {} %",i*100/n));
        }
    }
    film.end()
}
/// A canvas of Windows' own, to draw on and to read back.
pub struct Canvas {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub size: Size,
}
impl Canvas {
    pub fn new(w: u32, h: u32) -> Res<Self> {
        unsafe {
            let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as _, biWidth: w as _, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None,&info,DIB_RGB_COLORS,&mut bits,None,0).map_err(err)?;
            let dc = CreateCompatibleDC(None);
            Ok(Self { dc,bmp,old:SelectObject(dc,bmp.into()),bits:bits.cast(),size:(w,h) })
        }
    }
    pub fn bytes(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits,self.size.0 as usize*self.size.1 as usize*4)
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc,self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bmp.into());
        }
    }
}
/// The letters of a title, a caption or a time. With no width given they stay on one line.
pub fn ink(text: &str, tall: f64, bold: i32, wide: u32) -> Res<Ink> {
    let mut words: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let font = CreateFontW(-tall.round().max(6.) as i32,0,0,0,bold,0,0,0,DEFAULT_CHARSET,OUT_TT_PRECIS,CLIP_DEFAULT_PRECIS,ANTIALIASED_QUALITY,0,windows::core::w!("Segoe UI"));
        let draw = |c: &Canvas, words: &mut [u16], more: DRAW_TEXT_FORMAT| {
            let old = SelectObject(c.dc,font.into());
            SetBkMode(c.dc,TRANSPARENT);
            SetTextColor(c.dc,COLORREF(0xffffff));
            let mut r = RECT { left:0,top:0,right:c.size.0 as _,bottom:c.size.1 as _ };
            let how = if wide > 0 { DT_CENTER|DT_WORDBREAK } else { DT_SINGLELINE };
            DrawTextW(c.dc,words,&mut r,how|DT_NOPREFIX|more);
            SelectObject(c.dc,old);
            r
        };
        let made = (|| {
            let r = draw(&Canvas::new(wide.max(1),1)?,&mut words,DT_CALCRECT);
            let size = (if wide > 0 { wide } else { r.right.max(1) as u32 },r.bottom.clamp(1,4096) as u32);
            let c = Canvas::new(size.0,size.1)?;
            draw(&c,&mut words,Default::default());
            Ok(Ink { size,cover:c.bytes().chunks_exact(4).map(|p| p[1]).collect() })
        })();
        let _ = DeleteObject(font.into());
        made
    }
}
pub fn sheet(l: &[Picture]) -> Res<Vec<u8>> {
    let f = paint::sheet(l,&ink)?;
    letters::jpeg(&letters::Raw { w:f.width(),h:f.height(),px:f.into_raw() })
}
