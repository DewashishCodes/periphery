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

fn named(t: &str) -> Option<VIRTUAL_KEY> {
    let b = t.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) {
        return Some(VIRTUAL_KEY(b[0].to_ascii_uppercase() as u16)); // letters and digits
    }
    if let Some(n) = t.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some(VIRTUAL_KEY(VK_F1.0 + n - 1));
        }
    }
    Some(match t {
        "tab" => VK_TAB,
        "enter" | "return" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "del" | "delete" => VK_DELETE,
        "ins" | "insert" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pgup" | "pageup" => VK_PRIOR,
        "pgdn" | "pagedown" => VK_NEXT,
        "up" | "arrowup" => VK_UP,
        "down" | "arrowdown" => VK_DOWN,
        "left" | "arrowleft" => VK_LEFT,
        "right" | "arrowright" => VK_RIGHT,
        "printscreen" | "prtsc" => VK_SNAPSHOT,
        "minus" | "-" => VK_OEM_MINUS,
        "plus" | "equals" | "=" => VK_OEM_PLUS,
        "comma" | "," => VK_OEM_COMMA,
        "period" | "." => VK_OEM_PERIOD,
        "slash" | "/" => VK_OEM_2,
        "semicolon" | ";" => VK_OEM_1,
        "backtick" | "`" => VK_OEM_3,
        "openbracket" | "[" => VK_OEM_4,
        "backslash" | "\\" => VK_OEM_5,
        "closebracket" | "]" => VK_OEM_6,
        "quote" | "'" => VK_OEM_7,
        "playpause" => VK_MEDIA_PLAY_PAUSE,
        "next" | "nexttrack" => VK_MEDIA_NEXT_TRACK,
        "prev" | "previous" | "prevtrack" => VK_MEDIA_PREV_TRACK,
        "mute" => VK_VOLUME_MUTE,
        "volup" => VK_VOLUME_UP,
        "voldown" => VK_VOLUME_DOWN,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shortcuts() {
        assert_eq!(parse("ctrl+shift+esc"), Some((vec![VK_CONTROL, VK_SHIFT], VK_ESCAPE)));
        assert_eq!(parse(" Win + E "), Some((vec![VK_LWIN], VIRTUAL_KEY(b'E' as u16))));
        assert_eq!(parse("f5"), Some((vec![], VK_F5)));
        assert_eq!(parse("alt+f24"), Some((vec![VK_MENU], VK_F24)));
    }

    #[test]
    fn rejects_what_it_cannot_press() {
        for bad in ["", "ctrl", "ctrl+", "a+b", "f25", "ctrl+banana"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
