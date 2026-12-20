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

