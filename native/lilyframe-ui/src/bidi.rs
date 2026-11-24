//! The Unicode bidirectional algorithm (UAX #9) as far as a line's pieces need it: the pieces of a line (words, atomic
//! inlines, inline box edges, the white space between them) are its units, each with a bidi class; their embedding
//! levels are resolved in a paragraph of a base direction (rules W2, W3, W7, N1, N2, I1 and I2: no explicit
//! embeddings, isolates or overrides, and a word takes the class of its first strong character), and the units are
//! reordered by them (rule L2).

/// A unit's bidi class (UAX #9 §3.2), as the rules this module applies see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// Left to right: Latin, Greek, Cyrillic, CJK and the other scripts written left to right.
    L,
    /// Right to left: Hebrew and the other right-to-left scripts but Arabic's.
    R,
    /// Arabic letters (and Syriac, Thaana, N'Ko's neighbours in the Arabic blocks).
    Al,
    /// European numbers (`0` to `9` and their full-width and extended Arabic-Indic forms).
    En,
    /// Arabic-Indic numbers.
    An,
    /// Neutral: white space, punctuation, symbols, inline box edges, atomic inlines.
    N,
}

/// A character's class.
pub(crate) fn class_of(c: char) -> Class {
    let code = c as u32;
    match code {
        0x30..=0x39 | 0x6F0..=0x6F9 | 0xFF10..=0xFF19 => Class::En,
        0x660..=0x669 | 0x66B..=0x66C => Class::An,
        0x590..=0x5FF | 0x7C0..=0x85F | 0xFB1D..=0xFB4F | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF => Class::R,
        0x600..=0x6FF | 0x700..=0x7BF | 0x860..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE => Class::Al,
        _ if c.is_alphabetic() => Class::L,
        _ => Class::N,
    }
}

/// Whether a text holds a right-to-left character (R, AL or AN): an ASCII text never does.
pub(crate) fn has_right_to_left(text: &str) -> bool {
    !text.is_ascii() && text.chars().any(|c| matches!(class_of(c), Class::R | Class::Al | Class::An))
}

/// A word's class: its first strong character's (L, R or AL), else EN or AN when it holds such a number, else N.
pub(crate) fn text_class(text: &str) -> Class {
    let mut number = Class::N;
    for c in text.chars() {
        match class_of(c) {
            strong @ (Class::L | Class::R | Class::Al) => return strong,
            Class::En if number == Class::N => number = Class::En,
            Class::An if number == Class::N => number = Class::An,
            _ => {}
        }
    }
    number
}

/// The embedding levels of `classes` in a paragraph whose base level is `paragraph` (0: left to right, 1: right to
/// left), into `levels`.
pub(crate) fn resolve(classes: &[Class], paragraph: u8, levels: &mut Vec<u8>) {
    let base = if paragraph % 2 == 0 { Class::L } else { Class::R };
    let mut types: Vec<Class> = classes.to_vec();
    // W2: a European number after Arabic letters (the strong type before it) is an Arabic number. W3: AL is R.
    let mut last_strong = base;
    for class in &mut types {
        match *class {
            Class::L | Class::R => last_strong = *class,
            Class::Al => {
                last_strong = Class::Al;
                *class = Class::R;
            }
            Class::En if last_strong == Class::Al => *class = Class::An,
            _ => {}
        }
    }
    // W7: a European number after a left-to-right strong type (or the paragraph's start in one) is L.
    let mut last_strong = base;
    for class in &mut types {
        match *class {
            Class::L | Class::R => last_strong = *class,
            Class::En if last_strong == Class::L => *class = Class::L,
            _ => {}
        }
    }
    // N1, N2: a run of neutrals takes the direction around it when both sides agree (numbers count as R), else the
    // paragraph's.
    let strong = |class: Class| match class {
        Class::L => Some(Class::L),
        Class::R | Class::En | Class::An => Some(Class::R),
        _ => None,
    };
    let mut index = 0;
    while index < types.len() {
        if types[index] != Class::N {
            index += 1;
            continue;
        }
        let start = index;
        while index < types.len() && types[index] == Class::N {
            index += 1;
        }
        let before = start
            .checked_sub(1)
            .and_then(|at| strong(types[at]))
            .unwrap_or(base);
        let after = types.get(index).and_then(|&class| strong(class)).unwrap_or(base);
        let resolved = if before == after { before } else { base };
        for class in &mut types[start..index] {
            *class = resolved;
        }
    }
    // I1, I2.
    levels.clear();
    levels.extend(types.iter().map(|&class| {
        if paragraph % 2 == 0 {
            match class {
                Class::R => paragraph + 1,
                Class::An | Class::En => paragraph + 2,
                _ => paragraph,
            }
        } else {
            match class {
                Class::L | Class::En | Class::An => paragraph + 1,
                _ => paragraph,
            }
        }
    }));
}

/// The units in visual order, left to right, as indices (L2: from the highest level down to the lowest odd one, each
/// run of units at that level or higher is reversed), into `order`.
pub(crate) fn visual_order(levels: &[u8], order: &mut Vec<usize>) {
    order.clear();
    order.extend(0..levels.len());
    let Some(&highest) = levels.iter().max() else {
        return;
    };
    let lowest_odd = levels
        .iter()
        .copied()
        .filter(|level| level % 2 == 1)
        .min()
        .unwrap_or(highest + 1);
    let mut level = highest;
    while level >= lowest_odd && level > 0 {
        let mut index = 0;
        while index < order.len() {
            if levels[order[index]] < level {
                index += 1;
                continue;
            }
            let start = index;
            while index < order.len() && levels[order[index]] >= level {
                index += 1;
            }
            order[start..index].reverse();
        }
        level -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order_of(classes: &[Class], paragraph: u8) -> Vec<usize> {
        let (mut levels, mut order) = (Vec::new(), Vec::new());
        resolve(classes, paragraph, &mut levels);
        visual_order(&levels, &mut order);
        order
    }

    /// Latin text in a right-to-left paragraph reads left to right, a period after it on its left (Edge 158: in an
    /// `rtl` block "abc def." puts the period left of "abc").
    #[test]
    fn left_to_right_words_keep_their_order_in_a_right_to_left_paragraph() {
        use Class::*;
        // abc, space, def, period.
        assert_eq!(order_of(&[L, N, L, N], 1), [3, 0, 1, 2]);
    }

    /// Hebrew words in a left-to-right paragraph read right to left among the Latin ones (Edge 158: "abc אבג דהו xyz"
    /// shows the second Hebrew word first).
    #[test]
    fn right_to_left_words_are_reversed_in_a_left_to_right_paragraph() {
        use Class::*;
        assert_eq!(order_of(&[L, N, R, N, R, N, L], 0), [0, 1, 4, 3, 2, 5, 6]);
    }

    /// Numbers after Hebrew in a right-to-left paragraph each read left to right, as runs of their own (Edge 158:
    /// "אבג 123 456" shows 456 left of 123).
    #[test]
    fn numbers_in_a_right_to_left_paragraph_are_runs_of_their_own() {
        use Class::*;
        let order = order_of(&[R, N, En, N, En], 1);
        assert_eq!(order, [4, 3, 2, 1, 0]);
    }

    /// Classes of characters and words.
    #[test]
    fn characters_and_words_have_their_classes() {
        assert_eq!(class_of('a'), Class::L);
        assert_eq!(class_of('א'), Class::R);
        assert_eq!(class_of('ب'), Class::Al);
        assert_eq!(class_of('7'), Class::En);
        assert_eq!(class_of('.'), Class::N);
        // The zero-width no-break space after the Arabic presentation forms is not Arabic.
        assert_eq!(class_of('\u{FEFF}'), Class::N);
        assert!(!has_right_to_left("X\u{FEFF} X"));
        assert_eq!(text_class("(abc"), Class::L);
        assert_eq!(text_class("123"), Class::En);
        assert_eq!(text_class("."), Class::N);
        assert!(has_right_to_left("abc אבג"));
        assert!(!has_right_to_left("abc def"));
    }
}
