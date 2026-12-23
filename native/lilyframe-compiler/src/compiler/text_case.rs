//! `text-transform`'s case mappings (CSS Text 3 §2.1.1): Unicode's full ones (`\u{DF}` is `SS` in upper case), with those of
//! the text's language, as Chromium 152 maps them (ICU's).
use crate::unicode_classes::{is_combining_mark, is_letter_or_digit};

/// The primary subtag of a language, in lower case.
fn language(lang: Option<&str>) -> String {
    lang.unwrap_or("").split(['-', '_']).next().unwrap_or("").to_ascii_lowercase()
}

/// A text in upper case.
pub fn upper(text: &str, lang: Option<&str>) -> String {
    let language = language(lang);
    let turkic = matches!(language.as_str(), "tr" | "az");
    if text.is_ascii() && !turkic {
        return text.to_ascii_uppercase();
    }
    match language.as_str() {
        "el" => greek_upper(text),
        "lt" => {
            // A dot written over a letter that has one already goes with it.
            let mut out = String::with_capacity(text.len());
            let mut dotted = false;
            for c in text.chars() {
                if !(c == '\u{307}' && dotted) {
                    push_upper(&mut out, c);
                }
                dotted = matches!(c, 'i' | 'j' | '\u{12F}') || dotted && c != '\u{307}' && is_combining_mark(c) && !above(c);
            }
            out
        }
        _ => {
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                if turkic && c == 'i' {
                    out.push('\u{130}');
                } else {
                    push_upper(&mut out, c);
                }
            }
            out
        }
    }
}

/// A character's full upper case; the Georgian letters of everyday text stay as they are, as Chromium leaves them.
fn push_upper(out: &mut String, c: char) {
    if matches!(c, '\u{10D0}'..='\u{10FF}') {
        out.push(c);
    } else {
        out.extend(c.to_uppercase());
    }
}

/// A text in lower case.
pub fn lower(text: &str, lang: Option<&str>) -> String {
    let language = language(lang);
    match language.as_str() {
        "tr" | "az" => {
            let chars: Vec<char> = text.chars().collect();
            let mut plain = String::with_capacity(text.len());
            // The place of a dot that went with the capital before it.
            let mut taken = None;
            for (at, &c) in chars.iter().enumerate() {
                match c {
                    '\u{130}' => plain.push('i'),
                    'I' => {
                        let dot = chars[at + 1..].iter().position(|&c| c == '\u{307}' || !is_combining_mark(c) || above(c));
                        let dot = dot.map(|n| at + 1 + n).filter(|&n| chars[n] == '\u{307}');
                        taken = dot.or(taken);
                        plain.push(if dot.is_some() { 'i' } else { '\u{131}' });
                    }
                    _ if taken == Some(at) => {}
                    _ => plain.push(c),
                }
            }
            plain.to_lowercase()
        }
        "lt" => {
            // A capital keeps its dot under an accent.
            let mut out = String::with_capacity(text.len());
            let mut chars = text.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    'I' | 'J' | '\u{12E}' => {
                        out.extend(c.to_lowercase());
                        if chars.peek().is_some_and(|&next| above(next)) {
                            out.push('\u{307}');
                        }
                    }
                    '\u{CC}' => out.push_str("i\u{307}\u{300}"),
                    '\u{CD}' => out.push_str("i\u{307}\u{301}"),
                    '\u{128}' => out.push_str("i\u{307}\u{303}"),
                    _ => out.push(c),
                }
            }
            out.to_lowercase()
        }
        _ => text.to_lowercase(),
    }
}

/// The combining marks set over their letter (the common ones: Unicode's combining class 230).
fn above(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{314}' | '\u{33D}'..='\u{344}' | '\u{346}' | '\u{34A}'..='\u{34C}')
}

/// A text with the first letter of each of its words in title case, `before` being the character before it on its line: the
/// words are Unicode's (UAX #29), but a full stop and a colon part them, as Chromium has them: `Sign-In`, `Don't`, `2nd`,
/// `X/Y`, `A.B`, `A_b`.
pub fn capitalized(text: &str, before: Option<char>) -> String {
    let word = |c: char| is_letter_or_digit(c) || c == '_' || is_combining_mark(c) || c.is_alphanumeric();
    // (An apostrophe or a middle dot is in a word when letters are on both sides.)
    let inner = |c: char| matches!(c, '\'' | '\u{B7}' | '\u{2019}' | '\u{2018}' | '\u{2027}' | '\u{5F4}');
    let mut out = String::with_capacity(text.len());
    let (mut second, mut last) = (None, before);
    for c in text.chars() {
        let within = last.is_some_and(|l| word(l) || inner(l) && second.is_some_and(word));
        if within || !word(c) {
            out.push(c);
        } else {
            out.push(title(c));
        }
        // (A format character, a soft hyphen or a joiner, is part of what is before it.)
        if !matches!(c, '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{2060}') {
            (second, last) = (last, Some(c));
        }
    }
    out
}

/// A character in title case: one character always (Unicode's simple mapping); past U+FFFF as it is, as Chromium has it.
fn title(c: char) -> char {
    match c {
        '\u{1C4}'..='\u{1C6}' => '\u{1C5}',
        '\u{1C7}'..='\u{1C9}' => '\u{1C8}',
        '\u{1CA}'..='\u{1CC}' => '\u{1CB}',
        '\u{1F1}'..='\u{1F3}' => '\u{1F2}',
        '\u{10D0}'..='\u{10FF}' | '\u{10000}'.. => c,
        // (Those with an iota under them have one letter in title case, two in upper case.)
        '\u{1F80}'..='\u{1F87}' | '\u{1F90}'..='\u{1F97}' | '\u{1FA0}'..='\u{1FA7}' => char::from_u32(c as u32 + 8).unwrap_or(c),
        '\u{1FB3}' | '\u{1FC3}' | '\u{1FF3}' => char::from_u32(c as u32 + 9).unwrap_or(c),
        _ => {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(one), None) => one,
                _ => c,
            }
        }
    }
}

const ACCENT: u8 = 1;
const DIALYTIKA: u8 = 2;
const IOTA: u8 = 4;

/// Greek in upper case (ICU's `GreekUpper`): without its accents, but the dialytika, also where an accent parted two vowels
/// (`\u{3AC}\u{3B9}` is `\u{391}\u{3AA}`); a lone eta keeps its accent (`\u{3AE}`, or).
fn greek_upper(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let (mut after_cased, mut after_accent) = (false, false);
    while at < chars.len() {
        let c = chars[at];
        let known = GREEK.binary_search_by_key(&(c as u32), |&(letter, ..)| letter).ok().map(|n| GREEK[n]);
        let letter = match known {
            Some((_, upper, flags)) => char::from_u32(upper).map(|upper| (upper, flags)),
            None if matches!(c, '\u{370}'..='\u{3FF}' | '\u{1F00}'..='\u{1FFF}') && c.is_alphabetic() => c.to_uppercase().next().map(|upper| (upper, 0)),
            None => None,
        };
        let Some((mut upper, mut flags)) = letter else {
            out.extend(c.to_uppercase());
            after_cased = c.is_lowercase() || c.is_uppercase() || after_cased && is_combining_mark(c);
            after_accent = false;
            at += 1;
            continue;
        };
        let vowel = matches!(upper, '\u{391}' | '\u{395}' | '\u{397}' | '\u{399}' | '\u{39F}' | '\u{3A5}' | '\u{3A9}');
        if after_accent && matches!(upper, '\u{399}' | '\u{3A5}') {
            flags |= DIALYTIKA;
        }
        let mut next = at + 1;
        let mut iotas = usize::from(flags & IOTA != 0);
        while let Some(&mark) = chars.get(next) {
            match mark {
                '\u{300}' | '\u{301}' | '\u{342}' => flags |= ACCENT,
                '\u{308}' => flags |= DIALYTIKA,
                '\u{344}' => flags |= ACCENT | DIALYTIKA,
                '\u{345}' => iotas += 1,
                '\u{304}' | '\u{306}' | '\u{313}' | '\u{314}' | '\u{343}' => {}
                _ => break,
            }
            next += 1;
        }
        let mut accent = false;
        let alone = !after_cased && !chars.get(next).is_some_and(|c| c.is_lowercase() || c.is_uppercase());
        after_accent = vowel && flags & (ACCENT | DIALYTIKA) == ACCENT;
        if upper == '\u{397}' && flags & ACCENT != 0 && iotas == 0 && alone {
            // (Written as it was: one character, or an accent after it.)
            if next == at + 1 { upper = '\u{389}' } else { accent = true }
        } else if flags & DIALYTIKA != 0 {
            match upper {
                '\u{399}' => (upper, flags) = ('\u{3AA}', flags & !DIALYTIKA),
                '\u{3A5}' => (upper, flags) = ('\u{3AB}', flags & !DIALYTIKA),
                _ => {}
            }
        }
        out.push(upper);
        if flags & DIALYTIKA != 0 {
            out.push('\u{308}');
        }
        if accent {
            out.push('\u{301}');
        }
        out.extend(std::iter::repeat_n('\u{399}', iotas));
        after_cased = true;
        at = next;
    }
    out
}

/// The Greek letters whose upper case without marks is not their own: the letter, that upper case, and what it has over it or
/// under it (`ACCENT`, `DIALYTIKA`, `IOTA`), from Unicode 16's decompositions.
const GREEK: &[(u32, u32, u8)] = &[
    (0x374, 0x2B9, 0), (0x386, 0x391, 1), (0x388, 0x395, 1), (0x389, 0x397, 1), (0x38A, 0x399, 1), (0x38C, 0x39F, 1),
    (0x38E, 0x3A5, 1), (0x38F, 0x3A9, 1), (0x390, 0x399, 3), (0x3AA, 0x399, 2), (0x3AB, 0x3A5, 2), (0x3AC, 0x391, 1),
    (0x3AD, 0x395, 1), (0x3AE, 0x397, 1), (0x3AF, 0x399, 1), (0x3B0, 0x3A5, 3), (0x3CA, 0x399, 2), (0x3CB, 0x3A5, 2),
    (0x3CC, 0x39F, 1), (0x3CD, 0x3A5, 1), (0x3CE, 0x3A9, 1), (0x3D3, 0x3D2, 1), (0x3D4, 0x3D2, 2), (0x1F00, 0x391, 0),
    (0x1F01, 0x391, 0), (0x1F02, 0x391, 1), (0x1F03, 0x391, 1), (0x1F04, 0x391, 1), (0x1F05, 0x391, 1), (0x1F06, 0x391, 1),
    (0x1F07, 0x391, 1), (0x1F08, 0x391, 0), (0x1F09, 0x391, 0), (0x1F0A, 0x391, 1), (0x1F0B, 0x391, 1), (0x1F0C, 0x391, 1),
    (0x1F0D, 0x391, 1), (0x1F0E, 0x391, 1), (0x1F0F, 0x391, 1), (0x1F10, 0x395, 0), (0x1F11, 0x395, 0), (0x1F12, 0x395, 1),
    (0x1F13, 0x395, 1), (0x1F14, 0x395, 1), (0x1F15, 0x395, 1), (0x1F18, 0x395, 0), (0x1F19, 0x395, 0), (0x1F1A, 0x395, 1),
    (0x1F1B, 0x395, 1), (0x1F1C, 0x395, 1), (0x1F1D, 0x395, 1), (0x1F20, 0x397, 0), (0x1F21, 0x397, 0), (0x1F22, 0x397, 1),
    (0x1F23, 0x397, 1), (0x1F24, 0x397, 1), (0x1F25, 0x397, 1), (0x1F26, 0x397, 1), (0x1F27, 0x397, 1), (0x1F28, 0x397, 0),
    (0x1F29, 0x397, 0), (0x1F2A, 0x397, 1), (0x1F2B, 0x397, 1), (0x1F2C, 0x397, 1), (0x1F2D, 0x397, 1), (0x1F2E, 0x397, 1),
    (0x1F2F, 0x397, 1), (0x1F30, 0x399, 0), (0x1F31, 0x399, 0), (0x1F32, 0x399, 1), (0x1F33, 0x399, 1), (0x1F34, 0x399, 1),
    (0x1F35, 0x399, 1), (0x1F36, 0x399, 1), (0x1F37, 0x399, 1), (0x1F38, 0x399, 0), (0x1F39, 0x399, 0), (0x1F3A, 0x399, 1),
    (0x1F3B, 0x399, 1), (0x1F3C, 0x399, 1), (0x1F3D, 0x399, 1), (0x1F3E, 0x399, 1), (0x1F3F, 0x399, 1), (0x1F40, 0x39F, 0),
    (0x1F41, 0x39F, 0), (0x1F42, 0x39F, 1), (0x1F43, 0x39F, 1), (0x1F44, 0x39F, 1), (0x1F45, 0x39F, 1), (0x1F48, 0x39F, 0),
    (0x1F49, 0x39F, 0), (0x1F4A, 0x39F, 1), (0x1F4B, 0x39F, 1), (0x1F4C, 0x39F, 1), (0x1F4D, 0x39F, 1), (0x1F50, 0x3A5, 0),
    (0x1F51, 0x3A5, 0), (0x1F52, 0x3A5, 1), (0x1F53, 0x3A5, 1), (0x1F54, 0x3A5, 1), (0x1F55, 0x3A5, 1), (0x1F56, 0x3A5, 1),
    (0x1F57, 0x3A5, 1), (0x1F59, 0x3A5, 0), (0x1F5B, 0x3A5, 1), (0x1F5D, 0x3A5, 1), (0x1F5F, 0x3A5, 1), (0x1F60, 0x3A9, 0),
    (0x1F61, 0x3A9, 0), (0x1F62, 0x3A9, 1), (0x1F63, 0x3A9, 1), (0x1F64, 0x3A9, 1), (0x1F65, 0x3A9, 1), (0x1F66, 0x3A9, 1),
    (0x1F67, 0x3A9, 1), (0x1F68, 0x3A9, 0), (0x1F69, 0x3A9, 0), (0x1F6A, 0x3A9, 1), (0x1F6B, 0x3A9, 1), (0x1F6C, 0x3A9, 1),
    (0x1F6D, 0x3A9, 1), (0x1F6E, 0x3A9, 1), (0x1F6F, 0x3A9, 1), (0x1F70, 0x391, 1), (0x1F71, 0x391, 1), (0x1F72, 0x395, 1),
    (0x1F73, 0x395, 1), (0x1F74, 0x397, 1), (0x1F75, 0x397, 1), (0x1F76, 0x399, 1), (0x1F77, 0x399, 1), (0x1F78, 0x39F, 1),
    (0x1F79, 0x39F, 1), (0x1F7A, 0x3A5, 1), (0x1F7B, 0x3A5, 1), (0x1F7C, 0x3A9, 1), (0x1F7D, 0x3A9, 1), (0x1F80, 0x391, 4),
    (0x1F81, 0x391, 4), (0x1F82, 0x391, 5), (0x1F83, 0x391, 5), (0x1F84, 0x391, 5), (0x1F85, 0x391, 5), (0x1F86, 0x391, 5),
    (0x1F87, 0x391, 5), (0x1F88, 0x391, 4), (0x1F89, 0x391, 4), (0x1F8A, 0x391, 5), (0x1F8B, 0x391, 5), (0x1F8C, 0x391, 5),
    (0x1F8D, 0x391, 5), (0x1F8E, 0x391, 5), (0x1F8F, 0x391, 5), (0x1F90, 0x397, 4), (0x1F91, 0x397, 4), (0x1F92, 0x397, 5),
    (0x1F93, 0x397, 5), (0x1F94, 0x397, 5), (0x1F95, 0x397, 5), (0x1F96, 0x397, 5), (0x1F97, 0x397, 5), (0x1F98, 0x397, 4),
    (0x1F99, 0x397, 4), (0x1F9A, 0x397, 5), (0x1F9B, 0x397, 5), (0x1F9C, 0x397, 5), (0x1F9D, 0x397, 5), (0x1F9E, 0x397, 5),
    (0x1F9F, 0x397, 5), (0x1FA0, 0x3A9, 4), (0x1FA1, 0x3A9, 4), (0x1FA2, 0x3A9, 5), (0x1FA3, 0x3A9, 5), (0x1FA4, 0x3A9, 5),
    (0x1FA5, 0x3A9, 5), (0x1FA6, 0x3A9, 5), (0x1FA7, 0x3A9, 5), (0x1FA8, 0x3A9, 4), (0x1FA9, 0x3A9, 4), (0x1FAA, 0x3A9, 5),
    (0x1FAB, 0x3A9, 5), (0x1FAC, 0x3A9, 5), (0x1FAD, 0x3A9, 5), (0x1FAE, 0x3A9, 5), (0x1FAF, 0x3A9, 5), (0x1FB0, 0x391, 0),
    (0x1FB1, 0x391, 0), (0x1FB2, 0x391, 5), (0x1FB3, 0x391, 4), (0x1FB4, 0x391, 5), (0x1FB6, 0x391, 1), (0x1FB7, 0x391, 5),
    (0x1FB8, 0x391, 0), (0x1FB9, 0x391, 0), (0x1FBA, 0x391, 1), (0x1FBB, 0x391, 1), (0x1FBC, 0x391, 4), (0x1FC2, 0x397, 5),
    (0x1FC3, 0x397, 4), (0x1FC4, 0x397, 5), (0x1FC6, 0x397, 1), (0x1FC7, 0x397, 5), (0x1FC8, 0x395, 1), (0x1FC9, 0x395, 1),
    (0x1FCA, 0x397, 1), (0x1FCB, 0x397, 1), (0x1FCC, 0x397, 4), (0x1FD0, 0x399, 0), (0x1FD1, 0x399, 0), (0x1FD2, 0x399, 3),
    (0x1FD3, 0x399, 3), (0x1FD6, 0x399, 1), (0x1FD7, 0x399, 3), (0x1FD8, 0x399, 0), (0x1FD9, 0x399, 0), (0x1FDA, 0x399, 1),
    (0x1FDB, 0x399, 1), (0x1FE0, 0x3A5, 0), (0x1FE1, 0x3A5, 0), (0x1FE2, 0x3A5, 3), (0x1FE3, 0x3A5, 3), (0x1FE4, 0x3A1, 0),
    (0x1FE5, 0x3A1, 0), (0x1FE6, 0x3A5, 1), (0x1FE7, 0x3A5, 3), (0x1FE8, 0x3A5, 0), (0x1FE9, 0x3A5, 0), (0x1FEA, 0x3A5, 1),
    (0x1FEB, 0x3A5, 1), (0x1FEC, 0x3A1, 0), (0x1FF2, 0x3A9, 5), (0x1FF3, 0x3A9, 4), (0x1FF4, 0x3A9, 5), (0x1FF6, 0x3A9, 1),
    (0x1FF7, 0x3A9, 5), (0x1FF8, 0x39F, 1), (0x1FF9, 0x39F, 1), (0x1FFA, 0x3A9, 1), (0x1FFB, 0x3A9, 1), (0x1FFC, 0x3A9, 4),
    (0x2126, 0x3A9, 0),
];

#[cfg(test)]
mod tests {
    use super::{capitalized, lower, upper};

    /// As Chromium 152's `innerText` gives them.
    #[test]
    fn a_letter_may_become_two() {
        assert_eq!(upper("stra\u{DF}e \u{FB01}n \u{587}", None), "STRASSE FIN \u{535}\u{552}");
        assert_eq!(upper("\u{1FB3} \u{1C6} \u{1E96} \u{10DA}\u{10D0}", None), "\u{391}\u{399} \u{1C4} H\u{331} \u{10DA}\u{10D0}");
        assert_eq!(lower("\u{391}\u{3A3} \u{391}\u{3A3}\u{391} \u{130}", None), "\u{3B1}\u{3C2} \u{3B1}\u{3C3}\u{3B1} i\u{307}");
    }

    #[test]
    fn a_language_has_its_own_letters() {
        assert_eq!((upper("i\u{131}", Some("tr")), upper("i", Some("AZ-Latn")), upper("i", Some("en"))), ("\u{130}I".into(), "\u{130}".into(), "I".into()));
        assert_eq!(lower("I\u{307} I\u{323}\u{307} I\u{130}i I\u{301}", Some("tr")), "i i\u{323} \u{131}ii \u{131}\u{301}");
        assert_eq!(upper("i\u{307}\u{301} j\u{307} \u{12F}\u{307} i\u{307}x a\u{307}", Some("lt")), "I\u{301} J \u{12E} IX A\u{307}");
        assert_eq!(lower("I\u{301} J\u{300} \u{CC} IA \u{12E}a", Some("lt")), "i\u{307}\u{301} j\u{307}\u{300} i\u{307}\u{300} ia \u{12F}a");
    }

    #[test]
    fn greek_capitals_have_no_accents() {
        let greek = |text: &str| upper(text, Some("el"));
        assert_eq!(greek("\u{3CC}\u{3BC}\u{3B7}\u{3C1}\u{3BF}\u{3C2}"), "\u{39F}\u{39C}\u{397}\u{3A1}\u{39F}\u{3A3}");
        // A lone eta, and one in a word.
        assert_eq!(greek("\u{3AE} \u{3AE}\u{3C3}"), "\u{389} \u{397}\u{3A3}");
        assert_eq!(greek("\u{3B7}\u{301} \u{3B7}\u{301}\u{3B1}"), "\u{397}\u{301} \u{397}\u{391}");
        assert_eq!(greek("\u{3AC}\u{3B9} \u{3B1}\u{3CA} \u{3B0} \u{390} \u{1FB4} \u{1F04}"), "\u{391}\u{3AA} \u{391}\u{3AA} \u{3AB} \u{3AA} \u{391}\u{399} \u{391}");
        assert_eq!(upper("\u{3AC}", Some("gr")), "\u{386}");
    }

    #[test]
    fn each_word_starts_with_a_capital() {
        let from_nothing = |text: &str| capitalized(text, None);
        assert_eq!(from_nothing("(abc) \"abc\" a.b a-b a'b 1a _a a\u{B7}b x/y a:b a_b @b #c a&b"), "(Abc) \"Abc\" A.B A-B A'b 1a _a A\u{B7}b X/Y A:B A_b @B #C A&B");
        assert_eq!(from_nothing("\u{1C6}a \u{DF} \u{FB01} \u{10DA}\u{10D0} \u{24D0}\u{24D0} \u{E9} \u{10428}"), "\u{1C5}a \u{DF} \u{FB01} \u{10DA}\u{10D0} \u{24B6}\u{24D0} \u{C9} \u{10428}");
        // The word may have begun in the text before.
        assert_eq!([capitalized("ello", Some('h')), capitalized("ello", Some(' ')), capitalized("ello", Some('-'))], ["ello", "Ello", "Ello"]);
    }
}
