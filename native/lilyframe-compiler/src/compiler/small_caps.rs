//! `font-variant-caps` (CSS Fonts 4 §6.6): a font's own small capitals where it has them, else its capitals at seven
//! tenths of the size, as Blink's `OpenTypeCapsSupport` makes them.

use crate::var_instance::has_feature;

/// Which letters of a text its font has no small capitals for are drawn as smaller capitals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Made {
    /// The lower case ones (`small-caps`).
    Lower,
    /// All but the lower case ones (`unicase`).
    Upper,
    /// Every character (`all-small-caps`).
    Every,
}

/// The font's features a value of `font-variant-caps` is drawn with, as `font-feature-settings` names them; None when the
/// font lacks them. (Petite capitals are its small ones where it has no smaller.)
pub(super) fn own_features(face: &str, caps: &str) -> Option<&'static str> {
    let has = |tag: &[u8; 4]| has_feature(face, *tag);
    match caps {
        "small-caps" => has(b"smcp").then_some("\"smcp\""),
        "all-small-caps" => (has(b"smcp") && has(b"c2sc")).then_some("\"smcp\", \"c2sc\""),
        "petite-caps" if has(b"pcap") => Some("\"pcap\""),
        "petite-caps" => own_features(face, "small-caps"),
        "all-petite-caps" if has(b"pcap") && has(b"c2pc") => Some("\"pcap\", \"c2pc\""),
        "all-petite-caps" => own_features(face, "all-small-caps"),
        "unicase" => has(b"unic").then_some("\"unic\""),
        "titling-caps" => has(b"titl").then_some("\"titl\""),
        _ => None,
    }
}

/// What is made of the letters of a text in `face`: None when it is drawn as it is written, or by the font's features.
pub(super) fn made(face: &str, caps: &str) -> Option<Made> {
    let made = match caps {
        "small-caps" | "petite-caps" => Made::Lower,
        "all-small-caps" | "all-petite-caps" => Made::Every,
        "unicase" => Made::Upper,
        _ => return None,
    };
    own_features(face, caps).is_none().then_some(made)
}

/// The size of the capitals made for a text (Blink's `SimpleFontData::SmallCapsFontData`: whole pixels).
pub(super) fn size(of: f64) -> f64 {
    (of * 0.7).round()
}

/// Whether a character stays with the one before it: a combining mark, a joiner, a variation selector, a soft hyphen.
fn follows(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{300}'..='\u{36F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{200C}' | '\u{200D}'
        | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{FE20}'..='\u{FE2F}')
}

/// A text cut where its size changes: each part as it is drawn, and whether it is smaller.
pub(super) fn parts(text: &str, made: Made) -> Vec<(String, bool)> {
    let mut parts: Vec<(String, bool)> = Vec::new();
    for c in text.chars() {
        let lower = !c.to_uppercase().eq(std::iter::once(c));
        let small = match (made, parts.last()) {
            (_, Some(last)) if follows(c) => last.1,
            (Made::Lower, _) => lower,
            (Made::Upper, _) => !lower,
            (Made::Every, _) => true,
        };
        if parts.last().is_none_or(|last| last.1 != small) {
            parts.push((String::new(), small));
        }
        let part = &mut parts.last_mut().expect("just added").0;
        if small && lower { part.extend(c.to_uppercase()) } else { part.push(c) }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(text: &str, made: Made) -> Vec<(String, bool)> {
        parts(text, made)
    }

    fn part(text: &str, small: bool) -> (String, bool) {
        (text.to_string(), small)
    }

    #[test]
    fn lower_case_letters_are_cut_from_the_others() {
        assert_eq!(cut("The End, 12", Made::Lower), [part("T", false), part("HE", true), part(" E", false), part("ND", true), part(", 12", false)]);
        assert_eq!(cut("AB", Made::Lower), [part("AB", false)]);
        // A mark keeps to its letter, and a letter of two capitals is both.
        assert_eq!(cut("e\u{301}A\u{301}", Made::Lower), [part("E\u{301}", true), part("A\u{301}", false)]);
        assert_eq!(cut("ß", Made::Lower), [part("SS", true)]);
    }

    #[test]
    fn the_other_values_make_other_letters_small() {
        assert_eq!(cut("Ab 1", Made::Every), [part("AB 1", true)]);
        assert_eq!(cut("Ab 1", Made::Upper), [part("A", true), part("b", false), part(" 1", true)]);
    }

    #[test]
    fn a_font_without_small_capitals_has_them_made() {
        assert_eq!(made("No Such Face", "small-caps"), Some(Made::Lower));
        assert_eq!(made("No Such Face", "titling-caps"), None);
        assert_eq!(made("No Such Face", "normal"), None);
        assert_eq!((size(16.0), size(18.0), size(12.0)), (11.0, 13.0, 8.0));
    }
}
