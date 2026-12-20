// The on-screen level bar shown while sliding volume or brightness.
// A small dark pill at the side of the screen that matches the edge in use:
// number on top, a vertical bar, and a speaker or sun glyph at the bottom.
// It never takes focus and clicks pass straight through it.

use std::cell::RefCell;
use std::ffi::c_void;

use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const TIMER_HIDE: usize = 3; // finger lifted: wait a moment, then fade
pub const TIMER_FADE: usize = 4; // one step of the fade out

const LINGER_MS: u32 = 700; // how long the bar stays after the finger lifts
const BG: (f32, f32, f32) = (28.0, 28.0, 30.0);
const BG_ALPHA: f32 = 0.92;

struct Osd {
    hwnd: HWND,
    owner: HWND, // main window, which receives our timers
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    w: i32,
    h: i32,
    scale: f32,
    font_number: HFONT,
    font_glyph: HFONT,
    visible: bool,
    alpha: u8,
    pos: POINT,
}

thread_local! {
    static OSD: RefCell<Option<Osd>> = const { RefCell::new(None) };
}

unsafe fn font(px: i32, weight: i32, face: &str) -> HFONT {
    let mut lf = LOGFONTW {
        lfHeight: -px,
        lfWeight: weight,
        lfQuality: ANTIALIASED_QUALITY, // grey antialiasing, so one channel gives coverage
        ..Default::default()
    };
    for (dst, src) in lf.lfFaceName.iter_mut().zip(face.encode_utf16()) {
        *dst = src;
    }
    CreateFontIndirectW(&lf)
}

// The bar's window does nothing by itself; we only paint into it.
unsafe extern "system" fn plain_window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub unsafe fn init(hinst: HINSTANCE, owner: HWND) {
    let class = w!("EdgeSlideOsd");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(plain_window),
        hInstance: hinst,
        lpszClassName: class,
        ..Default::default()
    };
    RegisterClassW(&wc);
    let Ok(hwnd) = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        class,
        w!(""),
        WS_POPUP,
        0,
        0,
        0,
        0,
        None,
        None,
        hinst,
        None,
    ) else {
        return;
    };

    let dc = CreateCompatibleDC(None);
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(0x00FF_FFFF));
    // The picture and fonts are made by resize() the first time the bar shows.
    OSD.set(Some(Osd {
        hwnd,
        owner,
        dc,
        bitmap: HBITMAP::default(),
        bits: std::ptr::null_mut(),
        w: 0,
        h: 0,
        scale: 0.0,
        font_number: HFONT::default(),
        font_glyph: HFONT::default(),
        visible: false,
        alpha: 0,
        pos: POINT::default(),
    }));
}

// Makes the picture and fonts for a screen scale (1.0 = 100%).
unsafe fn resize(o: &mut Osd, scale: f32) {
    let (w, h) = ((52.0 * scale) as i32, (212.0 * scale) as i32);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let Ok(bitmap) = CreateDIBSection(o.dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
        return;
    };
    SelectObject(o.dc, bitmap);
    SelectObject(o.dc, GetStockObject(SYSTEM_FONT)); // so the old fonts can be deleted
    let _ = DeleteObject(o.bitmap);
    let _ = DeleteObject(o.font_number);
    let _ = DeleteObject(o.font_glyph);
    o.bitmap = bitmap;
    o.bits = bits as *mut u32;
    (o.w, o.h, o.scale) = (w, h, scale);
    o.font_number = font((15.0 * scale) as i32, 600, "Segoe UI");
    o.font_glyph = font((17.0 * scale) as i32, 400, "Segoe MDL2 Assets");
}

// How much of the pixel centred at (px, py) a rounded rectangle covers, 0 to 1.
fn rounded(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = px.clamp(x0 + r, x1 - r);
    let cy = py.clamp(y0 + r, y1 - r);
    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r;
    (0.5 - d).clamp(0.0, 1.0)
}

unsafe fn text(o: &Osd, f: HFONT, s: &str, top: f32, bottom: f32) {
    SelectObject(o.dc, f);
    let mut wide: Vec<u16> = s.encode_utf16().collect();
    let mut rect = RECT { left: 0, top: top as i32, right: o.w, bottom: bottom as i32 };
    DrawTextW(o.dc, &mut wide, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
}

unsafe fn draw(o: &Osd, volume: bool, level: i32) {
    let (w, h, s) = (o.w as f32, o.h as f32, o.scale);
    let px = std::slice::from_raw_parts_mut(o.bits, (o.w * o.h) as usize);

    // Step 1: white text on black. The brightness of each pixel is then how much
    // of it the text covers, which GDI cannot give us as alpha directly.
    px.fill(0);
    let glyph = match (volume, level) {
        (true, 0) => "\u{E74F}", // muted speaker
        (true, _) => "\u{E767}", // speaker
        (false, _) => "\u{E706}", // sun
    };
    text(o, o.font_number, &level.to_string(), 10.0 * s, 34.0 * s);
    text(o, o.font_glyph, glyph, h - 40.0 * s, h - 10.0 * s);
    let _ = GdiFlush();

    // Step 2: build the final picture pixel by pixel.
    let (tx0, tx1) = (w / 2.0 - 3.0 * s, w / 2.0 + 3.0 * s);
    let (ty0, ty1) = (42.0 * s, h - 46.0 * s);
    let fill_y = ty1 - (ty1 - ty0) * level as f32 / 100.0;
    for y in 0..o.h {
        for x in 0..o.w {
            let i = (y * o.w + x) as usize;
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let shape = rounded(fx, fy, 0.0, 0.0, w, h, 16.0 * s);
            if shape <= 0.0 {
                px[i] = 0;
                continue;
            }
            let track = rounded(fx, fy, tx0, ty0, tx1, ty1, 3.0 * s);
            let fill = track * (fy - fill_y + 0.5).clamp(0.0, 1.0);
            let label = (px[i] & 0xFF) as f32 / 255.0;
            // A faint one pixel rim, so the pill stays visible over dark windows.
            let rim = shape - rounded(fx, fy, 1.0, 1.0, w - 1.0, h - 1.0, 16.0 * s - 1.0);
            let white = label.max(fill).max(track * 0.22).max(rim.max(0.0) * 0.16);
            let a = shape * (BG_ALPHA + (1.0 - BG_ALPHA) * white);
            // Premultiplied alpha, as layered windows expect.
            let ch = |bg: f32| ((bg + (255.0 - bg) * white) * a) as u32;
            px[i] = ((a * 255.0) as u32) << 24 | ch(BG.0) << 16 | ch(BG.1) << 8 | ch(BG.2);
        }
    }
}

unsafe fn present(o: &Osd) {
    let size = SIZE { cx: o.w, cy: o.h };
    let origin = POINT::default();
    let blend = BLENDFUNCTION {
        BlendOp: 0, // AC_SRC_OVER
        BlendFlags: 0,
        SourceConstantAlpha: o.alpha,
        AlphaFormat: 1, // AC_SRC_ALPHA
    };
    let _ = UpdateLayeredWindow(
        o.hwnd,
        None,
        Some(&o.pos),
        Some(&size),
        o.dc,
        Some(&origin),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );
}

/// Show the bar, or update it if already showing. `right` picks the screen side.
pub unsafe fn show(volume: bool, level: i32, right: bool) {
    OSD.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else { return };
        let Some(o) = guard.as_mut() else { return };
        let _ = KillTimer(o.owner, TIMER_HIDE);
        let _ = KillTimer(o.owner, TIMER_FADE);

        // Show on the screen the pointer is on, at that screen's scale.
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut mi);
        let area = mi.rcWork;
        let (mut dpi, mut dpi_y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let scale = dpi as f32 / 96.0;
        if scale != o.scale {
            resize(o, scale);
        }
        if o.bits.is_null() {
            return;
        }
        let margin = (24.0 * o.scale) as i32;
        o.pos = POINT {
            x: if right { area.right - o.w - margin } else { area.left + margin },
            y: (area.top + area.bottom - o.h) / 2,
        };
        o.alpha = 255;
        draw(o, volume, level.clamp(0, 100));
        present(o);
        if !o.visible {
            let _ = ShowWindow(o.hwnd, SW_SHOWNOACTIVATE);
            o.visible = true;
        }
    });
}

/// The finger lifted: keep the bar a moment, then fade it out.
pub unsafe fn release() {
    OSD.with(|cell| {
        let Ok(guard) = cell.try_borrow() else { return };
        if let Some(o) = guard.as_ref().filter(|o| o.visible) {
            SetTimer(o.owner, TIMER_HIDE, LINGER_MS, None);
        }
    });
}

/// Handles our timers. Returns false if the timer belongs to someone else.
pub unsafe fn on_timer(id: usize) -> bool {
    if id != TIMER_HIDE && id != TIMER_FADE {
        return false;
    }
    OSD.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else { return };
        let Some(o) = guard.as_mut() else { return };
        if id == TIMER_HIDE {
            let _ = KillTimer(o.owner, TIMER_HIDE);
            SetTimer(o.owner, TIMER_FADE, 15, None);
            return;
        }
        o.alpha = o.alpha.saturating_sub(36);
        if o.alpha == 0 {
            let _ = KillTimer(o.owner, TIMER_FADE);
            let _ = ShowWindow(o.hwnd, SW_HIDE);
            o.visible = false;
        } else {
            present(o);
        }
    });
    true
}
