//! The keyboard's layout as macOS answers it, which is on the main thread alone: no test harness (it runs each test on a
//! thread of its own). What holds on every layout is asserted; the layout itself is the machine's.

use lilyframe_host::keys::{self, MOD_CONTROL, MOD_SUPER};
use lilyframe_host::keyboard::{Named, code_of, named, place, shortcut_key};

fn main() {
    // (A key that types nothing is never asked.)
    assert_eq!(named(keys::ENTER, 0), None);
    let mut moved = String::new();
    for key in 65..=90 {
        for mods in [MOD_SUPER, MOD_CONTROL] {
            // The key a letter is on is that letter's shortcut, and the page is told the letter (a layout may lack some).
            let at = place(key, mods);
            if let Some((code, Some(Named::Char(c)))) = named(at, mods)
                && (at != key || c.to_ascii_uppercase() as i32 == key)
            {
                assert_eq!((shortcut_key(at, mods), code, c.to_ascii_uppercase() as i32), (key, key as u32, key));
            }
        }
        // Without a modifier a key is its place's.
        assert_eq!(shortcut_key(key, 0), key);
        if place(key, MOD_SUPER) != key {
            moved.push(key as u8 as char);
        }
    }
    for digit in 48..=57 {
        assert_eq!((place(digit, MOD_SUPER), shortcut_key(digit, MOD_SUPER)), (digit, digit));
    }
    if cfg!(target_os = "macos") {
        println!("Cmd+A is at code {:?}; moved from a US keyboard: {moved:?}", code_of('a'));
    }
    println!("test result: ok");
}
