//! The user's keyboard layout on macOS: what a key's place types on it. GLFW names a key by its place on a US keyboard;
//! a page is told the character (KeyboardEvent.key), and a shortcut is its character's: Cmd+A on an AZERTY keyboard is
//! the key at the US Q. The character a key types comes with it, but none comes with Command held, nor from a dead key.

use crate::input::keys;

/// What a key does on the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Char(char),
    /// An accent that waits for the letter it goes on.
    Dead,
}

/// The layout asked: a key's virtual code and the modifiers held (`SHIFT`, `OPTION`, `COMMAND`); None: it types nothing.
type Layout<'a> = &'a dyn Fn(u16, u32) -> Option<Named>;

const COMMAND: u32 = 1;
const SHIFT: u32 = 2;
const OPTION: u32 = 8;

/// GLFW's printable keys and macOS's virtual codes: both are places.
const PLACES: [(i32, u16); 48] = [
    (65, 0x00), (66, 0x0B), (67, 0x08), (68, 0x02), (69, 0x0E), (70, 0x03), (71, 0x05), (72, 0x04), (73, 0x22), (74, 0x26),
    (75, 0x28), (76, 0x25), (77, 0x2E), (78, 0x2D), (79, 0x1F), (80, 0x23), (81, 0x0C), (82, 0x0F), (83, 0x01), (84, 0x11),
    (85, 0x20), (86, 0x09), (87, 0x0D), (88, 0x07), (89, 0x10), (90, 0x06), (48, 0x1D), (49, 0x12), (50, 0x13), (51, 0x14),
    (52, 0x15), (53, 0x17), (54, 0x16), (55, 0x1A), (56, 0x1C), (57, 0x19), (39, 0x27), (44, 0x2B), (45, 0x1B), (46, 0x2F),
    (47, 0x2C), (59, 0x29), (61, 0x18), (91, 0x21), (92, 0x2A), (93, 0x1E), (96, 0x32), (161, 0x0A),
];

/// The digits' row: its keys are the digits whatever they type (an AZERTY keyboard's `&` is Cmd+1).
fn digit(key: i32) -> bool {
    (48..=57).contains(&key)
}

/// The key GLFW would name by the character this one types, with these modifiers (a layout may answer Command its own way);
/// None when no US key types it plainly (a Cyrillic letter): the key stays its place's.
fn named_key(layout: Layout, key: i32, state: u32) -> Option<i32> {
    let place = PLACES.iter().find(|p| p.0 == key && !digit(key))?.1;
    let Some(Named::Char(c)) = layout(place, state) else { return None };
    PLACES.iter().map(|p| p.0).find(|&k| keys::name(k, 0).chars().eq([c]))
}

/// The state a shortcut's key is asked in.
fn shortcut(mods: i32) -> u32 {
    if mods & keys::MOD_SUPER != 0 { COMMAND } else { 0 }
}

/// The key's `keyCode` and name on a layout. (Shift with Command is left to the caller: the layouts leave it out there.)
fn named_on(layout: Layout, key: i32, mods: i32) -> Option<(u32, Option<Named>)> {
    let place = PLACES.iter().find(|p| p.0 == key)?.1;
    let held = |m: i32, bit: u32| if mods & m != 0 { bit } else { 0 };
    let state = if mods & keys::MOD_SUPER != 0 { COMMAND } else { held(keys::MOD_SHIFT, SHIFT) | held(keys::MOD_ALT, OPTION) };
    // (The code is the key's own, whatever Shift or Option makes it type.)
    Some((keys::key_code(named_key(layout, key, shortcut(mods)).unwrap_or(key)), layout(place, state)))
}

/// The place that types a key's character on a layout: where a scripted key, named by its letter, is on the keyboard.
fn place_on(layout: Layout, key: i32, mods: i32) -> i32 {
    let state = shortcut(mods);
    // (Its own place first, for a layout that types a character twice.)
    if named_key(layout, key, state) == Some(key) {
        return key;
    }
    PLACES.iter().map(|p| p.0).find(|&k| named_key(layout, k, state) == Some(key)).unwrap_or(key)
}

/// `named_on` the keyboard's layout; None off the main thread (macOS answers there alone) and off macOS.
pub fn named(key: i32, mods: i32) -> Option<(u32, Option<Named>)> {
    with_layout(|layout| named_on(layout, key, mods)).flatten()
}

/// The key of a shortcut, by the character it is on the user's keyboard; the key itself when nothing is asked.
pub fn shortcut_key(key: i32, mods: i32) -> i32 {
    if mods & (keys::MOD_CONTROL | keys::MOD_SUPER) == 0 {
        return key;
    }
    with_layout(|layout| named_key(layout, key, shortcut(mods))).flatten().unwrap_or(key)
}

/// `place_on` the keyboard's layout.
pub fn place(key: i32, mods: i32) -> i32 {
    with_layout(|layout| place_on(layout, key, mods)).unwrap_or(key)
}

/// The virtual code of the key that types a character with Command held (a menu's item pressing its keys).
pub fn code_of(c: char) -> Option<u16> {
    with_layout(|layout| PLACES.iter().map(|p| p.1).find(|&code| layout(code, COMMAND) == Some(Named::Char(c)))).flatten()
}

#[cfg(not(target_os = "macos"))]
fn with_layout<R>(_: impl FnOnce(Layout) -> R) -> Option<R> {
    None
}

#[cfg(target_os = "macos")]
fn with_layout<R>(ask: impl FnOnce(Layout) -> R) -> Option<R> {
    use std::ffi::c_void;
    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        static kTISPropertyUnicodeKeyLayoutData: *const c_void;
        fn TISCopyCurrentKeyboardLayoutInputSource() -> *const c_void;
        fn TISGetInputSourceProperty(source: *const c_void, key: *const c_void) -> *const c_void;
        fn LMGetKbdType() -> u8;
        fn UCKeyTranslate(
            layout: *const c_void,
            code: u16,
            action: u16,
            modifiers: u32,
            keyboard: u32,
            options: u32,
            dead: *mut u32,
            room: usize,
            length: *mut usize,
            out: *mut u16,
        ) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFDataGetBytePtr(data: *const c_void) -> *const c_void;
        fn CFRelease(object: *const c_void);
    }
    unsafe extern "C" {
        fn pthread_main_np() -> i32;
    }
    // SAFETY: on the main thread, as the input sources ask; the layout's data belongs to the source, kept until the end.
    unsafe {
        if pthread_main_np() != 1 {
            return None;
        }
        let source = TISCopyCurrentKeyboardLayoutInputSource();
        if source.is_null() {
            return None;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let layout = if data.is_null() { std::ptr::null() } else { CFDataGetBytePtr(data) };
        let answer = (!layout.is_null()).then(|| {
            let keyboard = u32::from(LMGetKbdType());
            ask(&|code, modifiers| {
                let (mut dead, mut length, mut out) = (0u32, 0usize, [0u16; 8]);
                let status =
                    UCKeyTranslate(layout, code, 0, modifiers, keyboard, 0, &mut dead, out.len(), &mut length, out.as_mut_ptr());
                if status != 0 {
                    return None;
                }
                if length == 0 {
                    return (dead != 0).then_some(Named::Dead);
                }
                let first = char::decode_utf16(out[..length.min(out.len())].iter().copied()).next()?.ok()?;
                Some(first).filter(|c| !c.is_control()).map(Named::Char)
            })
        });
        CFRelease(source);
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keys::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_SUPER};

    /// A Belgian keyboard where it differs from a US one; the other keys as a US one's.
    fn belgian(code: u16, state: u32) -> Option<Named> {
        let key = PLACES.iter().find(|p| p.1 == code)?.0;
        let plain = match key {
            65 => 'q',
            81 => 'a',
            90 => 'w',
            87 => 'z',
            77 => ',',
            44 => ';',
            46 => ':',
            47 => '=',
            45 => ')',
            61 => '-',
            59 => 'm',
            49 => '&',
            48 => 'à',
            91 => return Some(if state == SHIFT { Named::Char('¨') } else { Named::Dead }),
            k => keys::name(k, 0).chars().next()?,
        };
        Some(match state {
            SHIFT if key == 49 => Named::Char('1'),
            SHIFT => Named::Char(plain.to_ascii_uppercase()),
            OPTION if key == 78 => Named::Dead,
            OPTION => return None,
            _ => Named::Char(plain),
        })
    }

    #[test]
    fn a_key_is_named_by_the_users_layout() {
        let of = |key: i32, mods: i32| named_on(&belgian, key, mods).unwrap();
        // Cmd+A, at the US Q; Cmd+Z, at the US W; Ctrl+A.
        assert_eq!(of(81, MOD_SUPER), (65, Some(Named::Char('a'))));
        assert_eq!(of(87, MOD_SUPER), (90, Some(Named::Char('z'))));
        assert_eq!(of(81, MOD_CONTROL), (65, Some(Named::Char('a'))));
        assert_eq!(of(87, MOD_SUPER | MOD_SHIFT), (90, Some(Named::Char('z'))));
        assert_eq!(of(81, MOD_SHIFT), (65, Some(Named::Char('A'))));
        // The M where a US keyboard has its semicolon, the comma where it has its M; the digits' row by its place.
        assert_eq!(of(59, 0), (77, Some(Named::Char('m'))));
        assert_eq!(of(77, 0), (188, Some(Named::Char(','))));
        assert_eq!((of(49, 0), of(49, MOD_SHIFT)), ((49, Some(Named::Char('&'))), (49, Some(Named::Char('1')))));
        // A dead key, and one with Option.
        assert_eq!((of(91, 0).1, of(78, MOD_ALT).1), (Some(Named::Dead), Some(Named::Dead)));
        assert_eq!(named_on(&belgian, keys::ENTER, 0), None);
    }

    #[test]
    fn a_shortcut_and_its_place_are_each_others() {
        // A, Z, M, the comma, C; then - and = (the zoom), which a Belgian keyboard has at the US = and /; 0 by its place.
        let pairs = [(81, 65), (87, 90), (59, 77), (77, 44), (67, 67), (61, 45), (47, 61), (48, 48)];
        for (place, named) in pairs {
            assert_eq!(named_key(&belgian, place, COMMAND).unwrap_or(place), named, "the key at {place}");
            assert_eq!(place_on(&belgian, named, MOD_SUPER), place, "the place of {named}");
        }
        assert_eq!(place_on(&belgian, keys::ENTER, MOD_SUPER), keys::ENTER);
    }

    #[test]
    fn a_layout_without_latin_letters_keeps_the_places() {
        // (As macOS's Russian one: Latin letters with Command held.)
        let russian = |code: u16, state: u32| match (code, state) {
            (0x00, COMMAND) => Some(Named::Char('a')),
            (0x00, _) => Some(Named::Char('ф')),
            _ => None,
        };
        assert_eq!(named_on(&russian, 65, 0), Some((65, Some(Named::Char('ф')))));
        assert_eq!(named_on(&russian, 65, MOD_SUPER), Some((65, Some(Named::Char('a')))));
        assert_eq!((named_key(&russian, 65, 0), place_on(&russian, 65, MOD_CONTROL)), (None, 65));
    }

    /// macOS ends a process that asks for its input sources off the main thread.
    #[test]
    fn off_the_main_thread_nothing_is_asked() {
        std::thread::spawn(|| assert_eq!((named(65, 0), shortcut_key(65, MOD_SUPER), place(65, MOD_SUPER)), (None, 65, 65))).join().unwrap();
    }
}
