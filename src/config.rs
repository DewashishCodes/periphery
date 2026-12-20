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

