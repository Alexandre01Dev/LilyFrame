//! CSS `text-autospace: normal` (CSS Text 4 §8.2): the room between the letters of Chinese, Japanese and Korean and those
//! and the digits of the other scripts, an eighth of an em.
use super::spaced_scripts::{NARROW, WIDE};

/// The room after `left` before `right`, in ems of `left`'s font: Chromium 152 puts it in the first one's box.
pub(crate) fn between(left: char, right: char) -> f64 {
    // (Most pairs are of one script.)
    if (left < '\u{1100}') == (right < '\u{1100}') && left < '\u{1100}' {
        return 0.0;
    }
    let is = |runs: &[(u32, u32)], c: char| {
        let c = c as u32;
        let at = runs.partition_point(|&(_, last)| last < c);
        runs.get(at).is_some_and(|&(first, _)| first <= c)
    };
    if is(WIDE, left) && is(NARROW, right) || is(NARROW, left) && is(WIDE, right) { 0.125 } else { 0.0 }
}

/// Whether there is such room between two letters of `text`, the marks after a letter passed over.
pub(crate) fn inside(text: &str) -> bool {
    if text.is_ascii() {
        return false;
    }
    let mut last = None;
    text.chars().filter(|&c| !crate::inline::holds_to_previous(c)).any(|c| last.replace(c).is_some_and(|last| between(last, c) > 0.0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn letters_of_two_scripts_are_an_eighth_of_an_em_apart() {
        use super::between;
        for (left, right) in [('国', 'A'), ('A', '国'), ('国', '1'), ('é', 'あ'), ('가', 'A'), ('α', '々'), ('\u{20000}', 'A')] {
            assert_eq!(between(left, right), 0.125, "{left}{right}");
        }
        for (left, right) in [('国', '国'), ('A', 'B'), ('国', '('), ('。', 'A'), ('国', ' '), ('A', 'é')] {
            assert_eq!(between(left, right), 0.0, "{left}{right}");
        }
    }
}
