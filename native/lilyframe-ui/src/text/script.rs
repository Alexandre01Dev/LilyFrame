//! The scripts of letters, as far as one tells two apart: Chromium shapes a text by runs of one script (Blink's
//! `RunSegmenter`), and nothing kerns from one run to the next.

/// The script of a letter, a number of its own (a block of Unicode where nothing better is known); `None` for what goes
/// with the letters around it: spaces, digits, punctuation, symbols and marks.
pub(crate) fn of(c: char) -> Option<u32> {
    const LATIN: u32 = 1;
    const GREEK: u32 = 2;
    const CYRILLIC: u32 = 3;
    const ARABIC: u32 = 4;
    const HEBREW: u32 = 5;
    const CHINESE: u32 = 6;
    if c.is_ascii() {
        return c.is_ascii_alphabetic().then_some(LATIN);
    }
    if !c.is_alphabetic() {
        return None;
    }
    Some(match c as u32 {
        0xAA | 0xBA | 0xC0..=0x24F | 0x250..=0x2AF | 0x1D00..=0x1D25 | 0x1E00..=0x1EFF | 0x2C60..=0x2C7F | 0xA720..=0xA7FF | 0xFB00..=0xFB06 | 0xFF21..=0xFF5A => LATIN,
        0x370..=0x3FF | 0x1F00..=0x1FFF => GREEK,
        0x400..=0x52F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => CYRILLIC,
        0x590..=0x5FF | 0xFB1D..=0xFB4F => HEBREW,
        0x600..=0x6FF | 0x750..=0x77F | 0x860..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE => ARABIC,
        0x3005..=0x3007 | 0x3400..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF => CHINESE,
        // Letters of no script (the modifier letters, the prolonged sound mark, `µ`, …).
        0xB5 | 0x2B0..=0x2FF | 0x30FC | 0xFF70 | 0x2100..=0x214F | 0x1D400..=0x1D7FF => return None,
        block => 0x100 + (block >> 7),
    })
}

/// Whether two characters are letters of two scripts.
pub(crate) fn differ(left: char, right: char) -> bool {
    matches!((of(left), of(right)), (Some(left), Some(right)) if left != right)
}

/// The last letter of `text`, among its last characters.
pub(crate) fn last_letter(text: &str) -> Option<char> {
    text.chars().rev().take(64).find(|&c| of(c).is_some())
}
