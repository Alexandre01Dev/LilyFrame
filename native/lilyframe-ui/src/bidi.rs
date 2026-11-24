//! The Unicode bidirectional algorithm (UAX #9) as far as a line's pieces need it: the pieces of a line (words, atomic
//! inlines, inline box edges, the white space between them) are its units, each with a bidi class; their embedding
//! levels are resolved in a paragraph of a base direction, with the explicit embeddings, overrides and isolates its
//! text opens ([`Embeddings`]: rules X1 to X8, a word taking the state at its first character that is not one of
//! them, an isolate taken as an embedding), by rules W2, W3, W7, N1, N2, I1 and I2 in each run of one embedding level
//! (a word takes the class of its first strong character), and the units are reordered by them (rule L2).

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
        // The left-to-right and right-to-left marks.
        0x200E => Class::L,
        0x200F => Class::R,
        0x660..=0x669 | 0x66B..=0x66C => Class::An,
        0x590..=0x5FF | 0x7C0..=0x85F | 0xFB1D..=0xFB4F | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF => Class::R,
        0x600..=0x6FF | 0x700..=0x7BF | 0x860..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE => Class::Al,
        _ if c.is_alphabetic() => Class::L,
        _ => Class::N,
    }
}

/// Whether a text holds a right-to-left character (R, AL or AN) or an explicit embedding, override or isolate: an ASCII
/// text never does.
pub(crate) fn has_right_to_left(text: &str) -> bool {
    !text.is_ascii()
        && text
            .chars()
            .any(|c| explicit(c).is_some() || matches!(class_of(c), Class::R | Class::Al | Class::An))
}

use crate::text::UnicodeBidi;

/// An explicit formatting character (UAX #9 §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Explicit {
    /// LRE, RLE, LRO, RLO, LRI, RLI and FSI: right to left or not, overriding or not, isolating or not.
    Open { right_to_left: bool, over: bool, isolate: bool },
    /// PDF.
    PopEmbedding,
    /// PDI.
    PopIsolate,
}

fn explicit(c: char) -> Option<Explicit> {
    let open = |right_to_left, over, isolate| Some(Explicit::Open { right_to_left, over, isolate });
    match c as u32 {
        0x202A => open(false, false, false),
        0x202B => open(true, false, false),
        0x202C => Some(Explicit::PopEmbedding),
        0x202D => open(false, true, false),
        0x202E => open(true, true, false),
        // FSI is taken as LRI (its direction would be its content's first strong character's).
        0x2066 | 0x2068 => open(false, false, true),
        0x2067 => open(true, false, true),
        0x2069 => Some(Explicit::PopIsolate),
        _ => None,
    }
}

/// The deepest embedding level (UAX #9 `max_depth`).
const MAX_DEPTH: u8 = 125;

/// An embedding, override or isolate open in a paragraph.
#[derive(Clone, Copy, Debug)]
struct Entry {
    level: u8,
    over: Option<Class>,
    isolate: bool,
}

/// The explicit embeddings, overrides and isolates open at a point of a paragraph (rules X1 to X8), as its text goes
/// by: the level and the override a word is at, and what it leaves open after it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Embeddings {
    stack: Vec<Entry>,
    /// Embeddings and isolates past the deepest level, which their pops close first (X5, X6a, X7).
    overflow_embeddings: usize,
    overflow_isolates: usize,
}

impl Embeddings {
    /// The level and the override at this point of a paragraph whose base level is `paragraph`.
    pub(crate) fn here(&self, paragraph: u8) -> (u8, Option<Class>) {
        self.stack.last().map_or((paragraph, None), |entry| (entry.level, entry.over))
    }

    /// Goes past `text`: the level and the override at its first character that is not an explicit formatting one
    /// (at its end when it has none).
    pub(crate) fn word(&mut self, text: &str, paragraph: u8) -> (u8, Option<Class>) {
        if text.is_ascii() {
            return self.here(paragraph);
        }
        let mut at: Option<(u8, Option<Class>)> = None;
        for c in text.chars() {
            match explicit(c) {
                Some(explicit) => self.apply(explicit, paragraph),
                None if at.is_none() => at = Some(self.here(paragraph)),
                None => {}
            }
        }
        at.unwrap_or_else(|| self.here(paragraph))
    }

    /// An inline box with `unicode-bidi` `bidi` in its direction (`right_to_left`) starts: what it opens, as the
    /// explicit formatting characters (CSS Writing Modes 3 §2.4.2).
    pub(crate) fn open_box(&mut self, bidi: UnicodeBidi, right_to_left: bool, paragraph: u8) {
        let open = |over, isolate| Explicit::Open { right_to_left, over, isolate };
        match bidi {
            UnicodeBidi::Normal => {}
            UnicodeBidi::Embed => self.apply(open(false, false), paragraph),
            UnicodeBidi::Isolate | UnicodeBidi::Plaintext => self.apply(open(false, true), paragraph),
            UnicodeBidi::BidiOverride => self.apply(open(true, false), paragraph),
            UnicodeBidi::IsolateOverride => {
                self.apply(open(false, true), paragraph);
                self.apply(open(true, false), paragraph);
            }
        }
    }

    /// The inline box `open_box` opened for ends: what it opened closes.
    pub(crate) fn close_box(&mut self, bidi: UnicodeBidi, paragraph: u8) {
        match bidi {
            UnicodeBidi::Normal => {}
            UnicodeBidi::Embed | UnicodeBidi::BidiOverride => self.apply(Explicit::PopEmbedding, paragraph),
            UnicodeBidi::Isolate | UnicodeBidi::Plaintext | UnicodeBidi::IsolateOverride => {
                self.apply(Explicit::PopIsolate, paragraph)
            }
        }
    }

    fn apply(&mut self, explicit: Explicit, paragraph: u8) {
        match explicit {
            Explicit::Open { right_to_left, over, isolate } => {
                let (level, _) = self.here(paragraph);
                let next = if right_to_left { (level + 1) | 1 } else { (level + 2) & !1 };
                if next > MAX_DEPTH || self.overflow_isolates > 0 || self.overflow_embeddings > 0 {
                    if isolate {
                        self.overflow_isolates += 1;
                    } else if self.overflow_isolates == 0 {
                        self.overflow_embeddings += 1;
                    }
                    return;
                }
                let over = over.then_some(if right_to_left { Class::R } else { Class::L });
                self.stack.push(Entry { level: next, over, isolate });
            }
            Explicit::PopEmbedding => {
                if self.overflow_isolates > 0 {
                    // Inside an isolate past the deepest level: nothing to close.
                } else if self.overflow_embeddings > 0 {
                    self.overflow_embeddings -= 1;
                } else if self.stack.last().is_some_and(|entry| !entry.isolate) {
                    self.stack.pop();
                }
            }
            Explicit::PopIsolate => {
                if self.overflow_isolates > 0 {
                    self.overflow_isolates -= 1;
                } else if self.stack.iter().any(|entry| entry.isolate) {
                    self.overflow_embeddings = 0;
                    while let Some(entry) = self.stack.pop() {
                        if entry.isolate {
                            break;
                        }
                    }
                }
            }
        }
    }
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

/// The levels of units of `classes` at the embedding levels `embedding` in a paragraph whose base level is
/// `paragraph` (0: left to right, 1: right to left), into `levels`: each run of one embedding level is resolved
/// between the directions of its sides (the higher of its level and its neighbour's, X10).
pub(crate) fn resolve(classes: &[Class], embedding: &[u8], paragraph: u8, levels: &mut Vec<u8>) {
    levels.clear();
    let mut start = 0;
    while start < classes.len() {
        let level = embedding[start];
        let mut end = start + 1;
        while end < classes.len() && embedding[end] == level {
            end += 1;
        }
        let before = if start == 0 { paragraph } else { embedding[start - 1] };
        let after = embedding.get(end).copied().unwrap_or(paragraph);
        resolve_run(&classes[start..end], level, level.max(before), level.max(after), levels);
        start = end;
    }
}

fn direction(level: u8) -> Class {
    if level % 2 == 0 { Class::L } else { Class::R }
}

/// A run of units at the embedding level `paragraph`, whose start and end sides are at the levels `start` and
/// `end`: its levels, pushed onto `levels`.
fn resolve_run(classes: &[Class], paragraph: u8, start: u8, end: u8, levels: &mut Vec<u8>) {
    let (sos, eos) = (direction(start), direction(end));
    let mut types: Vec<Class> = classes.to_vec();
    // W2: a European number after Arabic letters (the strong type before it) is an Arabic number. W3: AL is R.
    let mut last_strong = sos;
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
    // W7: a European number after a left-to-right strong type (or the run's start in one) is L.
    let mut last_strong = sos;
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
            .unwrap_or(sos);
        let after = types.get(index).and_then(|&class| strong(class)).unwrap_or(eos);
        let resolved = if before == after { before } else { direction(paragraph) };
        for class in &mut types[start..index] {
            *class = resolved;
        }
    }
    // I1, I2.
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
        resolve(classes, &vec![paragraph; classes.len()], paragraph, &mut levels);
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

    /// A right-to-left override reverses the Latin words after it up to its pop (UAX #9 puts "def" left of "abc" in
    /// "x &#x202E; abc def &#x202C; ghi"; WPT CSS2 `white-space-collapsing-bidi-001` and `text-align-bidi-011` use such
    /// overrides); the words take the state at their first character, the spaces the state between them.
    #[test]
    fn an_override_reverses_the_words_up_to_its_pop() {
        let mut embeddings = Embeddings::default();
        let words = ["\u{202E}abc", "def\u{202C}", "ghi"];
        let (mut classes, mut embedding) = (Vec::new(), Vec::new());
        for (index, word) in words.iter().enumerate() {
            if index > 0 {
                let (level, over) = embeddings.here(0);
                classes.push(over.unwrap_or(Class::N));
                embedding.push(level);
            }
            let (level, over) = embeddings.word(word, 0);
            classes.push(over.unwrap_or_else(|| text_class(word)));
            embedding.push(level);
        }
        assert_eq!(embedding, [1, 1, 1, 0, 0]);
        assert_eq!(classes, [Class::R, Class::R, Class::R, Class::N, Class::L]);
        let (mut levels, mut order) = (Vec::new(), Vec::new());
        resolve(&classes, &embedding, 0, &mut levels);
        assert_eq!(levels, [1, 1, 1, 0, 0]);
        visual_order(&levels, &mut order);
        assert_eq!(order, [2, 1, 0, 3, 4]);
        // An embedding is not an override: Latin words in it keep their class, one level up.
        let mut embeddings = Embeddings::default();
        assert_eq!(embeddings.word("\u{202B}abc", 0), (1, None));
        assert_eq!(embeddings.word("\u{202A}abc", 0), (2, None));
        // A pop of an embedding does not close an isolate; a pop of an isolate closes what is in it.
        let mut embeddings = Embeddings::default();
        embeddings.word("\u{2067}\u{202D}\u{202C}\u{202C}", 0);
        assert_eq!(embeddings.here(0), (1, None));
        embeddings.word("\u{202D}\u{2069}", 0);
        assert_eq!(embeddings.here(0), (0, None));
        // Past the deepest level, openings are counted and closed first: 130 make 63 levels (1 to 125) and 67 past
        // them, so the 68th pop goes down to 123.
        let mut embeddings = Embeddings::default();
        let deep: String = std::iter::repeat_n('\u{202B}', 130).collect();
        embeddings.word(&deep, 0);
        assert_eq!(embeddings.here(0).0, 125);
        let pops: String = std::iter::repeat_n('\u{202C}', 68).collect();
        embeddings.word(&pops, 0);
        assert_eq!(embeddings.here(0).0, 123);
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
