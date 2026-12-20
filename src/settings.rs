// The settings window. Runs as its own process (this program with --settings),
// so the tray app stays small. Every change is saved at once and the tray app
// is told to reload.

use eframe::egui::{self, Color32, RichText, Rounding, Stroke};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

use crate::config::{Action, Config, Slot, CORNER_NAMES};
use crate::keys;
use crate::shared::{self, SETTINGS_TITLE};

const ACCENT: Color32 = Color32::from_rgb(76, 141, 255);
const BG: Color32 = Color32::from_rgb(17, 17, 19);
const CARD: Color32 = Color32::from_rgb(27, 27, 31);
const LINE: Color32 = Color32::from_rgb(44, 44, 50);
const MUTED: Color32 = Color32::from_rgb(146, 146, 156);
const OFF: Color32 = Color32::from_rgb(70, 70, 78);
const WARN: Color32 = Color32::from_rgb(255, 120, 110);

