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

