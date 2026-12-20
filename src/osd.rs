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

