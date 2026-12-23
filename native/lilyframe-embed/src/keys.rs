//! Keys: their numbers (GLFW's, the engine's own) by the names the web gives them, and the text a key types.

use lilyframe_host::keys;

/// A key's number by its `KeyboardEvent.code` ("KeyA", "Enter"), by a short name applications use for it ("Esc",
/// "Return", "Shift"), or by the one character on it ("a", "/"); 0 for none.
pub fn from_name(name: &str) -> u32 {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        // (The shifted signs of a US keyboard are on the key of the plain one.)
        let plain = "~`!1@2#3$4%5^6&7*8(9)0_-+={[}]|\\:;\"'<,>.?/".as_bytes().as_chunks::<2>().0;
        let c = u8::try_from(c).map(|c| c.to_ascii_uppercase()).unwrap_or(0);
        let c = plain.iter().find(|pair| pair[0] == c).map_or(c, |pair| pair[1]);
        return if keys::code(i32::from(c)).is_empty() { 0 } else { u32::from(c) };
    }
    let short = [
        ("Esc", "Escape"),
        ("Return", "Enter"),
        ("Shift", "ShiftLeft"),
        ("Control", "ControlLeft"),
        ("Ctrl", "ControlLeft"),
        ("Alt", "AltLeft"),
        ("Option", "AltLeft"),
        ("Meta", "MetaLeft"),
        ("Command", "MetaLeft"),
        ("Super", "MetaLeft"),
        ("SuperLeft", "MetaLeft"),
        ("SuperRight", "MetaRight"),
        ("Left", "ArrowLeft"),
        ("Right", "ArrowRight"),
        ("Up", "ArrowUp"),
        ("Down", "ArrowDown"),
        ("Menu", "ContextMenu"),
        ("NumpadReturn", "NumpadEnter"),
    ];
    let name = short.iter().find(|(s, _)| *s == name).map_or(name, |(_, code)| code);
    if name.is_empty() {
        return 0;
    }
    (32..=348).find(|&k| keys::code(k) == name).map_or(0, |k| k as u32)
}

/// Whether the engine knows a key's number (0: a key it has no number for, still told to the page as one).
pub fn known(key: u32) -> bool {
    key == 0 || (key <= 348 && !keys::code(key as i32).is_empty())
}

/// What a key pressed with these modifiers types of `text`: nothing with Control or Command held (a shortcut's letter),
/// but with Control and Alt together (AltGr on Windows), nor for a control character or one of the codes macOS gives its
/// arrow and function keys (U+F700 to U+F8FF).
pub fn typed(text: &str, mods: i32) -> String {
    if mods & keys::MOD_SUPER != 0 || (mods & keys::MOD_CONTROL != 0 && mods & keys::MOD_ALT == 0) {
        return String::new();
    }
    text.chars().filter(|c| !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(c)).collect()
}

/// The key of a shortcut, by the letter the application says it types ("a", or the control character some systems give in
/// its place): the engine takes a key for its place, and asks the system what that place types, where it can (macOS, the
/// main thread). The place that gives this letter back there; elsewhere the letter's own key.
pub fn shortcut(key: i32, text: &str, mods: i32) -> i32 {
    let altgr = mods & keys::MOD_CONTROL != 0 && mods & keys::MOD_ALT != 0 && mods & keys::MOD_SUPER == 0;
    if mods & (keys::MOD_CONTROL | keys::MOD_SUPER) == 0 || altgr {
        return key;
    }
    let mut chars = text.chars();
    let letter = match (chars.next(), chars.next()) {
        (Some(c @ '\u{1}'..='\u{1A}'), None) if mods & keys::MOD_CONTROL != 0 && !matches!(key, 256..=348) => c as i32 + 0x40,
        (Some(c), None) if c.is_ascii_alphabetic() => c.to_ascii_uppercase() as i32,
        _ => return key,
    };
    lilyframe_host::keyboard::place(letter, mods)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_by_their_names() {
        assert_eq!((from_name("KeyA"), from_name("a"), from_name("A")), (65, 65, 65));
        assert_eq!((from_name("Digit1"), from_name("1"), from_name("!")), (49, 49, 49));
        assert_eq!((from_name("/"), from_name("?"), from_name("Slash")), (47, 47, 47));
        assert_eq!((from_name("Enter"), from_name("Return"), from_name("Escape"), from_name(" ")), (257, 257, 256, 32));
        assert_eq!((from_name("ArrowLeft"), from_name("F5"), from_name("F24"), from_name("Numpad0")), (263, 294, 313, 320));
        assert_eq!((from_name("ShiftRight"), from_name("ContextMenu"), from_name("IntlBackslash")), (344, 348, 161));
        assert_eq!((from_name(""), from_name("KeyÉ"), from_name("é"), from_name("\u{1}"), from_name("keya")), (0, 0, 0, 0, 0));
        assert!(known(0) && known(65) && !known(1) && !known(349) && !known(u32::MAX));
    }

    #[test]
    fn a_shortcut_is_its_letters() {
        // (A test's thread is not the main one: the letter's own key.)
        assert_eq!(shortcut(81, "a", keys::MOD_SUPER), 65);
        assert_eq!(shortcut(81, "\u{1}", keys::MOD_CONTROL), 65);
        assert_eq!(shortcut(0, "V", keys::MOD_CONTROL), 86);
        assert_eq!((shortcut(81, "a", 0), shortcut(81, "", keys::MOD_SUPER), shortcut(49, "&", keys::MOD_SUPER)), (81, 81, 49));
        assert_eq!(shortcut(69, "\u{5}", keys::MOD_CONTROL | keys::MOD_ALT), 69);
        // (Control and Enter, or Tab, give a control character too.)
        assert_eq!((shortcut(257, "\r", keys::MOD_CONTROL), shortcut(258, "\t", keys::MOD_CONTROL)), (257, 258));
    }

    #[test]
    fn a_shortcut_types_nothing() {
        assert_eq!(typed("c", keys::MOD_SUPER), "");
        assert_eq!(typed("\u{3}", keys::MOD_CONTROL), "");
        assert_eq!(typed("€", keys::MOD_CONTROL | keys::MOD_ALT), "€");
        assert_eq!(
            (typed("\r", 0), typed("\u{F702}", 0), typed("É", keys::MOD_SHIFT)),
            (String::new(), String::new(), "É".into())
        );
    }
}
