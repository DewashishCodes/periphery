// Small things used by both the tray app and the settings window.

use std::ffi::c_void;

use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const APP_NAME: PCWSTR = w!("EdgeSlide"); // also the tray app's window class
pub const SETTINGS_TITLE: &str = "Edge Slide settings";
/// Sent to the tray app's window when the settings file has changed.
pub const WM_RELOAD: u32 = WM_APP + 3;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

