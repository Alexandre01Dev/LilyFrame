//! Character references (HTML §13.2.5.72 to .80): every name of the standard's table, the longest that matches, the
//! legacy names without their semicolon (`&copy 2020`), decimal and hex numbers, their semicolon optional.

use crate::entities::ENTITIES;

/// The longest name without its semicolon, and the longest name the table has with none: what there is to look up in a
/// run of letters and digits.
const LONGEST: usize = crate::entities::LONGEST;
const LONGEST_BARE: usize = {
    let (mut longest, mut i) = (0, 0);
    while i < ENTITIES.len() {
        let name = ENTITIES[i].0.as_bytes();
        if name[name.len() - 1] != b';' && name.len() > longest {
            longest = name.len();
        }
        i += 1;
    }
    longest
};

/// What an ampersand begins.
pub(crate) enum Reference {
    /// Nothing: it is itself.
    Ampersand,
    /// A name's characters, and where the reference ends.
    Named(&'static str, usize),
    /// A number's character, and where the reference ends.
    Numeric(char, usize),
    /// It cannot be told before more of the input is there.
    More,
}

fn named(name: &str) -> Option<&'static str> {
    ENTITIES.binary_search_by(|(k, _)| k.as_bytes().cmp(name.as_bytes())).ok().map(|at| ENTITIES[at].1)
}

/// The reference at `at` (an ampersand's place). `attribute`: in an attribute's value, where a legacy name that a
/// letter, a digit or `=` follows stays as it is (`?a=1&copy=2`). `last`: the input ends where `text` does.
#[inline]
pub(crate) fn read(text: &str, at: usize, attribute: bool, last: bool) -> Reference {
    let b = text.as_bytes();
    // (Most of a page's.)
    if b[at..].starts_with(b"&amp;") {
        return Reference::Named("&", at + 5);
    }
    match b.get(at + 1) {
        Some(b'#') => numeric(b, at, last),
        Some(c) if c.is_ascii_alphanumeric() => by_name(text, at, attribute, last),
        None if !last => Reference::More,
        _ => Reference::Ampersand,
    }
}

fn by_name(text: &str, at: usize, attribute: bool, last: bool) -> Reference {
    let b = text.as_bytes();
    let start = at + 1;
    let run = b[start..].iter().take(LONGEST).take_while(|c| c.is_ascii_alphanumeric()).count();
    let end = start + run;
    if end == b.len() && !last && run < LONGEST {
        return Reference::More;
    }
    if b.get(end) == Some(&b';')
        && let Some(value) = named(&text[start..=end])
    {
        return Reference::Named(value, end + 1);
    }
    for length in (1..=run.min(LONGEST_BARE)).rev() {
        let after = start + length;
        if let Some(value) = named(&text[start..after]) {
            let kept = attribute && b.get(after).is_some_and(|c| *c == b'=' || c.is_ascii_alphanumeric());
            return if kept { Reference::Ampersand } else { Reference::Named(value, after) };
        }
    }
    Reference::Ampersand
}

fn numeric(b: &[u8], at: usize, last: bool) -> Reference {
    let hex = matches!(b.get(at + 2), Some(b'x' | b'X'));
    let start = at + 2 + usize::from(hex);
    let radix = if hex { 16 } else { 10 };
    let mut value = 0u32;
    let mut end = start;
    while let Some(digit) = b.get(end).and_then(|&c| (c as char).to_digit(radix)) {
        value = (value * radix + digit).min(0x11_0000);
        end += 1;
    }
    if end >= b.len() && !last {
        return Reference::More;
    }
    if end == start {
        return Reference::Ampersand;
    }
    end += usize::from(b.get(end) == Some(&b';'));
    Reference::Numeric(character(value), end)
}

/// A numeric reference cut by the end of a chunk, from `at` on in `input`, its digits made as few as say the same number: a
/// script that writes a page a character at a time, a reference of a million zeros in it, has them read once each and not a
/// million times.
pub(crate) fn shorten(input: &mut String, at: usize) {
    let b = input.as_bytes().get(at..).unwrap_or(&[]);
    if b.len() < 32 || !b.starts_with(b"&#") {
        return;
    }
    let hex = matches!(b[2], b'x' | b'X');
    let radix = if hex { 16 } else { 10 };
    let digits = &b[2 + usize::from(hex)..];
    if !digits.iter().all(|&c| (c as char).is_digit(radix)) {
        return;
    }
    let value = digits.iter().fold(0u32, |v, &c| (v * radix + (c as char).to_digit(radix).unwrap_or(0)).min(0x11_0000));
    let short = if hex { format!("&#x{value:x}") } else { format!("&#{value}") };
    input.truncate(at);
    input.push_str(&short);
}

// Windows-1252's characters where a number names 0x80-0x9F (the standard's table; 0 where it keeps the number).
const WINDOWS_1252: [u32; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019,
    0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

/// The character a numeric reference's number stands for: a C1 control as Windows-1252 reads it, U+FFFD for 0, a
/// surrogate or past Unicode.
fn character(value: u32) -> char {
    let code = match value {
        0x80..=0x9F if WINDOWS_1252[value as usize - 0x80] != 0 => WINDOWS_1252[value as usize - 0x80],
        0 => 0xFFFD,
        _ => value,
    };
    char::from_u32(code).unwrap_or('\u{FFFD}')
}

/// A text with its references read (an XML page's, whose names the compiler takes from the same table). `attribute`: as
/// an attribute's value.
pub fn decode(text: &str, attribute: bool) -> String {
    let Some(first) = text.find('&') else { return text.to_string() };
    let mut out = String::with_capacity(text.len());
    let (mut run, mut at) = (0, first);
    loop {
        let after = match read(text, at, attribute, true) {
            Reference::Named(value, end) => {
                out.push_str(&text[run..at]);
                out.push_str(value);
                run = end;
                end
            }
            Reference::Numeric(value, end) => {
                out.push_str(&text[run..at]);
                out.push(value);
                run = end;
                end
            }
            Reference::Ampersand | Reference::More => at + 1,
        };
        match text[after..].find('&') {
            Some(next) => at = after + next,
            None => break,
        }
    }
    out.push_str(&text[run..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_and_has_every_name() {
        assert!(ENTITIES.windows(2).all(|w| w[0].0.as_bytes() < w[1].0.as_bytes()));
        assert_eq!(ENTITIES.len(), 2231);
        assert_eq!(ENTITIES.iter().map(|e| e.0.len()).max(), Some(LONGEST));
        assert!(ENTITIES.iter().all(|e| e.0.strip_suffix(';').unwrap_or(e.0).bytes().all(|c| c.is_ascii_alphanumeric())));
        for (name, value) in ENTITIES {
            assert_eq!(decode(&format!("&{name} "), false), format!("{value} "), "{name}");
        }
    }

    #[test]
    fn a_long_reference_cut_by_a_chunk_keeps_its_number() {
        for (tail, short) in [
            (format!("&#{}65", "0".repeat(100)), "&#65".to_string()),
            (format!("&#x{}41", "0".repeat(100)), "&#x41".to_string()),
            (format!("&#{}", "9".repeat(100)), "&#1114112".to_string()),
            (format!("&#{}", "0".repeat(100)), "&#0".to_string()),
            ("&#0065".to_string(), "&#0065".to_string()),
        ] {
            let mut t = tail.clone();
            shorten(&mut t, 0);
            assert_eq!(t, short);
            assert_eq!(decode(&format!("{tail};"), false), decode(&format!("{t};"), false));
        }
    }
}
