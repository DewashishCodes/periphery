// Touchpad edge controls for Windows. Lives in the system tray.
//   Right edge, slide up/down    : volume
//   Left edge, slide up/down     : brightness
//   Bottom edge, slide sideways  : move through open windows (Alt+Tab switcher)
//   Top edge, slide sideways     : move through tabs in the current app (Ctrl+Tab)
//   Corner double-tap            : one action per corner
// Click the tray icon for settings. The settings window is this same program
// started with --settings; it edits the settings file and tells the tray app to reload.
// Run with --debug to log every touch to stderr.

#![windows_subsystem = "windows"]

mod config;
mod keys;
mod osd;
mod settings;
mod shared;
mod touchpad;

use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use config::{Action, Config, Slot};
use shared::{APP_NAME, WM_RELOAD};

