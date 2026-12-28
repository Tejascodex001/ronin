use super::*;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use windows::Win32::{
    Graphics::Gdi::*,
    Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
};

pub(super) fn bounds(h: HWND) -> Res<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).map_err(err)? }
    Ok(r)
}
fn pixels(id: u64, r: RECT) -> Res<RgbaImage> {
    let h = hwnd(id);
    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || hgt <= 0 || w as i64 * hgt as i64 > 40_000_000 {
        return Err("Cannot take a picture at this size.".into());
    }
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -hgt,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(err)?;
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bmp.into());
        let copy = || {
            let _ = GdiFlush();
            std::slice::from_raw_parts(bits.cast::<u8>(), (w * hgt * 4) as usize).to_vec()
        };
        let result = (|| {
            let mut bytes = if PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool() {
                copy()
            } else {
                vec![]
            };
            if bytes.chunks_exact(4).all(|p| p[..3] == [0, 0, 0]) {
                input::foreground(h)?;
                let screen = GetDC(None);
                let result = BitBlt(dc, 0, 0, w, hgt, Some(screen), r.left, r.top, SRCCOPY);
                ReleaseDC(None, screen);
                result.map_err(err)?;
                input::foreground(h)?;
                bytes = copy();
            }
            for p in bytes.chunks_exact_mut(4) {
                p.swap(0, 2);
                p[3] = 255
            }
            RgbaImage::from_raw(w as _, hgt as _, bytes)
                .ok_or_else(|| "Cannot read the picture.".into())
        })();
        let _ = SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bmp.into());
        result
    }
}
impl Automation {
    /// The window as it is, with every password painted over.
    pub(super) fn safe(&mut self, id: u64) -> Res<RgbaImage> {
        let h = check(id)?;
        let before = self.read(id, false)?;
        let r = bounds(h)?;
        // PrintWindow is synchronous. A program can stop answering after our last check.
        // One at a time, so a window that never answers costs one thread and not one for each try.
        static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        use std::sync::atomic::Ordering::SeqCst;
        if BUSY.swap(true, SeqCst) {
            return Err("The last picture is still being taken. Use look_at_window.".into());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            struct Done;
            impl Drop for Done {
                fn drop(&mut self) {
                    BUSY.store(false, SeqCst);
                }
            }
            let done = Done;
            let img = pixels(id, r);
            drop(done);
            let _ = tx.send(img);
        });
        let mut img = rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "The picture took too long.")??;
        let after = self.read(id, false)?;
        if before.cut
            || after.cut
            || before.items.is_empty()
            || after.items.is_empty()
            || bounds(h)? != r
        {
            return Err("Cannot check this picture for passwords.".into());
        }
        for i in before
            .items
            .iter()
            .chain(&after.items)
            .filter(|i| i.password)
        {
            let (x, y, w, h) = i.at;
            if w <= 0 || h <= 0 {
                return Err("Cannot locate a password field.".into());
            }
            for row in (y - r.top - 2).max(0)..(y - r.top + h + 2).min(img.height() as i32) {
                for col in (x - r.left - 2).max(0)..(x - r.left + w + 2).min(img.width() as i32) {
                    img.put_pixel(col as _, row as _, Rgba([0, 0, 0, 255]))
                }
            }
        }
        Ok(img)
    }
    pub(super) fn capture(&mut self, id: u64, side: u32) -> Res<Vec<u8>> {
        let mut out = std::io::Cursor::new(vec![]);
        let mut img = DynamicImage::ImageRgba8(self.safe(id)?);
        if img.width().max(img.height()) > side {
            img = img.thumbnail(side.max(1), side.max(1))
        }
        img.write_to(&mut out, ImageFormat::Png)
            .map_err(|_| "Cannot make a PNG.")?;
        Ok(out.into_inner())
    }
}
