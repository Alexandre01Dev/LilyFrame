//! The input an app gives a windowless browser (`send_mouse_click_event`, `send_mouse_move_event`,
//! `send_mouse_wheel_event`, `send_key_event`: OBS's "Interact" window over a browser source), as FrogLight takes it:
//! lilyframe-host's `view_link::Input` in JSON (`{"e":"move","x":..,"y":..}`...), the input a window gives its page,
//! in GLFW's terms. frames.rs hands it to FrogLight through the section `<name>-input`.

/// `cef_mouse_event_t`: where, in the view's pixels, and the event flags held.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MouseEvent {
    pub x: i32,
    pub y: i32,
    pub modifiers: u32,
}

/// `cef_key_event_t` (CEF 127's, without a size member).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyEvent {
    /// KEYEVENT_RAWKEYDOWN 0, KEYEVENT_KEYDOWN 1, KEYEVENT_KEYUP 2, KEYEVENT_CHAR 3.
    pub kind: i32,
    pub modifiers: u32,
    /// The virtual key (a character's code for KEYEVENT_CHAR).
    pub windows_key_code: i32,
    pub native_key_code: i32,
    pub is_system_key: i32,
    pub character: u16,
    pub unmodified_character: u16,
    pub focus_on_editable_field: i32,
}

pub const KEYEVENT_RAWKEYDOWN: i32 = 0;
pub const KEYEVENT_KEYDOWN: i32 = 1;
pub const KEYEVENT_KEYUP: i32 = 2;
pub const KEYEVENT_CHAR: i32 = 3;

/// CEF's event flags as GLFW's modifier bits (Shift 1, Control 2, Alt 4, Super 8, Caps Lock 0x10, Num Lock 0x20).
pub fn glfw_mods(flags: u32) -> i32 {
    let mut mods = 0;
    for (flag, bit) in [(1 << 1, 0x01), (1 << 2, 0x02), (1 << 3, 0x04), (1 << 7, 0x08), (1 << 0, 0x10), (1 << 8, 0x20)] {
        if flags & flag != 0 {
            mods |= bit;
        }
    }
    mods
}

/// CEF's mouse button (MBT_LEFT 0, MBT_MIDDLE 1, MBT_RIGHT 2) as GLFW's (left 0, right 1, middle 2).
pub fn glfw_button(button: i32) -> i32 {
    match button {
        1 => 2,
        2 => 1,
        _ => 0,
    }
}

/// A Windows virtual key as GLFW names it (as FrogLight's cpu.rs `glfw_key`, the same on a US layout), or None for a
/// key GLFW has no name for.
pub fn glfw_key(vk: i32) -> Option<i32> {
    Some(match vk {
        0x30..=0x39 | 0x41..=0x5A => vk,
        0x20 => 32,
        0x0D => 257,
        0x1B => 256,
        0x09 => 258,
        0x08 => 259,
        0x2D => 260,
        0x2E => 261,
        0x27 => 262,
        0x25 => 263,
        0x28 => 264,
        0x26 => 265,
        0x21 => 266,
        0x22 => 267,
        0x24 => 268,
        0x23 => 269,
        0x14 => 280,
        0x91 => 281,
        0x90 => 282,
        0x2C => 283,
        0x13 => 284,
        0x70..=0x87 => 290 + (vk - 0x70),
        0x60..=0x69 => 320 + (vk - 0x60),
        0x6E => 330,
        0x6F => 331,
        0x6A => 332,
        0x6D => 333,
        0x6B => 334,
        0xBA => 59,
        0xBB => 61,
        0xBC => 44,
        0xBD => 45,
        0xBE => 46,
        0xBF => 47,
        0xC0 => 96,
        0xDB => 91,
        0xDC => 92,
        0xDD => 93,
        0xDE => 39,
        0x10 | 0xA0 => 340,
        0x11 | 0xA2 => 341,
        0x12 | 0xA4 => 342,
        0x5B => 343,
        0xA1 => 344,
        0xA3 => 345,
        0xA5 => 346,
        0x5C => 347,
        0x5D => 348,
        _ => return None,
    })
}

fn moved(e: &MouseEvent) -> String {
    format!("{{\"e\":\"move\",\"x\":{},\"y\":{}}}", e.x, e.y)
}

/// `send_mouse_move_event`: the pointer over the view, or gone from it.
pub fn mouse_move(e: &MouseEvent, leave: bool) -> Vec<String> {
    if leave { vec!["{\"e\":\"leave\"}".into()] } else { vec![moved(e)] }
}

/// `send_mouse_click_event`: the pointer where the button went, then the button. (A double click is the second of
/// two presses close in time and place, as FrogLight counts them from its window's: CEF's click count is not needed.)
pub fn mouse_click(e: &MouseEvent, button: i32, up: bool) -> Vec<String> {
    vec![
        moved(e),
        format!("{{\"e\":\"button\",\"b\":{},\"a\":{},\"m\":{}}}", glfw_button(button), if up { 0 } else { 1 }, glfw_mods(e.modifiers)),
    ]
}

/// `send_mouse_wheel_event`: the pointer, then the wheel's notches (CEF's deltas are 120 a notch, positive up and
/// left, as Windows's wheel and GLFW's offsets).
pub fn mouse_wheel(e: &MouseEvent, dx: i32, dy: i32) -> Vec<String> {
    vec![
        moved(e),
        format!("{{\"e\":\"scroll\",\"dx\":{},\"dy\":{},\"m\":{}}}", dx as f64 / 120.0, dy as f64 / 120.0, glfw_mods(e.modifiers)),
    ]
}

/// `send_key_event`: a key down (`held`: the keys down now, so that a key down again before it is up repeats), up, or
/// the character it typed. A control character types nothing (GLFW gives none: Enter, Tab and Backspace are their
/// keys), nor half of a surrogate pair.
pub fn key(e: &KeyEvent, held: &mut Vec<i32>) -> Vec<String> {
    let mods = glfw_mods(e.modifiers);
    let typed = |code: u32| -> Option<String> {
        let c = char::from_u32(code)?;
        (!c.is_control()).then(|| format!("{{\"e\":\"char\",\"c\":{code}}}"))
    };
    match e.kind {
        KEYEVENT_RAWKEYDOWN | KEYEVENT_KEYDOWN => {
            let mut out = Vec::new();
            if let Some(key) = glfw_key(e.windows_key_code) {
                let action = if held.contains(&key) { 2 } else { 1 };
                if action == 1 {
                    held.push(key);
                }
                out.push(format!("{{\"e\":\"key\",\"k\":{key},\"a\":{action},\"m\":{mods}}}"));
            }
            // (KEYEVENT_KEYDOWN is a key and the character it types at once.)
            if e.kind == KEYEVENT_KEYDOWN && e.character != 0 {
                out.extend(typed(e.character as u32));
            }
            out
        }
        KEYEVENT_KEYUP => match glfw_key(e.windows_key_code) {
            Some(key) => {
                held.retain(|k| *k != key);
                vec![format!("{{\"e\":\"key\",\"k\":{key},\"a\":0,\"m\":{mods}}}")]
            }
            None => Vec::new(),
        },
        KEYEVENT_CHAR => {
            let code = if e.character != 0 { e.character as u32 } else { e.windows_key_code as u32 };
            typed(code).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_and_buttons_are_glfws() {
        // Shift, Control, Alt, Command, Caps Lock, Num Lock; the mouse buttons' flags are not modifiers.
        assert_eq!(glfw_mods(2 | 4 | 8), 1 | 2 | 4);
        assert_eq!(glfw_mods(128 | 1 | 256), 8 | 0x10 | 0x20);
        assert_eq!(glfw_mods(16 | 32 | 64), 0);
        assert_eq!((glfw_button(0), glfw_button(1), glfw_button(2)), (0, 2, 1));
    }

    #[test]
    fn a_click_puts_the_pointer_where_it_is_then_presses() {
        let e = MouseEvent { x: 12, y: 34, modifiers: 2 };
        assert_eq!(mouse_click(&e, 0, false), vec![r#"{"e":"move","x":12,"y":34}"#, r#"{"e":"button","b":0,"a":1,"m":1}"#]);
        assert_eq!(mouse_click(&e, 2, true)[1], r#"{"e":"button","b":1,"a":0,"m":1}"#);
        assert_eq!(mouse_move(&e, true), vec![r#"{"e":"leave"}"#]);
        assert_eq!(mouse_wheel(&e, 0, -240)[1], r#"{"e":"scroll","dx":0,"dy":-2,"m":1}"#);
    }

    /// As OBS sends a key typed in its Interact window: RAWKEYDOWN with the virtual key, CHAR with the character, then
    /// KEYUP.
    #[test]
    fn a_typed_key_is_its_key_its_character_then_its_release() {
        let mut held = Vec::new();
        let down = KeyEvent { kind: KEYEVENT_RAWKEYDOWN, modifiers: 2, windows_key_code: 0x41, character: 'A' as u16, ..Default::default() };
        assert_eq!(key(&down, &mut held), vec![r#"{"e":"key","k":65,"a":1,"m":1}"#]);
        assert_eq!(key(&down, &mut held), vec![r#"{"e":"key","k":65,"a":2,"m":1}"#], "held: it repeats");
        let ch = KeyEvent { kind: KEYEVENT_CHAR, windows_key_code: 'A' as i32, character: 'A' as u16, ..Default::default() };
        assert_eq!(key(&ch, &mut held), vec![r#"{"e":"char","c":65}"#]);
        let up = KeyEvent { kind: KEYEVENT_KEYUP, windows_key_code: 0x41, ..Default::default() };
        assert_eq!(key(&up, &mut held), vec![r#"{"e":"key","k":65,"a":0,"m":0}"#]);
        assert!(held.is_empty());
        // Enter's CHAR (a carriage return) types nothing: its key is Enter.
        let enter = KeyEvent { kind: KEYEVENT_CHAR, windows_key_code: 13, character: 13, ..Default::default() };
        assert!(key(&enter, &mut held).is_empty());
        let arrow = KeyEvent { kind: KEYEVENT_RAWKEYDOWN, windows_key_code: 0x25, ..Default::default() };
        assert_eq!(key(&arrow, &mut held), vec![r#"{"e":"key","k":263,"a":1,"m":0}"#]);
    }
}
