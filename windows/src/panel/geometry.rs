// Layout in 96 dpi units, except monitor and window bounds (physical pixels).
pub(crate) fn fit(position: i32, extent: i32, start: i32, end: i32) -> (i32, i32) {
    let size = extent.min(end - start);
    (position.clamp(start, end - size), size)
}

pub(crate) struct Rows {
    pub compact: bool,
    pub fields: i32,
    pub pitch: i32,
    pub checks: i32,
    pub note: i32,
    pub buttons: i32,
}

pub(crate) fn rows(height: i32) -> Rows {
    if height < 426 {
        // Model and Kind share one row, as do Key and Shortcut.
        Rows {
            compact: true,
            fields: 72,
            pitch: 31,
            checks: 196,
            note: 224,
            buttons: height - 40,
        }
    } else {
        Rows {
            compact: false,
            fields: 93,
            pitch: 35,
            checks: 309,
            note: 344,
            buttons: height - 50,
        }
    }
}

#[test]
fn small_monitor_and_dpi_transition() {
    for dpi in [96, 120, 144, 192] {
        let px = |n| n * dpi / 96;
        // Secondary monitor to the left, 48 logical pixels for the taskbar.
        let (x, w) = fit(-800, px(630), -1366, 0);
        let (y, h) = fit(120, px(530), 0, 768 - px(48));
        assert!(x >= -1366 && x + w <= 0 && y >= 0 && y + h <= 768 - px(48));
        assert!(w * 96 / dpi - 16 >= 510);
        for height in [h * 96 / dpi - 40, 290, 425, 426, 450] {
            let r = rows(height);
            assert!(r.fields + r.pitch * if r.compact { 4 } else { 6 } <= r.checks);
            assert!(r.checks + 28 <= r.note && r.note + 22 <= r.buttons);
            assert!(r.buttons + 34 <= height);
        }
    }
}
