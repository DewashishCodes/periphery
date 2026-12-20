// Settings, saved as plain "key=value" lines in %APPDATA%\EdgeSlide\config.txt.
// The tray app and the settings window are separate processes that share this file.

use std::fs;
use std::path::PathBuf;

/// Built-in things a corner can do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Nothing,
    Terminal,
    Screenshot,
    Claude,
    TaskView,
    Mute,
    PlayPause,
    ShowDesktop,
    Lock,
}

impl Action {
    pub const ALL: [Action; 9] = [
        Action::Nothing,
        Action::Terminal,
        Action::Screenshot,
        Action::Claude,
        Action::TaskView,
        Action::Mute,
        Action::PlayPause,
        Action::ShowDesktop,
        Action::Lock,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::Nothing => "Nothing",
            Action::Terminal => "Open Terminal",
            Action::Screenshot => "Screenshot",
            Action::Claude => "Open Claude",
            Action::TaskView => "Task View",
            Action::Mute => "Mute",
            Action::PlayPause => "Play / Pause",
            Action::ShowDesktop => "Show desktop",
            Action::Lock => "Lock screen",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Action::Nothing => "nothing",
            Action::Terminal => "terminal",
            Action::Screenshot => "screenshot",
            Action::Claude => "claude",
            Action::TaskView => "taskview",
            Action::Mute => "mute",
            Action::PlayPause => "playpause",
            Action::ShowDesktop => "showdesktop",
            Action::Lock => "lock",
        }
    }
}

/// What a corner double-tap does: a built-in action or one of the user's own.
#[derive(Clone, PartialEq, Debug)]
pub enum Slot {
    Builtin(Action),
    Keys(String), // a keyboard shortcut, such as "ctrl+shift+esc"
    Run(String),  // an app, file or web address to open, with optional arguments
}

impl Slot {
    pub fn is_nothing(&self) -> bool {
        match self {
            Slot::Builtin(a) => *a == Action::Nothing,
            Slot::Keys(s) | Slot::Run(s) => s.trim().is_empty(),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Slot::Builtin(a) => a.label(),
            Slot::Keys(_) => "Keyboard shortcut",
            Slot::Run(_) => "Open app or file",
        }
    }

    fn to_text(&self) -> String {
        match self {
            Slot::Builtin(a) => a.name().to_string(),
            Slot::Keys(s) => format!("keys:{s}"),
            Slot::Run(s) => format!("run:{s}"),
        }
    }

    fn from_text(v: &str) -> Option<Slot> {
        if let Some(s) = v.strip_prefix("keys:") {
            return Some(Slot::Keys(s.to_string()));
        }
        if let Some(s) = v.strip_prefix("run:") {
            return Some(Slot::Run(s.to_string()));
        }
        Action::ALL.into_iter().find(|a| a.name() == v).map(Slot::Builtin)
    }
}

pub const CORNER_NAMES: [&str; 4] = ["Top left", "Top right", "Bottom left", "Bottom right"];
const CORNER_KEYS: [&str; 4] =
    ["corner_top_left", "corner_top_right", "corner_bottom_left", "corner_bottom_right"];

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub enabled: bool,
    pub volume: bool,
    pub brightness: bool,
    pub windows: bool,
    pub tabs: bool,
    pub swap_sides: bool,   // volume on the left, brightness on the right
    pub hold_pointer: bool, // pointer stays put during a slide
    pub fine_control: bool, // holding Shift while sliding gives 4x finer steps
    pub precise: bool,      // always use the finer steps
    pub edge: u8,           // 0 narrow, 1 normal, 2 wide
    pub speed: u8,          // 0 slow, 1 normal, 2 fast
    pub corners: [Slot; 4], // top left, top right, bottom left, bottom right
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            volume: true,
            brightness: true,
            windows: true,
            tabs: true,
            swap_sides: false,
            hold_pointer: true,
            fine_control: true,
            precise: false,
            edge: 1,
            speed: 1,
            corners: [
                Slot::Builtin(Action::Terminal),
                Slot::Builtin(Action::Screenshot),
                Slot::Builtin(Action::Nothing),
                Slot::Builtin(Action::TaskView),
            ],
        }
    }
}

