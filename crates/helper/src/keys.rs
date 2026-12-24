//! Names of keys as an AI writes them, such as `ctrl+s`, `Return` or `Page_Down`.

/// A key of Windows and what the person reads about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub vk: u16,
    pub name: String,
}

const CTRL: u16 = 0x11;
const ALT: u16 = 0x12;
const WINDOWS: u16 = 0x5b;

/// Every way to write a key, its number and its name.
const NAMES: &[(&[&str], u16, &str)] = &[
    (&["ctrl", "control", "control_l", "control_r", "ctrl_l", "ctrl_r", "controlormeta"], CTRL, "Ctrl"),
    (&["shift", "shift_l", "shift_r"], 0x10, "Shift"),
    (&["alt", "alt_l", "alt_r", "option"], ALT, "Alt"),
    (&["altgr", "alt_gr", "iso_level3_shift"], 0xa5, "AltGr"),
    (&["super", "super_l", "super_r", "win", "windows", "cmd", "command", "meta", "meta_l"], WINDOWS, "Windows"),
    (&["return", "enter", "kp_enter"], 0x0d, "Enter"),
    (&["tab"], 0x09, "Tab"),
    (&["escape", "esc"], 0x1b, "Esc"),
    (&["space", "spacebar"], 0x20, "Space"),
    (&["backspace"], 0x08, "Backspace"),
    (&["delete", "del", "kp_delete"], 0x2e, "Delete"),
    (&["insert", "ins"], 0x2d, "Insert"),
    (&["home"], 0x24, "Home"),
    (&["end"], 0x23, "End"),
    (&["page_up", "pageup", "pgup", "prior"], 0x21, "Page up"),
    (&["page_down", "pagedown", "pgdn", "next"], 0x22, "Page down"),
    (&["up", "arrowup", "arrow_up"], 0x26, "Up"),
    (&["down", "arrowdown", "arrow_down"], 0x28, "Down"),
    (&["left", "arrowleft", "arrow_left"], 0x25, "Left"),
    (&["right", "arrowright", "arrow_right"], 0x27, "Right"),
    (&["caps_lock", "capslock"], 0x14, "Caps Lock"),
    (&["num_lock", "numlock"], 0x90, "Num Lock"),
    (&["print", "printscreen", "print_screen", "prtsc", "prtscn", "sys_req"], 0x2c, "Print"),
    (&["pause", "break"], 0x13, "Pause"),
    (&["menu", "apps", "contextmenu", "context_menu"], 0x5d, "Menu"),
    (&["minus", "-", "underscore"], 0xbd, "-"),
    (&["plus", "+", "equal", "="], 0xbb, "+"),
    (&["comma", ",", "less"], 0xbc, ","),
    (&["period", ".", "dot", "greater"], 0xbe, "."),
    (&["slash", "/", "question"], 0xbf, "/"),
    (&["semicolon", ";", "colon"], 0xba, ";"),
    (&["grave", "`", "backtick", "asciitilde"], 0xc0, "`"),
    (&["bracketleft", "["], 0xdb, "["),
    (&["bracketright", "]"], 0xdd, "]"),
    (&["backslash", "\\"], 0xdc, "\\"),
    (&["apostrophe", "'", "quote"], 0xde, "'"),
    (&["kp_add"], 0x6b, "+"),
    (&["kp_subtract"], 0x6d, "-"),
    (&["kp_multiply"], 0x6a, "*"),
    (&["kp_divide"], 0x6f, "/"),
    (&["xf86audiomute", "volumemute", "volume_mute"], 0xad, "Mute"),
    (&["xf86audiolowervolume", "volumedown", "volume_down"], 0xae, "Volume down"),
    (&["xf86audioraisevolume", "volumeup", "volume_up"], 0xaf, "Volume up"),
    (&["xf86audionext", "medianexttrack"], 0xb0, "Next track"),
    (&["xf86audioprev", "mediaprevioustrack"], 0xb1, "Previous track"),
    (&["xf86audiostop", "mediastop"], 0xb2, "Stop playing"),
    (&["xf86audioplay", "xf86audiopause", "mediaplaypause"], 0xb3, "Play or pause"),
];

/// Reads keys that are held at the same time. The error is for the AI.
pub fn read(text: &str) -> Result<Vec<Key>, String> {
    let text = text.trim();
    let mut names: Vec<&str> = match text {
        "+" => vec!["+"],
        _ => text.split('+').map(str::trim).collect(),
    };
    // `ctrl++` means Ctrl and the plus key.
    if names.len() > 2 && names.ends_with(&["", ""]) {
        names.truncate(names.len() - 2);
        names.push("+");
    }
    let keys = names.iter().map(|name| key(name).ok_or_else(|| format!("Error: There is no key named \"{name}\".")));
    let keys = keys.collect::<Result<Vec<_>, _>>()?;
    let holds = |vk| keys.iter().any(|key| key.vk == vk);
    if holds(WINDOWS) && holds(0x4c) || holds(CTRL) && holds(ALT) && holds(0x2e) {
        return Err("Error: This would lock the PC, and nobody could unlock it from far away.".into());
    }
    Ok(keys)
}

/// The number of a key with one character that lies in the same place on nearly every keyboard.
pub fn plain(character: char) -> Option<u16> {
    let plain = character.is_ascii_lowercase() || character.is_ascii_digit();
    plain.then(|| character.to_ascii_uppercase() as u16)
}

fn key(name: &str) -> Option<Key> {
    let small = name.to_ascii_lowercase();
    if let Some((_, vk, name)) = NAMES.iter().find(|(names, ..)| names.contains(&small.as_str())) {
        return Some(Key { vk: *vk, name: (*name).into() });
    }
    let mut characters = small.chars();
    if let (Some(only), None) = (characters.next(), characters.next()) {
        return plain(only).map(|vk| Key { vk, name: small.to_uppercase() });
    }
    let number = |start: &str, most: u16| small.strip_prefix(start)?.parse::<u16>().ok().filter(|n| *n <= most);
    if let Some(n) = number("f", 24).filter(|n| *n > 0) {
        return Some(Key { vk: 0x6f + n, name: format!("F{n}") });
    }
    number("kp_", 9).map(|n| Key { vk: 0x60 + n, name: n.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(text: &str) -> Vec<u16> {
        read(text).unwrap().iter().map(|key| key.vk).collect()
    }

    #[test]
    fn keys_have_many_names() {
        assert_eq!(numbers("Return"), [0x0d]);
        assert_eq!(numbers("ctrl+s"), [0x11, 0x53]);
        assert_eq!(numbers("ctrl + Shift + T"), [0x11, 0x10, 0x54]);
        assert_eq!(numbers("alt+Tab"), [0x12, 0x09]);
        assert_eq!(numbers("super"), [0x5b]);
        assert_eq!(numbers("Page_Down"), [0x22]);
        assert_eq!((numbers("F5"), numbers("f12")), (vec![0x74], vec![0x7b]));
        assert_eq!(numbers("KP_7"), [0x67]);
        assert_eq!((numbers("ctrl++"), numbers("ctrl+minus"), numbers("+")), (vec![0x11, 0xbb], vec![0x11, 0xbd], vec![0xbb]));
        assert_eq!(numbers("ctrl+0"), [0x11, 0x30]);
        let name = |text| read(text).unwrap().into_iter().map(|key| key.name).collect::<Vec<_>>().join("+");
        assert_eq!((name("ctrl+s"), name("super+Up"), name("f5")), ("Ctrl+S".into(), "Windows+Up".into(), "F5".into()));
    }

    #[test]
    fn unknown_keys_are_named() {
        for text in ["", "ctrl+", "hyper+x", "F25", "F0", "ctrl+é", "KP_12"] {
            assert!(read(text).is_err(), "{text}");
        }
        assert_eq!(read("ctrl+hyper").unwrap_err(), "Error: There is no key named \"hyper\".");
    }

    #[test]
    fn it_does_not_lock_the_person_out() {
        for text in ["super+l", "Win+L", "ctrl+alt+Delete"] {
            assert!(read(text).unwrap_err().contains("lock"), "{text}");
        }
        assert!(read("ctrl+l").is_ok() && read("super+d").is_ok());
    }
}
