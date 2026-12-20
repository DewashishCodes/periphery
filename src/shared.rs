// Small things used by both the tray app and the settings window.

use std::ffi::c_void;

use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const APP_NAME: PCWSTR = w!("Periphery"); // also the tray app's window class
pub const SETTINGS_TITLE: &str = "Edge Slide settings";
/// Sent to the tray app's window when the settings file has changed.
pub const WM_RELOAD: u32 = WM_APP + 3;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

// ---- start with Windows ----

// What the Run entry must hold to start this exe.
fn autostart_command() -> Option<String> {
    Some(format!("\"{}\"", std::env::current_exe().ok()?.display()))
}

/// On only if the entry exists and points at this exe, so a moved exe shows as off.
pub fn autostart_on() -> bool {
    let Some(want) = autostart_command() else { return false };
    unsafe {
        let mut buf = [0u16; 1024];
        let mut size = (buf.len() * 2) as u32; // in bytes
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            APP_NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
        .is_ok()
            && String::from_utf16_lossy(&buf[..(size as usize / 2).min(buf.len())])
                .trim_end_matches('\0')
                .eq_ignore_ascii_case(&want)
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, APP_NAME);
            return;
        }
        let Some(want) = autostart_command() else { return };
        let cmd: Vec<u16> = want.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            APP_NAME,
            REG_SZ.0,
            Some(cmd.as_ptr() as *const c_void),
            (cmd.len() * 2) as u32,
        );
    }
}

/// Tell the running tray app to read the settings file again.
pub fn notify_tray_app() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(APP_NAME, PCWSTR::null()) {
            let _ = PostMessageW(hwnd, WM_RELOAD, WPARAM(0), LPARAM(0));
        }
    }
}

/// The app icon as 32 x 32 pixels, 0xAARRGGBB: a touchpad with lit edges.
/// Grey when the app is turned off.
pub fn icon_pixels(enabled: bool) -> Vec<u32> {
    const N: i32 = 32;
    let (edge, inner): (u32, u32) =
        if enabled { (0xFF4C8DFF, 0xFF16264A) } else { (0xFF9A9A9A, 0xFF3A3A3A) };
    let inside = |x: i32, y: i32, x0: i32, y0: i32, x1: i32, y1: i32, r: i32| {
        if x < x0 || x > x1 || y < y0 || y > y1 {
            return false;
        }
        let dx = (x0 + r - x).max(x - (x1 - r)).max(0);
        let dy = (y0 + r - y).max(y - (y1 - r)).max(0);
        dx * dx + dy * dy <= r * r
    };
    let mut px = vec![0u32; (N * N) as usize];
    for y in 0..N {
        for x in 0..N {
            px[(y * N + x) as usize] = if inside(x, y, 6, 9, 25, 22, 2) {
                inner
            } else if inside(x, y, 2, 5, 29, 26, 5) {
                edge
            } else {
                0
            };
        }
    }
    px
}
