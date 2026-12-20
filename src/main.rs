// Periphery: touchpad edge controls for Windows. Lives in the system tray.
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
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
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

// ---- tuning that is not in the settings window ----

const CORNER_X: f32 = 0.13; // corner tap zone, fraction of pad width
const CORNER_Y: f32 = 0.22; // and of pad height
const DEADZONE: f32 = 0.03; // travel needed before a touch counts as a slide
const FINE_RATE: f32 = 0.25; // fine control: each bit of travel counts a quarter
const TAP_MAX: u32 = 250; // ms, longest touch that is a tap
const DOUBLE_TAP_MS: u32 = 450; // wait for the second tap
const AFTER_ACTION_MS: u32 = 350; // keep eating the second tap's click

const APP_TERMINAL: &str = "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
const APP_CLAUDE: &str = "shell:AppsFolder\\Claude_pzs8sxrjxfjjc!Claude";

const WM_CORNER_ACTION: u32 = WM_APP + 1; // wparam = corner number
const WM_TRAY: u32 = WM_APP + 2; // tray icon was clicked
const TIMER_SINGLE_TAP: usize = 1; // no second tap came: give the click back
const TIMER_GUARD_OFF: usize = 2; // action fired: stop eating clicks

// Tray menu command numbers.
const CMD_ENABLED: u32 = 1;
const CMD_SETTINGS: u32 = 2;
const CMD_QUIT: u32 = 3;

// ---- shared with the mouse hook ----

// While true, pointer movement is swallowed so the cursor stays put.
static SLIDING: AtomicBool = AtomicBool::new(false);
// While true, tap clicks are swallowed (a corner tap may become a double-tap).
static CORNER_GUARD: AtomicBool = AtomicBool::new(false);
// Which clicks were swallowed: bit 1 = button down, bit 2 = button up.
static SWALLOWED: AtomicU32 = AtomicU32::new(0);
// Set by --debug: print what each touch was understood as.
static DEBUG: AtomicBool = AtomicBool::new(false);
// Message Windows sends when the taskbar restarts and the tray icon must be re-added.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

macro_rules! debug {
    ($($arg:tt)*) => {
        if DEBUG.load(Ordering::Relaxed) {
            eprintln!($($arg)*);
        }
    };
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Volume,
    Brightness,
    Windows,
    Tabs,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Idle, // no finger down
    // Finger landed somewhere interesting and has not moved enough yet.
    // corner is 0 top left, 1 top right, 2 bottom left, 3 bottom right.
    Pending { corner: Option<usize>, vertical: Option<Kind>, horizontal: Option<Kind> },
    Active(Kind), // sliding
    Ignored,      // this touch is ordinary pointer use
}

struct State {
    hwnd: HWND,
    cfg: Config,
    mode: Mode,
    start: (f32, f32),
    touch_began: u32, // message time in ms
    steps_sent: i32,  // windows or tabs moved so far in this slide
    // Volume and brightness slides.
    level: f32,      // current level, 0 to 100, kept as a fraction for fine control
    last_level: i32, // level as last applied, -1 = this cannot be controlled
    last_y: f32,     // finger position at the previous report
    slide_right: bool, // which side of the pad the slide is on
    volume: Option<IAudioEndpointVolume>, // the speaker being changed
    last_tap: Option<usize>, // corner of the first tap of a possible double-tap
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

// ---- brightness (built-in laptop panel) ----

const IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS: u32 = 0x0023_0498;
const IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS: u32 = 0x0023_049C;

unsafe fn lcd() -> Option<HANDLE> {
    CreateFileW(
        w!("\\\\.\\LCD"),
        (GENERIC_READ | GENERIC_WRITE).0,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        None,
        OPEN_EXISTING,
        FILE_FLAGS_AND_ATTRIBUTES(0),
        None,
    )
    .ok()
}

unsafe fn get_brightness() -> Option<i32> {
    let h = lcd()?;
    let mut buf = [0u8; 3]; // policy, AC level, DC level
    let mut n = 0u32;
    let r = DeviceIoControl(
        h,
        IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
        None,
        0,
        Some(buf.as_mut_ptr() as *mut c_void),
        3,
        Some(&mut n),
        None,
    );
    let _ = CloseHandle(h);
    r.ok()?;
    // policy 1 = on AC, 2 = on battery
    Some(if buf[0] == 2 { buf[2] } else { buf[1] } as i32)
}

unsafe fn set_brightness(level: i32) {
    let Some(h) = lcd() else { return };
    let v = level.clamp(0, 100) as u8;
    let buf = [3u8, v, v]; // 3 = apply to both AC and battery
    let mut n = 0u32;
    let _ = DeviceIoControl(
        h,
        IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
        Some(buf.as_ptr() as *const c_void),
        3,
        None,
        0,
        Some(&mut n),
        None,
    );
    let _ = CloseHandle(h);
}

// ---- volume (default speaker) ----
// Set directly instead of pressing volume keys, so the full 0 to 100 range is
// exact and Windows does not show its own popup next to ours.

unsafe fn speaker() -> Option<IAudioEndpointVolume> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
    let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
    device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
}

// ---- synthetic keys and clicks ----

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                ..Default::default()
            },
        },
    }
}

unsafe fn send(inputs: &[INPUT]) {
    SendInput(inputs, size_of::<INPUT>() as i32);
}

unsafe fn tap_key(vk: VIRTUAL_KEY, times: i32) {
    for _ in 0..times {
        send(&[key(vk, false), key(vk, true)]);
    }
}

// Press the modifiers, tap the key, release the modifiers.
unsafe fn chord(mods: &[VIRTUAL_KEY], vk: VIRTUAL_KEY) {
    let mut seq: Vec<INPUT> = mods.iter().map(|m| key(*m, false)).collect();
    seq.push(key(vk, false));
    seq.push(key(vk, true));
    seq.extend(mods.iter().rev().map(|m| key(*m, true)));
    send(&seq);
}

unsafe fn mouse_button(flags: MOUSE_EVENT_FLAGS) {
    send(&[INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } },
    }]);
}

// Splits "app.exe some arguments" into the thing to open and its arguments.
// A path with spaces works if it is in quotes or if the whole text is one existing path.
fn split_command(text: &str) -> (String, String) {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix('"') {
        if let Some((file, args)) = rest.split_once('"') {
            return (file.to_string(), args.trim().to_string());
        }
    }
    if std::path::Path::new(t).exists() {
        return (t.to_string(), String::new());
    }
    match t.split_once(' ') {
        Some((file, args)) => (file.to_string(), args.trim().to_string()),
        None => (t.to_string(), String::new()),
    }
}

// Opens an app, file or web address. If it cannot be opened and a fallback is
// given, opens that instead without showing an error.
fn launch(command: &str, fallback: Option<&'static str>) {
    let (file, args) = split_command(command);
    if file.is_empty() {
        return;
    }
    // Starting an app can take a few hundred ms. Do it on another thread so
    // touches and the pointer are not held up meanwhile.
    std::thread::spawn(move || unsafe {
        let open = |file: &str, args: &str, quiet: bool| {
            let (file, args) = (HSTRING::from(file), HSTRING::from(args));
            let mut info = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: if quiet { SEE_MASK_FLAG_NO_UI } else { 0 },
                lpVerb: w!("open"),
                lpFile: PCWSTR(file.as_ptr()),
                lpParameters: PCWSTR(args.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            ShellExecuteExW(&mut info).is_ok()
        };
        if !open(&file, &args, fallback.is_some()) {
            if let Some(other) = fallback {
                open(other, "", false);
            }
        }
    });
}

unsafe fn run_slot(slot: &Slot) {
    match slot {
        Slot::Keys(text) => {
            if let Some((mods, vk)) = keys::parse(text) {
                chord(&mods, vk);
            }
        }
        Slot::Run(command) => launch(command, None),
        Slot::Builtin(a) => match a {
            Action::Nothing => {}
            Action::Terminal => launch(APP_TERMINAL, Some("cmd.exe")), // no Windows Terminal: plain prompt
            Action::Screenshot => chord(&[VK_LWIN, VK_SHIFT], VK_S), // snipping overlay
            Action::Claude => launch(APP_CLAUDE, None),
            Action::TaskView => chord(&[VK_LWIN], VK_TAB),
            Action::Mute => tap_key(VK_VOLUME_MUTE, 1),
            Action::PlayPause => tap_key(VK_MEDIA_PLAY_PAUSE, 1),
            Action::ShowDesktop => chord(&[VK_LWIN], VK_D),
            Action::Lock => {
                let _ = LockWorkStation();
            }
        },
    }
}

// ---- corner tap click guard ----
// A tap on the pad is also a click. While a corner tap might still become a
// double-tap we hold that click back, then either drop it (double-tap happened)
// or play it back (it was just a normal tap).

unsafe fn release_guard(replay: bool) {
    CORNER_GUARD.store(false, Ordering::Relaxed);
    let sw = SWALLOWED.swap(0, Ordering::Relaxed);
    if replay {
        if sw & 1 != 0 {
            mouse_button(MOUSEEVENTF_LEFTDOWN);
        }
        if sw & 2 != 0 {
            mouse_button(MOUSEEVENTF_LEFTUP);
        }
    }
}

// The first tap turned out to be a plain single tap.
unsafe fn settle_single_tap(s: &mut State) {
    if s.last_tap.take().is_some() {
        let _ = KillTimer(s.hwnd, TIMER_SINGLE_TAP);
        release_guard(true);
    }
}

// ---- slides ----

fn modifier(kind: Kind) -> Option<VIRTUAL_KEY> {
    match kind {
        Kind::Windows => Some(VK_MENU), // Alt
        Kind::Tabs => Some(VK_CONTROL),
        _ => None,
    }
}

unsafe fn begin_slide(s: &mut State, kind: Kind, at: (f32, f32)) {
    s.mode = Mode::Active(kind);
    s.start = at; // measure from here so nothing jumps
    s.steps_sent = 0;
    s.last_y = at.1;
    s.slide_right = at.0 > 0.5;
    s.volume = None;
    s.last_level = match kind {
        Kind::Volume => {
            // Looked up at every slide, so it follows a change of output device.
            s.volume = speaker();
            let now = s.volume.as_ref().and_then(|v| v.GetMasterVolumeLevelScalar().ok());
            now.map_or(-1, |v| (v * 100.0).round() as i32)
        }
        Kind::Brightness => get_brightness().unwrap_or(-1),
        _ => -1,
    };
    s.level = s.last_level as f32;
    if matches!(kind, Kind::Volume | Kind::Brightness) {
        if s.last_level < 0 {
            // No speaker, or a screen whose brightness we cannot set: leave the
            // touch alone so the pointer keeps moving.
            s.volume = None;
            s.mode = Mode::Ignored;
            return;
        }
        osd::show(kind == Kind::Volume, s.last_level, s.slide_right);
    }
    SLIDING.store(s.cfg.hold_pointer, Ordering::Relaxed);
    // Hold Alt or Ctrl for the whole slide, like holding it on the keyboard.
    if let Some(m) = modifier(kind) {
        send(&[key(m, false)]);
    }
}

unsafe fn end_touch(s: &mut State) {
    if let Mode::Active(kind) = s.mode {
        if let Some(m) = modifier(kind) {
            send(&[key(m, true)]); // letting go picks the window or tab
        }
        osd::release();
    }
    SLIDING.store(false, Ordering::Relaxed);
}

// Moves the level by how far the finger travelled since the last report.
// Returns the new whole-number level if it changed.
unsafe fn slide_level(s: &mut State, y: f32) -> Option<i32> {
    if s.last_level < 0 {
        return None; // nothing to control (no speaker, or a display without brightness)
    }
    // Fine control: always on with "precise", otherwise while Shift is held.
    let fine = s.cfg.precise || (s.cfg.fine_control && GetAsyncKeyState(VK_SHIFT.0 as i32) < 0);
    let rate = if fine { FINE_RATE } else { 1.0 };
    // y grows downward, so moving up gives a positive number.
    let travel = (s.last_y - y) / s.cfg.full_slide();
    s.last_y = y;
    s.level = (s.level + travel * 100.0 * rate).clamp(0.0, 100.0);
    let target = s.level.round() as i32;
    if target == s.last_level {
        return None;
    }
    s.last_level = target;
    Some(target)
}

fn corner_at(x: f32, y: f32) -> Option<usize> {
    let left = x < CORNER_X;
    let right = x > 1.0 - CORNER_X;
    let top = y < CORNER_Y;
    let bottom = y > 1.0 - CORNER_Y;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(0),
        (_, true, true, _) => Some(1),
        (true, _, _, true) => Some(2),
        (_, true, _, true) => Some(3),
        _ => None,
    }
}

// Called once per touchpad report with the fingers that are down.
// The time passed in is when the touch happened (message time), not when we got
// to it, so a busy moment cannot turn a quick tap into a long hold.
unsafe fn on_frame(s: &mut State, contacts: &[(f32, f32)], now: u32) {
    let held = now.wrapping_sub(s.touch_began);
    if contacts.is_empty() {
        // Finger lifted.
        let was = s.mode;
        debug!("lift  after {held} ms, mode {was:?}, waiting for second tap in {:?}", s.last_tap);
        end_touch(s);
        s.mode = Mode::Idle;
        if let Mode::Pending { corner: Some(c), .. } = was {
            if held <= TAP_MAX {
                if s.last_tap == Some(c) {
                    // Second tap in the same corner.
                    s.last_tap = None;
                    let _ = KillTimer(s.hwnd, TIMER_SINGLE_TAP);
                    SetTimer(s.hwnd, TIMER_GUARD_OFF, AFTER_ACTION_MS, None);
                    debug!("ACTION corner {c}: {:?}", s.cfg.corners[c]);
                    // Run it from the message loop, not from here: an action can
                    // deliver new touch messages while our state is still in use.
                    let _ = PostMessageW(s.hwnd, WM_CORNER_ACTION, WPARAM(c), LPARAM(0));
                } else {
                    s.last_tap = Some(c);
                    SetTimer(s.hwnd, TIMER_SINGLE_TAP, DOUBLE_TAP_MS, None);
                }
            } else {
                settle_single_tap(s);
                release_guard(true);
            }
        }
        return;
    }
    if contacts.len() > 1 {
        if s.mode != Mode::Ignored {
            debug!("{} fingers seen, touch ignored", contacts.len());
        }
        // Two-finger scroll and other gestures are never ours.
        end_touch(s);
        settle_single_tap(s);
        release_guard(true);
        s.mode = Mode::Ignored;
        return;
    }
    let (x, y) = contacts[0];
    match s.mode {
        Mode::Idle => {
            s.start = (x, y);
            s.touch_began = now;
            let cfg = &s.cfg;
            let on = cfg.enabled;
            // A corner only counts if it has an action.
            let corner = corner_at(x, y).filter(|c| on && !cfg.corners[*c].is_nothing());
            let (right, left) = if cfg.swap_sides {
                (Kind::Brightness, Kind::Volume)
            } else {
                (Kind::Volume, Kind::Brightness)
            };
            let allowed = |k: Kind| {
                on && match k {
                    Kind::Volume => cfg.volume,
                    Kind::Brightness => cfg.brightness,
                    Kind::Windows => cfg.windows,
                    Kind::Tabs => cfg.tabs,
                }
            };
            let vertical = if x > 1.0 - cfg.edge_x() {
                Some(right)
            } else if x < cfg.edge_x() {
                Some(left)
            } else {
                None
            }
            .filter(|k| allowed(*k));
            let horizontal = if y > 1.0 - cfg.edge_bottom() {
                Some(Kind::Windows)
            } else if y < cfg.edge_top() {
                Some(Kind::Tabs)
            } else {
                None
            }
            .filter(|k| allowed(*k));
            debug!("down  x={x:.3} y={y:.3} corner {corner:?}");
            // A touch anywhere other than the same corner ends the double-tap wait.
            if s.last_tap.is_some() && s.last_tap != corner {
                settle_single_tap(s);
            }
            if corner.is_some() {
                CORNER_GUARD.store(true, Ordering::Relaxed);
            }
            s.mode = if corner.is_none() && vertical.is_none() && horizontal.is_none() {
                Mode::Ignored
            } else {
                Mode::Pending { corner, vertical, horizontal }
            };
        }
        Mode::Pending { corner, vertical, horizontal } => {
            let (dx, dy) = ((x - s.start.0).abs(), (y - s.start.1).abs());
            let moved = dx > DEADZONE || dy > DEADZONE;
            if corner.is_some() && (moved || held > TAP_MAX) {
                debug!("not a tap: moved dx={dx:.3} dy={dy:.3}, held {held} ms");
                // Not a tap any more: hand back any click we were holding.
                settle_single_tap(s);
                release_guard(true);
                s.mode = Mode::Pending { corner: None, vertical, horizontal };
            }
            if moved {
                match (vertical, horizontal) {
                    (Some(k), _) if dy > dx => begin_slide(s, k, (x, y)),
                    (_, Some(k)) if dx >= dy => begin_slide(s, k, (x, y)),
                    _ => s.mode = Mode::Ignored,
                }
            }
        }
        Mode::Active(Kind::Volume) => {
            if let Some(target) = slide_level(s, y) {
                if let Some(v) = &s.volume {
                    let _ = v.SetMasterVolumeLevelScalar(target as f32 / 100.0, std::ptr::null());
                    if target > 0 {
                        let _ = v.SetMute(false, std::ptr::null());
                    }
                }
                osd::show(true, target, s.slide_right);
            }
        }
        Mode::Active(Kind::Brightness) => {
            if let Some(target) = slide_level(s, y) {
                set_brightness(target);
                osd::show(false, target, s.slide_right);
            }
        }
        Mode::Active(Kind::Windows) | Mode::Active(Kind::Tabs) => {
            // Alt or Ctrl is already held. Right = Tab, left = Shift+Tab.
            let steps = ((x - s.start.0) / s.cfg.switch_step()) as i32;
            let diff = steps - s.steps_sent;
            for _ in 0..diff {
                tap_key(VK_TAB, 1);
            }
            for _ in 0..-diff {
                chord(&[VK_SHIFT], VK_TAB);
            }
            s.steps_sent = steps;
        }
        Mode::Ignored => {}
    }
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let injected = info.flags & 1 != 0; // our own replayed clicks pass through
        let msg = wp.0 as u32;
        if msg == WM_MOUSEMOVE && SLIDING.load(Ordering::Relaxed) {
            return LRESULT(1); // swallow: pointer holds still during a slide
        }
        if !injected && CORNER_GUARD.load(Ordering::Relaxed) {
            if msg == WM_LBUTTONDOWN {
                SWALLOWED.fetch_or(1, Ordering::Relaxed);
                return LRESULT(1);
            }
            if msg == WM_LBUTTONUP && SWALLOWED.load(Ordering::Relaxed) & 1 != 0 {
                SWALLOWED.fetch_or(2, Ordering::Relaxed);
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

// The mouse hook makes every pointer move in Windows wait for this program, so
// it is only installed while a slide or a corner tap needs it. The rest of the
// time the pointer never passes through us.
thread_local! {
    static HOOK: std::cell::Cell<Option<HHOOK>> = const { std::cell::Cell::new(None) };
}

unsafe fn sync_hook() {
    let wanted = SLIDING.load(Ordering::Relaxed) || CORNER_GUARD.load(Ordering::Relaxed);
    let have = HOOK.get();
    if wanted && have.is_none() {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        HOOK.set(SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), hinst, 0).ok());
    } else if !wanted {
        if let Some(h) = have {
            let _ = UnhookWindowsHookEx(h);
            HOOK.set(None);
        }
    }
}

// ---- tray icon and menu ----

// The taskbar can be light while apps are dark, so this reads the taskbar's own setting.
fn taskbar_is_light() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut c_void),
            Some(&mut size),
        )
        .is_ok()
            && value == 1
    }
}

// Tray icons from the logo kit. Each file holds the icon at 16 to 48 pixels.
const TRAY_ON_DARK: &[u8] = include_bytes!("../assets/tray-ico/periphery-tray-on-dark-taskbar.ico");
const TRAY_OFF_DARK: &[u8] = include_bytes!("../assets/tray-ico/periphery-tray-off-dark-taskbar.ico");
const TRAY_ON_LIGHT: &[u8] = include_bytes!("../assets/tray-ico/periphery-tray-on-light-taskbar.ico");
const TRAY_OFF_LIGHT: &[u8] = include_bytes!("../assets/tray-ico/periphery-tray-off-light-taskbar.ico");

// Picks the picture in an .ico file that fits `want` pixels: the smallest one
// that is big enough, or the largest if none is.
fn ico_frame(ico: &[u8], want: i32) -> Option<(i32, &[u8])> {
    let count = u16::from_le_bytes([*ico.get(4)?, *ico.get(5)?]) as usize;
    let mut best: Option<(i32, &[u8])> = None;
    for i in 0..count {
        let e = ico.get(6 + 16 * i..22 + 16 * i)?;
        let width = if e[0] == 0 { 256 } else { e[0] as i32 };
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let offset = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        let better = match best {
            None => true,
            Some((have, _)) if have >= want => width >= want && width < have,
            Some((have, _)) => width > have,
        };
        if better {
            best = Some((width, ico.get(offset..offset + size)?));
        }
    }
    best
}

unsafe fn make_icon(enabled: bool) -> HICON {
    let ico = match (enabled, taskbar_is_light()) {
        (true, false) => TRAY_ON_DARK,
        (false, false) => TRAY_OFF_DARK,
        (true, true) => TRAY_ON_LIGHT,
        (false, true) => TRAY_OFF_LIGHT,
    };
    let Some((width, frame)) = ico_frame(ico, GetSystemMetrics(SM_CXSMICON)) else {
        return HICON::default();
    };
    CreateIconFromResourceEx(frame, TRUE, 0x0003_0000, width, width, LR_DEFAULTCOLOR).unwrap_or_default()
}

unsafe fn tray(hwnd: HWND, action: NOTIFY_ICON_MESSAGE, enabled: bool) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: make_icon(enabled),
        ..Default::default()
    };
    let tip = if !touchpad::present() {
        "Periphery: no precision touchpad found"
    } else if enabled {
        "Periphery"
    } else {
        "Periphery (off)"
    };
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    let _ = Shell_NotifyIconW(action, &nid);
    let _ = DestroyIcon(nid.hIcon);
}

fn open_settings() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--settings").spawn();
    }
}

// Shows the right-click menu and returns the chosen command, or 0.
unsafe fn show_menu(hwnd: HWND, enabled: bool) -> u32 {
    let Ok(menu) = CreatePopupMenu() else { return 0 };
    let check = if enabled { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(menu, MF_STRING | check, CMD_ENABLED as usize, w!("Enabled"));
    let _ = AppendMenuW(menu, MF_STRING, CMD_SETTINGS as usize, w!("Settings..."));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, w!("Quit"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    // Needed so the menu closes when you click somewhere else.
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
    cmd.0 as u32
}

unsafe fn set_enabled(hwnd: HWND, toggle: bool) {
    let enabled = STATE.with_borrow_mut(|s| {
        let cfg = &mut s.as_mut()?.cfg;
        if toggle {
            cfg.enabled ^= true;
            cfg.save();
        }
        Some(cfg.enabled)
    });
    if let Some(enabled) = enabled {
        tray(hwnd, NIM_MODIFY, enabled);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_INPUT => {
            let now = GetMessageTime() as u32;
            let lag = GetTickCount().wrapping_sub(now);
            if lag > 40 {
                debug!("handling a touch {lag} ms late");
            }
            if let Some(frames) = touchpad::read(HRAWINPUT(lp.0 as _)) {
                // try_borrow: if a touch somehow arrives while another is still being
                // handled, skip it instead of crashing.
                STATE.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(s) = guard.as_mut() {
                            for contacts in &frames {
                                on_frame(s, contacts, now);
                            }
                        }
                    }
                });
            }
        }
        WM_CORNER_ACTION => {
            let slot = STATE.with_borrow(|s| s.as_ref().map(|s| s.cfg.corners[wp.0.min(3)].clone()));
            if let Some(slot) = slot {
                run_slot(&slot);
            }
        }
        WM_RELOAD => {
            // The settings window saved a change.
            STATE.with_borrow_mut(|s| {
                if let Some(s) = s {
                    s.cfg = Config::load();
                }
            });
            set_enabled(hwnd, false);
        }
        WM_SETTINGCHANGE => {
            // The taskbar theme may have changed. Refresh from the message queue,
            // because this message can arrive in the middle of other work.
            let _ = PostMessageW(hwnd, WM_RELOAD, WPARAM(0), LPARAM(0));
        }
        WM_TRAY => {
            let event = lp.0 as u32;
            if event == WM_LBUTTONUP {
                open_settings();
            } else if event == WM_RBUTTONUP {
                // Read the setting first: the menu runs its own message loop, and
                // touches keep arriving while it is open.
                let enabled = STATE.with_borrow(|s| s.as_ref().map_or(true, |s| s.cfg.enabled));
                match show_menu(hwnd, enabled) {
                    CMD_ENABLED => set_enabled(hwnd, true),
                    CMD_SETTINGS => open_settings(),
                    CMD_QUIT => {
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                }
            }
        }
        WM_TIMER if osd::on_timer(wp.0) => {}
        WM_TIMER => {
            let _ = KillTimer(hwnd, wp.0);
            debug!("timer {} fired", wp.0);
            STATE.with_borrow_mut(|s| {
                let Some(s) = s else { return };
                match wp.0 {
                    TIMER_SINGLE_TAP => settle_single_tap(s),
                    // Keep guarding if a new corner touch has already started.
                    TIMER_GUARD_OFF if !matches!(s.mode, Mode::Pending { corner: Some(_), .. }) => {
                        release_guard(false)
                    }
                    _ => {}
                }
            });
        }
        WM_DESTROY => {
            tray(hwnd, NIM_DELETE, false);
            PostQuitMessage(0);
        }
        _ => {
            // Explorer restarted: put the tray icon back.
            if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) {
                let enabled =
                    STATE.with_borrow(|s| s.as_ref().map(|s| s.cfg.enabled)).unwrap_or(true);
                tray(hwnd, NIM_ADD, enabled);
            }
        }
    }
    sync_hook();
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--settings") {
        settings::run();
        return Ok(());
    }
    unsafe {
        DEBUG.store(args.iter().any(|a| a == "--debug"), Ordering::Relaxed);
        // Draw at the screen's real pixel size so the level bar is sharp.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let hinst = GetModuleHandleW(None)?;

        // --osd-test volume|brightness LEVEL left|right : show the level bar for a few seconds.
        if let Some(i) = args.iter().position(|a| a == "--osd-test") {
            osd::init(hinst.into(), HWND::default());
            let arg = |n: usize| args.get(i + n).map(String::as_str).unwrap_or("");
            osd::show(arg(1) != "brightness", arg(2).parse().unwrap_or(62), arg(3) != "left");
            std::thread::sleep(std::time::Duration::from_secs(4));
            return Ok(());
        }

        // Only one copy at a time: two copies would double every gesture.
        let _mutex = CreateMutexW(None, false, w!("PeripherySingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: APP_NAME,
            ..Default::default()
        };
        RegisterClassW(&wc);
        // A normal window that is never shown. It owns the tray icon and its menu.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            APP_NAME,
            APP_NAME,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )?;
        osd::init(hinst.into(), hwnd);
        let cfg = Config::load();
        let enabled = cfg.enabled;
        STATE.set(Some(State {
            hwnd,
            cfg,
            mode: Mode::Idle,
            start: (0.0, 0.0),
            touch_began: 0,
            steps_sent: 0,
            level: 0.0,
            last_level: -1,
            last_y: 0.0,
            slide_right: true,
            volume: None,
            last_tap: None,
        }));

        // Usage page 0x0D (digitizer), usage 0x05 (touch pad). INPUTSINK = receive without focus.
        let rid = RAWINPUTDEVICE {
            usUsagePage: 0x0D,
            usUsage: 0x05,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: hwnd,
        };
        RegisterRawInputDevices(&[rid], size_of::<RAWINPUTDEVICE>() as u32)?;

        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        tray(hwnd, NIM_ADD, enabled);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::split_command;

    #[test]
    fn splits_commands() {
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(split_command("notepad.exe"), pair("notepad.exe", ""));
        assert_eq!(split_command("  notepad.exe  a.txt b.txt "), pair("notepad.exe", "a.txt b.txt"));
        assert_eq!(split_command("\"C:\\My Apps\\x.exe\" --flag"), pair("C:\\My Apps\\x.exe", "--flag"));
        assert_eq!(split_command(""), pair("", ""));
    }
}

#[cfg(test)]
mod icon_tests {
    use super::{ico_frame, TRAY_ON_DARK};

    #[test]
    fn picks_the_icon_size_that_fits() {
        let width = |want| ico_frame(TRAY_ON_DARK, want).map(|(w, _)| w);
        assert_eq!(width(16), Some(16));
        assert_eq!(width(17), Some(20)); // next size up, never a smaller one stretched
        assert_eq!(width(500), Some(48)); // nothing big enough: the largest
        assert_eq!(ico_frame(&[0, 0, 1], 16), None); // not an icon file
    }
}
