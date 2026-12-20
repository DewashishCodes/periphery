// Settings, saved as plain "key=value" lines in %APPDATA%\Periphery\config.txt.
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

impl Config {
    fn path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Periphery").join("config.txt"))
    }

    pub fn load() -> Config {
        match Config::path().and_then(|p| fs::read_to_string(p).ok()) {
            Some(text) => Config::from_text(&text),
            None => Config::default(),
        }
    }

    fn from_text(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let flag = v == "true";
            let level = v.parse::<u8>().unwrap_or(1).min(2);
            match k {
                "enabled" => c.enabled = flag,
                "volume" => c.volume = flag,
                "brightness" => c.brightness = flag,
                "windows" => c.windows = flag,
                "tabs" => c.tabs = flag,
                "swap_sides" => c.swap_sides = flag,
                "hold_pointer" => c.hold_pointer = flag,
                "fine_control" => c.fine_control = flag,
                "precise" => c.precise = flag,
                "edge" => c.edge = level,
                "speed" => c.speed = level,
                _ => {
                    if let Some(i) = CORNER_KEYS.iter().position(|ck| *ck == k) {
                        if let Some(slot) = Slot::from_text(v) {
                            c.corners[i] = slot;
                        }
                    }
                }
            }
        }
        c
    }

    fn to_text(&self) -> String {
        let mut out = format!(
            "enabled={}\nvolume={}\nbrightness={}\nwindows={}\ntabs={}\nswap_sides={}\nhold_pointer={}\nfine_control={}\nprecise={}\nedge={}\nspeed={}\n",
            self.enabled, self.volume, self.brightness, self.windows, self.tabs, self.swap_sides,
            self.hold_pointer, self.fine_control, self.precise, self.edge, self.speed,
        );
        for (key, slot) in CORNER_KEYS.iter().zip(&self.corners) {
            out.push_str(&format!("{key}={}\n", slot.to_text()));
        }
        out
    }

    pub fn save(&self) {
        let Some(path) = Config::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(path, self.to_text());
    }

    // All sizes are fractions of the pad: x of its width, y of its height.

    fn edge_scale(&self) -> f32 {
        [0.65, 1.0, 1.45][self.edge as usize]
    }
    /// Left and right strip width.
    pub fn edge_x(&self) -> f32 {
        0.09 * self.edge_scale()
    }
    /// Top strip. A finger cannot reach above about 0.06, so it starts from there.
    pub fn edge_top(&self) -> f32 {
        0.06 + 0.12 * self.edge_scale()
    }
    pub fn edge_bottom(&self) -> f32 {
        0.14 * self.edge_scale()
    }
    /// Pad height that covers the whole 0 to 100 range.
    pub fn full_slide(&self) -> f32 {
        [1.2, 0.8, 0.5][self.speed as usize]
    }
    /// Pad width per window or tab.
    pub fn switch_step(&self) -> f32 {
        [0.13, 0.09, 0.06][self.speed as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_then_load_gives_the_same_settings() {
        // Every field differs from its default, so a field missing from either
        // the writer or the reader makes this fail.
        let c = Config {
            enabled: false,
            volume: false,
            brightness: false,
            windows: false,
            tabs: false,
            swap_sides: true,
            hold_pointer: false,
            fine_control: false,
            precise: true,
            edge: 2,
            speed: 0,
            corners: [
                Slot::Keys("ctrl+shift+esc".into()),
                Slot::Run("\"C:\\My Apps\\x.exe\" --a=b".into()),
                Slot::Builtin(Action::Lock),
                Slot::Builtin(Action::Mute),
            ],
        };
        assert_eq!(Config::from_text(&c.to_text()), c);
    }

    #[test]
    fn bad_lines_keep_the_defaults() {
        let c = Config::from_text("edge=99\nspeed=fast\ncorner_top_left=unknown\nnonsense\n");
        assert_eq!(c.edge, 2);
        assert_eq!(c.speed, 1);
        assert_eq!(c.corners, Config::default().corners);
    }
}
