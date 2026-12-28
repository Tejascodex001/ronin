//! Windows' own reader for letters in pictures, and its own printer of PDF pages. Everything stays on this PC.
use super::*;
use windows::{
    core::Interface,
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::*,
    Media::Ocr::OcrEngine,
    Storage::Streams::*,
};

const NONE: &str = "Windows has no reader for pictures here. It comes with a language: Settings, Time & language, Language & region, then a language with \"Optical character recognition\".";
/// Blue, green, red and how solid, for each spot, from the top left.
pub struct Raw {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}
pub struct Line {
    pub text: String,
    /// Left, top, width, height in the picture.
    pub at: (f32, f32, f32, f32),
}
fn stream(b: &[u8]) -> windows::core::Result<InMemoryRandomAccessStream> {
    let s = InMemoryRandomAccessStream::new()?;
    s.WriteAsync(&buffer(b)?)?.join()?;
    s.Seek(0)?;
    Ok(s)
}
fn buffer(b: &[u8]) -> windows::core::Result<IBuffer> {
    let w = DataWriter::new()?;
    w.WriteBytes(b)?;
    w.DetachBuffer()
}
fn bytes(b: &IBuffer) -> windows::core::Result<Vec<u8>> {
    let mut v = vec![0; b.Length()? as usize];
    DataReader::FromBuffer(b)?.ReadBytes(&mut v)?;
    Ok(v)
}
fn bitmap(p: &Raw) -> windows::core::Result<SoftwareBitmap> {
    SoftwareBitmap::CreateCopyFromBuffer(&buffer(&p.px)?, BitmapPixelFormat::Bgra8, p.w as _, p.h as _)
}
/// How much bigger or smaller it should be, so that small print is read well and nothing is too big for the reader.
fn factor(w: u32, h: u32, most: u32) -> f64 {
    let (long, most) = (w.max(h).max(1) as f64, most as f64);
    if long <= 2000.0 { (most / long).min(2.0) } else { (most / long).min(1.0) }
}
/// A picture file, turned the right way up and on white where it is clear. `size` says how big it should come, from how big it is. Also answers with how big it is.
pub fn open(b: &[u8], size: impl FnOnce(u32, u32) -> f64) -> Res<(Raw, u32, u32)> {
    const BAD: &str = "I can't read that picture. It may be damaged, or of a kind this Windows can't open.";
    let d = stream(b).and_then(|s| BitmapDecoder::CreateAsync(&s)?.join()).map_err(|_| BAD)?;
    let (w, h) = (d.PixelWidth().map_err(err)?, d.PixelHeight().map_err(err)?);
    if w == 0 || h == 0 || w as u64 * h as u64 > 150_000_000 {
        return Err("That picture is too big to read.".into());
    }
    let k = size(w, h);
    let raw = || -> windows::core::Result<Raw> {
        let t = BitmapTransform::new()?;
        t.SetScaledWidth(((w as f64 * k) as u32).max(1))?;
        t.SetScaledHeight(((h as f64 * k) as u32).max(1))?;
        t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        let s = d.GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?;
        let (w, h) = (s.PixelWidth()? as u32, s.PixelHeight()? as u32);
        let to = Buffer::Create(w * h * 4)?;
        s.CopyToBuffer(&to)?;
        let mut px = bytes(&to.cast()?)?;
        for p in px.chunks_exact_mut(4) {
            let white = 255 - p[3];
            p.iter_mut().for_each(|c| *c = c.saturating_add(white));
        }
        Ok(Raw { w, h, px })
    };
    let raw = raw().map_err(|_| BAD)?;
    // On its side, both change places.
    let (w, h) = (d.OrientedPixelWidth().unwrap_or(w), d.OrientedPixelHeight().unwrap_or(h));
    Ok((raw, w, h))
}
/// As JPEG, small enough to send to a brain.
pub fn jpeg(p: &Raw) -> Res<Vec<u8>> {
    let made = || -> windows::core::Result<Vec<u8>> {
        let s = InMemoryRandomAccessStream::new()?;
        let e = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &s)?.join()?;
        e.SetSoftwareBitmap(&bitmap(p)?)?;
        e.FlushAsync()?.join()?;
        all(&s)
    };
    made().map_err(err)
}
fn all(s: &InMemoryRandomAccessStream) -> windows::core::Result<Vec<u8>> {
    let n = s.Size()? as u32;
    s.Seek(0)?;
    bytes(&s.ReadAsync(&Buffer::Create(n)?, n, InputStreamOptions::None)?.join()?)
}
pub struct Reader(OcrEngine);
impl Reader {
    pub fn new() -> Res<Reader> {
        // The languages you use, or else any that is there: a wrong one still reads most letters.
        OcrEngine::TryCreateFromUserProfileLanguages()
            .or_else(|_| OcrEngine::TryCreateFromLanguage(&OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?))
            .map(Reader)
            .map_err(|_| NONE.into())
    }
    pub fn most() -> u32 {
        OcrEngine::MaxImageDimension().unwrap_or(2600).min(4000)
    }
    pub fn read(&self, p: &Raw) -> Res<Vec<Line>> {
        let lines = || -> windows::core::Result<Vec<Line>> {
            let r = self.0.RecognizeAsync(&bitmap(p)?)?.join()?;
            let mut out = vec![];
            for l in r.Lines()? {
                let (mut a, mut b, mut c, mut d) = (f32::MAX, f32::MAX, 0f32, 0f32);
                for w in l.Words()? {
                    let r = w.BoundingRect()?;
                    (a, b, c, d) = (a.min(r.X), b.min(r.Y), c.max(r.X + r.Width), d.max(r.Y + r.Height));
                }
                out.push(Line { text: crate::text::joined(&l.Text()?.to_string_lossy()), at: (a, b, c - a, d - b) });
            }
            Ok(out)
        };
        lines().map_err(|_| "Windows could not read that picture.".into())
    }
    /// The words of a picture file, line by line, and how big the picture is.
    pub fn file(&self, b: &[u8]) -> Res<Vec<Line>> {
        self.read(&open(b, |w, h| factor(w, h, Reader::most()))?.0)
    }
}
/// A PDF whose pages are pictures.
pub struct Paper(PdfDocument);
impl Paper {
    pub fn new(b: &[u8]) -> Res<Paper> {
        stream(b).and_then(|s| PdfDocument::LoadFromStreamAsync(&s)?.join()).map(Paper).map_err(err)
    }
    pub fn count(&self) -> usize {
        self.0.PageCount().unwrap_or(0) as usize
    }
    /// A page as a picture, counted from 0.
    pub fn picture(&self, n: usize) -> Res<Raw> {
        let page = || -> windows::core::Result<Vec<u8>> {
            let p = self.0.GetPage(n as u32)?;
            let size = p.Size()?;
            // An A4 page comes at some 250 dots an inch.
            let k = 2900.0_f32.min(Reader::most() as f32) / size.Width.max(size.Height).max(1.0);
            let o = PdfPageRenderOptions::new()?;
            o.SetDestinationWidth((size.Width * k).max(1.0) as u32)?;
            o.SetDestinationHeight((size.Height * k).max(1.0) as u32)?;
            o.SetIsIgnoringHighContrast(true)?;
            o.SetBitmapEncoderId(BitmapEncoder::BmpEncoderId()?)?;
            let s = InMemoryRandomAccessStream::new()?;
            p.RenderWithOptionsToStreamAsync(&s, &o)?.join()?;
            all(&s)
        };
        Ok(open(&page().map_err(err)?, |_, _| 1.0)?.0)
    }
    pub fn words(&self, r: &Reader, n: usize) -> Res<String> {
        Ok(r.read(&self.picture(n)?)?.into_iter().map(|l| l.text).collect::<Vec<_>>().join("\n"))
    }
}
/// The words in a window that names nothing itself, with their places on the screen.
pub(super) fn seen(img: image::RgbaImage, left: i32, top: i32) -> Res<Vec<(String, Rect)>> {
    let r = Reader::new()?;
    let k = factor(img.width(), img.height(), Reader::most());
    let (w, h) = (((img.width() as f64 * k) as u32).max(1), ((img.height() as f64 * k) as u32).max(1));
    let img = if k == 1.0 { img } else { image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle) };
    let mut px = img.into_raw();
    px.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let real = |v: f32| (v as f64 / k).round() as i32;
    Ok(r.read(&Raw { w, h, px })?.into_iter().map(|l| (l.text, (left + real(l.at.0), top + real(l.at.1), real(l.at.2), real(l.at.3)))).collect())
}
