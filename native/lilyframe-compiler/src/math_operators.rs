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
}
