// Turns shortcut text such as "ctrl+shift+esc" into keys to press.

use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Returns (modifiers to hold, key to tap), or None if the text is not a shortcut.
pub fn parse(text: &str) -> Option<(Vec<VIRTUAL_KEY>, VIRTUAL_KEY)> {
    let mut mods = vec![];
    let mut key = None;
    for token in text.split('+') {
        let t = token.trim().to_lowercase();
        let modifier = match t.as_str() {
            "ctrl" | "control" => Some(VK_CONTROL),
            "shift" => Some(VK_SHIFT),
            "alt" => Some(VK_MENU),
            "win" | "windows" | "super" | "cmd" => Some(VK_LWIN),
            _ => None,
        };
        if let Some(m) = modifier {
            mods.push(m);
        } else if key.is_none() {
            key = Some(named(&t)?);
        } else {
            return None; // two ordinary keys in one shortcut
        }
    }
    Some((mods, key?))
}

