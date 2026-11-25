//! A JS string's bytes as a Rust `str`. QuickJS (quickjs-ng and Bellard's) writes a string as UTF-8 except for a lone
//! surrogate, an unpaired half of a UTF-16 pair (`'x\uD800y'`, a pair cut at the end, its halves inverted), which it
//! keeps as its own three bytes `ED A0..BF 80..BF` (WTF-8). That is not UTF-8: a `&str` holding it is undefined
//! behaviour (the audit's M4). Each lone surrogate becomes U+FFFD, as the web's conversion to a USVString does
//! (`TextEncoder`, `String.prototype.toWellFormed`); the C side does the same before any string reaches Rust or the host
//! (`lilyjs_to_utf8` in lilyjs.c), and this is the check behind it, for any caller of the DOM's functions.

use std::borrow::Cow;

/// The bytes as UTF-8: borrowed when they already are, else with each lone surrogate's three bytes replaced by U+FFFD,
/// a pair written as two halves (CESU-8, never written by QuickJS) by its character, and any other invalid sequence by
/// U+FFFD as `String::from_utf8_lossy` does.
pub fn to_utf8(bytes: &[u8]) -> Cow<'_, str> {
    let Err(first) = std::str::from_utf8(bytes) else {
        // SAFETY: just checked.
        return Cow::Borrowed(unsafe { std::str::from_utf8_unchecked(bytes) });
    };
    let mut out = String::with_capacity(bytes.len() + 2);
    let mut at = 0;
    let mut error = Some(first);
    while let Some(e) = error {
        let valid = at + e.valid_up_to();
        // SAFETY: from_utf8 said these bytes are UTF-8.
        out.push_str(unsafe { std::str::from_utf8_unchecked(&bytes[at..valid]) });
        at = valid;
        match surrogate_at(bytes, at) {
            Some(unit) => {
                let low = surrogate_at(bytes, at + 3).filter(|low| (0xDC00..=0xDFFF).contains(low));
                match low {
                    Some(low) if (0xD800..=0xDBFF).contains(&unit) => {
                        let c = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                        out.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
                        at += 6;
                    }
                    _ => {
                        out.push('\u{FFFD}');
                        at += 3;
                    }
                }
            }
            None => {
                out.push('\u{FFFD}');
                // An incomplete sequence at the end: nothing after it.
                at = e.error_len().map_or(bytes.len(), |n| at + n);
            }
        }
        error = std::str::from_utf8(&bytes[at..]).err();
        if error.is_none() {
            // SAFETY: just checked.
            out.push_str(unsafe { std::str::from_utf8_unchecked(&bytes[at..]) });
        }
    }
    Cow::Owned(out)
}

/// The UTF-16 code unit of a surrogate written as three bytes (`ED A0..BF 80..BF`) at `at`, if one is.
fn surrogate_at(bytes: &[u8], at: usize) -> Option<u32> {
    match bytes.get(at..at + 3)? {
        &[0xED, b1 @ 0xA0..=0xBF, b2 @ 0x80..=0xBF] => Some(0xD000 | ((b1 as u32 & 0x3F) << 6) | (b2 as u32 & 0x3F)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::to_utf8;
    use std::borrow::Cow;

    /// The three bytes QuickJS writes for a lone surrogate.
    fn half(unit: u32) -> [u8; 3] {
        [0xE0 | (unit >> 12) as u8, 0x80 | ((unit >> 6) & 0x3F) as u8, 0x80 | (unit & 0x3F) as u8]
    }

    fn cat(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn utf8_is_borrowed_as_it_is() {
        for text in ["", "abc", "é", "\u{D7FF}\u{E000}", "😀 \u{10FFFF}"] {
            assert!(matches!(to_utf8(text.as_bytes()), Cow::Borrowed(t) if t == text), "{text}");
        }
    }

    #[test]
    fn each_lone_surrogate_becomes_one_replacement_character() {
        let cases: [(Vec<u8>, &str); 7] = [
            (cat(&[b"x", &half(0xD800), b"y"]), "x\u{FFFD}y"),
            (cat(&[&half(0xDC00)]), "\u{FFFD}"),
            (cat(&[&half(0xDBFF), &half(0xDBFF)]), "\u{FFFD}\u{FFFD}"),
            // Inverted: a low half, then a high one.
            (cat(&[b"a", &half(0xDC00), &half(0xD800), b"b"]), "a\u{FFFD}\u{FFFD}b"),
            // A pair cut at the end.
            (cat(&[b"z", &half(0xD83D)]), "z\u{FFFD}"),
            // A lone half before a real pair.
            (cat(&[&half(0xD800), "😀".as_bytes()]), "\u{FFFD}😀"),
            (cat(&[&half(0xDFFF), "é".as_bytes(), &half(0xDFFF)]), "\u{FFFD}é\u{FFFD}"),
        ];
        for (bytes, expected) in cases {
            assert_eq!(to_utf8(&bytes), expected, "{bytes:02x?}");
        }
    }

    #[test]
    fn a_pair_written_as_two_halves_is_its_character() {
        assert_eq!(to_utf8(&cat(&[b"<", &half(0xD83D), &half(0xDE00), b">"])), "<😀>");
    }

    #[test]
    fn other_invalid_bytes_are_replaced_as_from_utf8_lossy_does() {
        for bytes in [&b"a\x80b"[..], b"\xFF", b"ab\xE2\x82", b"\xC0\xAF", b"\xF4\x90\x80\x80"] {
            assert_eq!(to_utf8(bytes), String::from_utf8_lossy(bytes), "{bytes:02x?}");
        }
    }
}
