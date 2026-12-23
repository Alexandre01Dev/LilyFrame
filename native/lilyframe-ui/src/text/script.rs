//! The scripts of letters, as far as one tells two apart: Chromium shapes a text by runs of one script (Blink's
//! `RunSegmenter`), and nothing kerns from one run to the next.

/// Where each script's letters are, in order (Unicode's Scripts.txt, by blocks): the first and the last character, and a
/// number of the script's own. Hiragana and Katakana are one script, as for a font's features (OpenType `kana`).
const SCRIPTS: &[(u32, u32, u8)] = &[
    (0xAA, 0xAA, LATIN),
    (0xBA, 0xBA, LATIN),
    (0xC0, 0x2AF, LATIN),
    (0x370, 0x3E1, GREEK),
    (0x3E2, 0x3EF, 7),
    (0x3F0, 0x3FF, GREEK),
    (0x400, 0x52F, CYRILLIC),
    (0x531, 0x58F, 8),
    (0x590, 0x5FF, HEBREW),
    (0x600, 0x6FF, ARABIC),
    (0x700, 0x74F, 9),
    (0x750, 0x77F, ARABIC),
    (0x780, 0x7BF, 10),
    (0x7C0, 0x7FF, 11),
    (0x800, 0x83F, 12),
    (0x840, 0x85F, 13),
    (0x860, 0x86F, 9),
    (0x870, 0x8FF, ARABIC),
    (0x900, 0x97F, 14),
    (0x980, 0x9FF, 15),
    (0xA00, 0xA7F, 16),
    (0xA80, 0xAFF, 17),
    (0xB00, 0xB7F, 18),
    (0xB80, 0xBFF, 19),
    (0xC00, 0xC7F, 20),
    (0xC80, 0xCFF, 21),
    (0xD00, 0xD7F, 22),
    (0xD80, 0xDFF, 23),
    (0xE00, 0xE7F, 24),
    (0xE80, 0xEFF, 25),
    (0xF00, 0xFFF, 26),
    (0x1000, 0x109F, 27),
    (0x10A0, 0x10FF, GEORGIAN),
    (0x1100, 0x11FF, HANGUL),
    (0x1200, 0x139F, ETHIOPIC),
    (0x13A0, 0x13FF, CHEROKEE),
    (0x1400, 0x167F, CANADIAN),
    (0x1680, 0x169F, 33),
    (0x16A0, 0x16FF, 34),
    (0x1700, 0x171F, 35),
    (0x1720, 0x173F, 36),
    (0x1740, 0x175F, 37),
    (0x1760, 0x177F, 38),
    (0x1780, 0x17FF, 39),
    (0x1800, 0x18AF, 40),
    (0x18B0, 0x18FF, CANADIAN),
    (0x1900, 0x194F, 41),
    (0x1950, 0x197F, 42),
    (0x1980, 0x19DF, 43),
    (0x1A00, 0x1A1F, 44),
    (0x1A20, 0x1AAF, 45),
    (0x1B00, 0x1B7F, 46),
    (0x1B80, 0x1BBF, 47),
    (0x1BC0, 0x1BFF, 48),
    (0x1C00, 0x1C4F, 49),
    (0x1C50, 0x1C7F, 50),
    (0x1C80, 0x1C8F, CYRILLIC),
    (0x1C90, 0x1CBF, GEORGIAN),
    (0x1CC0, 0x1CCF, 47),
    (0x1D00, 0x1D25, LATIN),
    (0x1D26, 0x1D2A, GREEK),
    (0x1D2B, 0x1D2B, CYRILLIC),
    (0x1D2C, 0x1D5C, LATIN),
    (0x1D62, 0x1D65, LATIN),
    (0x1D6B, 0x1D77, LATIN),
    (0x1D79, 0x1DBE, LATIN),
    (0x1E00, 0x1EFF, LATIN),
    (0x1F00, 0x1FFF, GREEK),
    (0x2C00, 0x2C5F, 51),
    (0x2C60, 0x2C7F, LATIN),
    (0x2C80, 0x2CFF, 7),
    (0x2D00, 0x2D2F, GEORGIAN),
    (0x2D30, 0x2D7F, 52),
    (0x2D80, 0x2DDF, ETHIOPIC),
    (0x2DE0, 0x2DFF, CYRILLIC),
    (0x3005, 0x3007, HAN),
    (0x3021, 0x3029, HAN),
    (0x3038, 0x303B, HAN),
    (0x3041, 0x3096, KANA),
    (0x309D, 0x309F, KANA),
    (0x30A1, 0x30FA, KANA),
    (0x30FD, 0x30FF, KANA),
    (0x3100, 0x312F, BOPOMOFO),
    (0x3130, 0x318F, HANGUL),
    (0x31A0, 0x31BF, BOPOMOFO),
    (0x31F0, 0x31FF, KANA),
    (0x3400, 0x9FFF, HAN),
    (0xA000, 0xA4CF, 53),
    (0xA4D0, 0xA4FF, 54),
    (0xA500, 0xA63F, 55),
    (0xA640, 0xA69F, CYRILLIC),
    (0xA6A0, 0xA6FF, 56),
    (0xA722, 0xA787, LATIN),
    (0xA78B, 0xA7FF, LATIN),
    (0xA800, 0xA82F, 57),
    (0xA840, 0xA87F, 58),
    (0xA880, 0xA8DF, 59),
    (0xA8E0, 0xA8FF, 14),
    (0xA900, 0xA92F, 60),
    (0xA930, 0xA95F, 61),
    (0xA960, 0xA97F, HANGUL),
    (0xA980, 0xA9DF, 62),
    (0xA9E0, 0xA9FF, 27),
    (0xAA00, 0xAA5F, 63),
    (0xAA60, 0xAA7F, 27),
    (0xAA80, 0xAADF, 64),
    (0xAAE0, 0xAAFF, 65),
    (0xAB00, 0xAB2F, ETHIOPIC),
    (0xAB30, 0xAB64, LATIN),
    (0xAB65, 0xAB65, GREEK),
    (0xAB66, 0xAB6F, LATIN),
    (0xAB70, 0xABBF, CHEROKEE),
    (0xABC0, 0xABFF, 65),
    (0xAC00, 0xD7FF, HANGUL),
    (0xF900, 0xFAFF, HAN),
    (0xFB00, 0xFB06, LATIN),
    (0xFB13, 0xFB17, 8),
    (0xFB1D, 0xFB4F, HEBREW),
    (0xFB50, 0xFDFF, ARABIC),
    (0xFE70, 0xFEFE, ARABIC),
    (0xFF21, 0xFF3A, LATIN),
    (0xFF41, 0xFF5A, LATIN),
    (0xFF66, 0xFF6F, KANA),
    (0xFF71, 0xFF9D, KANA),
    (0xFFA0, 0xFFDC, HANGUL),
    (0x1B000, 0x1B16F, KANA),
    (0x20000, 0x3FFFF, HAN),
];
const LATIN: u8 = 1;
const GREEK: u8 = 2;
const CYRILLIC: u8 = 3;
const ARABIC: u8 = 4;
const HEBREW: u8 = 5;
const HAN: u8 = 6;
const GEORGIAN: u8 = 28;
const HANGUL: u8 = 29;
const ETHIOPIC: u8 = 30;
const CHEROKEE: u8 = 31;
const CANADIAN: u8 = 32;
const KANA: u8 = 66;
const BOPOMOFO: u8 = 67;

/// The script of a letter. `None` for what goes with the letters around it (spaces, digits, punctuation, symbols, marks,
/// letters of every script such as the prolonged sound mark) and for the scripts past the first plane that are not here.
pub(crate) fn of(c: char) -> Option<u8> {
    if c.is_ascii() {
        return c.is_ascii_alphabetic().then_some(LATIN);
    }
    let code = c as u32;
    let at = SCRIPTS.partition_point(|&(_, last, _)| last < code);
    let &(first, _, script) = SCRIPTS.get(at)?;
    (code >= first && c.is_alphabetic()).then_some(script)
}

/// Whether two characters are letters of two scripts.
pub(crate) fn differ(left: char, right: char) -> bool {
    matches!((of(left), of(right)), (Some(left), Some(right)) if left != right)
}

/// The last letter of `text`, among its last characters.
pub(crate) fn last_letter(text: &str) -> Option<char> {
    text.chars().rev().take(64).find(|&c| of(c).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scripts_are_in_order_and_apart() {
        assert!(SCRIPTS.iter().all(|&(first, last, _)| first <= last));
        assert!(SCRIPTS.windows(2).all(|pair| pair[0].1 < pair[1].0));
    }

    #[test]
    fn letters_of_one_script_are_together_whatever_their_blocks() {
        for (left, right) in [('ա', 'ք'), ('あ', 'ア'), ('ア', 'ｱ'), ('é', 'ẽ'), ('ا', 'ﻻ'), ('漢', '㐀'), ('ཀ', '྾'), ('한', 'ᄒ')] {
            assert!(!differ(left, right), "{left} {right}");
        }
        for (left, right) in [('A', 'А'), ('A', 'Α'), ('漢', 'あ'), ('א', 'ا'), ('a', '한'), ('क', 'ক')] {
            assert!(differ(left, right), "{left} {right}");
        }
        // What is of every script parts nothing.
        for common in [' ', '7', '.', 'ー', '、', '\u{301}', '€'] {
            assert_eq!(of(common), None, "{common}");
        }
    }
}
