//! MathML Core's operator dictionary (§B.1): an operator's spacing and properties, ported from the C#
//! `LilyMathOperators`; its table (`math_operators_data`) is generated from the same measurements of Edge 158.

use crate::math_operators_data::{DEFAULT, PAIRS, RANGES, SPACINGS};

/// An `mo`'s form (MathML Core §3.2.4.1): where it is in its row decides its spacing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorForm {
    Prefix = 0,
    Infix = 1,
    Postfix = 2,
}

/// An operator's lspace and rspace in eighteenths of an em, as Edge 158 spaces `text` in a form (its dictionary
/// entry, falling back to the other forms as MathML Core does: the table holds what it measured).
pub fn spacing(text: &str, form: OperatorForm) -> (i32, i32) {
    let mut packed = DEFAULT;
    if let Some(codepoint) = single_code_point(text) {
        let (mut low, mut high) = (0i64, RANGES.len() as i64 - 1);
        while low <= high {
            let middle = (low + high) / 2;
            let (first, last, value) = RANGES[middle as usize];
            if codepoint < first {
                high = middle - 1;
            } else if codepoint > last {
                low = middle + 1;
            } else {
                packed = value;
                break;
            }
        }
    } else if let Some(&(_, pair)) = PAIRS.iter().find(|(p, _)| *p == text) {
        packed = pair;
    }
    let shift = 6 * form as u32;
    (SPACINGS[((packed >> shift) & 7) as usize] as i32, SPACINGS[((packed >> (shift + 3)) & 7) as usize] as i32)
}

/// Whether an operator is a large operator (MathML Core's categories H and J: integrals, sums, products).
pub fn large_op(text: &str) -> bool {
    single_code_point(text).is_some_and(|c| (0x222B..=0x2233).contains(&c) || (0x2A0B..=0x2A1C).contains(&c) || movable_limits(text))
}

/// Whether a large operator's limits move to scripts in compact style (category J: sums, products).
pub fn movable_limits(text: &str) -> bool {
    single_code_point(text).is_some_and(|c| {
        matches!(c, 0x220F..=0x2211 | 0x22C0..=0x22C3 | 0x2A00..=0x2A0A | 0x2A1D..=0x2A1E | 0x2AFC | 0x2AFF)
    })
}

/// Whether an operator stretches in the block axis in a form: a fence (MathML Core's categories F and G: brackets,
/// parentheses, braces, bars, angle brackets), but a bar or a tilde between operands (ForceDefault).
pub fn stretchy_fence(text: &str, form: OperatorForm) -> bool {
    single_code_point(text).is_some_and(|c| {
        !(form == OperatorForm::Infix && matches!(c, 0x7C | 0x223C))
            && matches!(
                c,
                0x28 | 0x29 | 0x5B | 0x5D | 0x7B | 0x7C | 0x7D | 0x2016 | 0x2308..=0x230B | 0x2329 | 0x232A | 0x2772 | 0x2773
                    | 0x27E6..=0x27EF | 0x2980 | 0x2983..=0x2999 | 0x29D8..=0x29DB | 0x29FC | 0x29FD
            )
    })
}

/// The code points Blink stretches along the inline axis (character.cc `kStretchyOperatorWithInlineAxis`, a subset of
/// MathML Core's list; U+1EEF0 and U+1EEF1 too), sorted: third_party/blink/renderer/platform/text/character.cc @158.0.8127.100.
const INLINE_AXIS: &[u32] = &[
    0x003D, 0x005E, 0x005F, 0x007E, 0x00AF, 0x02C6, 0x02C7, 0x02C9, 0x02CD, 0x02DC, 0x02F7, 0x0302, 0x0332, 0x203E, 0x20D0,
    0x20D1, 0x20D6, 0x20D7, 0x20E1, 0x2190, 0x2192, 0x2194, 0x2198, 0x2199, 0x219C, 0x219D, 0x219E, 0x21A0, 0x21A2, 0x21A3,
    0x21A4, 0x21A6, 0x21A9, 0x21AA, 0x21AB, 0x21AC, 0x21AD, 0x21B4, 0x21B9, 0x21BC, 0x21BD, 0x21C0, 0x21C1, 0x21C4, 0x21C6,
    0x21C7, 0x21C9, 0x21CB, 0x21CC, 0x21D0, 0x21D2, 0x21D4, 0x21DA, 0x21DB, 0x21DC, 0x21DD, 0x21E0, 0x21E2, 0x21E4, 0x21E5,
    0x21E6, 0x21E8, 0x21F0, 0x21F6, 0x21FD, 0x21FE, 0x21FF, 0x23B4, 0x23B5, 0x23DC, 0x23DD, 0x23DE, 0x23DF, 0x23E0, 0x23E1,
    0x2500, 0x27F5, 0x27F6, 0x27F7, 0x27F8, 0x27F9, 0x27FA, 0x27FB, 0x27FC, 0x27FD, 0x27FE, 0x27FF, 0x290C, 0x290D, 0x290E,
    0x290F, 0x2910, 0x294E, 0x2950, 0x2952, 0x2953, 0x2956, 0x2957, 0x295A, 0x295B, 0x295E, 0x295F, 0x2B45, 0x2B46, 0xFE35,
    0xFE36, 0xFE37, 0xFE38,
];

/// The inline-axis operators of Blink's dictionary category A (infix, stretchy: arrows), sorted, read off its compact
/// table (third_party/blink/renderer/platform/text/mathml_operator_dictionary.cc @158.0.8127.100).
const INFIX_STRETCHY: &[u32] = &[
    0x2190, 0x2192, 0x2194, 0x219C, 0x219D, 0x219E, 0x21A0, 0x21A2, 0x21A3, 0x21A4, 0x21A6, 0x21A9, 0x21AA, 0x21AB, 0x21AC,
    0x21AD, 0x21B4, 0x21B9, 0x21BC, 0x21BD, 0x21C0, 0x21C1, 0x21C4, 0x21C6, 0x21C7, 0x21C9, 0x21CB, 0x21CC, 0x21D0, 0x21D2,
    0x21D4, 0x21DA, 0x21DB, 0x21DC, 0x21DD, 0x21E0, 0x21E2, 0x21E4, 0x21E5, 0x21E6, 0x21E8, 0x21F0, 0x21F6, 0x21FD, 0x21FE,
    0x21FF, 0x27F5, 0x27F6, 0x27F7, 0x27F8, 0x27F9, 0x27FA, 0x27FB, 0x27FC, 0x27FD, 0x27FE, 0x27FF, 0x290C, 0x290D, 0x290E,
    0x290F, 0x2910, 0x294E, 0x2950, 0x2952, 0x2953, 0x2956, 0x2957, 0x295A, 0x295B, 0x295E, 0x295F, 0x2B45, 0x2B46,
];

/// The inline-axis operators of Blink's dictionary category I (postfix, stretchy: accents, bars, braces), sorted.
const POSTFIX_STRETCHY: &[u32] = &[
    0x005E, 0x005F, 0x007E, 0x00AF, 0x02C6, 0x02C7, 0x02C9, 0x02CD, 0x02DC, 0x02F7, 0x0302, 0x203E, 0x23B4, 0x23B5, 0x23DC,
    0x23DD, 0x23DE, 0x23DF, 0x23E0, 0x23E1,
];

/// Whether an operator stretches along the inline axis when it stretches (Blink's `IsVerticalMathCharacter`, false).
pub fn inline_axis(c: u32) -> bool {
    INLINE_AXIS.binary_search(&c).is_ok() || c == 0x1EEF0 || c == 0x1EEF1
}

/// Whether an operator of the inline axis has the stretchy property in a form by Blink's dictionary (categories A and
/// I; ^ and _ infix are categories C and K), its form's entry or, a form not given, the first of infix, postfix and
/// prefix that has one (`ComputeDictionaryCategory`, core/mathml/mathml_operator_element.cc, read on Chromium's main: not
/// in the reference clone).
pub fn inline_stretchy(c: u32, form: OperatorForm, explicit: bool) -> bool {
    let entry = |form: OperatorForm| match form {
        OperatorForm::Infix if INFIX_STRETCHY.binary_search(&c).is_ok() => Some(true),
        OperatorForm::Infix if c == 0x5E || c == 0x5F => Some(false),
        OperatorForm::Postfix if POSTFIX_STRETCHY.binary_search(&c).is_ok() => Some(true),
        _ => None,
    };
    entry(form)
        .or_else(|| {
            if explicit {
                return None;
            }
            [OperatorForm::Infix, OperatorForm::Postfix, OperatorForm::Prefix].into_iter().filter(|&f| f != form).find_map(entry)
        })
        .unwrap_or(false)
}

/// The one code point a text is, else None.
pub fn single_code_point(text: &str) -> Option<u32> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacings_as_edge_spaces_them() {
        // + is 4/18 em on both sides between operands, nothing as a prefix.
        assert_eq!(spacing("+", OperatorForm::Infix), (4, 4));
        assert_eq!(spacing("+", OperatorForm::Prefix), (0, 0));
        // Parentheses and a comma.
        assert_eq!(spacing("(", OperatorForm::Prefix), (0, 0));
        assert_eq!(spacing(",", OperatorForm::Infix), (0, 3));
        // = and an unknown operator: 5/18 em.
        assert_eq!(spacing("=", OperatorForm::Infix), (5, 5));
        assert_eq!(spacing("&&", OperatorForm::Infix), (4, 4));
        assert!(large_op("∑") && movable_limits("∑") && large_op("∫") && !movable_limits("∫"));
        assert!(stretchy_fence("(", OperatorForm::Prefix) && !stretchy_fence("|", OperatorForm::Infix));
        assert_eq!(single_code_point("𝑥"), Some(0x1D465));
        assert_eq!(single_code_point("ab"), None);
    }

    #[test]
    fn inline_stretchy_operators_as_blinks_dictionary_has_them() {
        for list in [INLINE_AXIS, INFIX_STRETCHY, POSTFIX_STRETCHY] {
            assert!(list.windows(2).all(|w| w[0] < w[1]), "sorted");
        }
        assert_eq!((INLINE_AXIS.len(), INFIX_STRETCHY.len(), POSTFIX_STRETCHY.len()), (108, 74, 20));
        // An arrow stretches in any form a page does not give (infix is its only entry), not in one it gives otherwise.
        assert!(inline_axis(0x2192) && !inline_axis('(' as u32));
        assert!(inline_stretchy(0x2192, OperatorForm::Postfix, false) && !inline_stretchy(0x2192, OperatorForm::Postfix, true));
        // An accent or a brace: postfix, reached from infix and prefix too.
        assert!(inline_stretchy(0x23DE, OperatorForm::Infix, false) && inline_stretchy(0x0302, OperatorForm::Prefix, false));
        // ^ has an infix entry of its own that does not stretch; = and U+2500 never do.
        assert!(inline_stretchy('^' as u32, OperatorForm::Postfix, false) && !inline_stretchy('^' as u32, OperatorForm::Infix, false));
        assert!(!inline_stretchy('=' as u32, OperatorForm::Infix, false) && !inline_stretchy(0x2500, OperatorForm::Postfix, false));
    }
}
