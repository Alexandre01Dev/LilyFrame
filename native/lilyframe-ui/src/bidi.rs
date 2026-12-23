//! The Unicode bidirectional algorithm (UAX #9) as far as a line's pieces need it: the pieces of a line (words, atomic
//! inlines, inline box edges, the white space between them) are its units, each with a bidi class; their embedding
//! levels are resolved in a paragraph of a base direction, with the explicit embeddings, overrides and isolates its
//! text opens ([`Embeddings`]: rules X1 to X8, a word taking the state at its first character that is not one of
//! them, an isolate taken as an embedding), by rules W1 to W7, N1, N2, I1 and I2 in each run of one embedding level,
//! and the units are reordered by them (rule L2). A line's words are resolved character by character
//! ([`char_class`]: Edge 158 reverses only the Hebrew of `abc אבגdef`, puts ° left of `٢٨°` and % left of `و11%`), and
//! cut into runs of one level (`inline::BidiSink`).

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
    /// European separators (`+`, `-`): a European number's sign, one between two such numbers (W4).
    Es,
    /// European terminators (`#`, `$`, `%`, `°`, currency signs, per mille, primes): with a European number (W5).
    Et,
    /// Common separators (`,`, `.`, `/`, `:`, the no-break space, the Arabic comma): one between two numbers (W4).
    Cs,
    /// Non-spacing marks: the class of the character before them (W1).
    Nsm,
    /// An opening paired bracket of a kind (`(` 0, `[` 1, `{` 2): neutral, but a pair takes a direction (N0).
    Open(u8),
    /// A closing paired bracket of a kind.
    Close(u8),
}

/// A character's class with the separators, terminators and marks the weak rules tell apart (`class_of` folds them into
/// neutrals, which a whole word's class needs no more).
pub(crate) fn char_class(c: char) -> Class {
    match c as u32 {
        0x28 => Class::Open(0),
        0x29 => Class::Close(0),
        0x5B => Class::Open(1),
        0x5D => Class::Close(1),
        0x7B => Class::Open(2),
        0x7D => Class::Close(2),
        0x2B | 0x2D | 0x207A | 0x207B | 0x208A | 0x208B | 0x2212 | 0xFB29 | 0xFE62 | 0xFE63 | 0xFF0B | 0xFF0D => {
            Class::Es
        }
        0x23..=0x25
        | 0xA2..=0xA5
        | 0xB0
        | 0xB1
        | 0x609..=0x60A
        | 0x66A
        | 0x9F2..=0x9F3
        | 0x20A0..=0x20CF
        | 0x2030..=0x2034
        | 0x212E
        | 0x2213
        | 0xFE5F
        | 0xFE69..=0xFE6A
        | 0xFF03..=0xFF05
        | 0xFFE0..=0xFFE1
        | 0xFFE5..=0xFFE6 => Class::Et,
        0x2C | 0x2E | 0x2F | 0x3A | 0xA0 | 0x60C | 0x202F | 0x2044 | 0xFE50 | 0xFE52 | 0xFE55 | 0xFF0C | 0xFF0E
        | 0xFF0F | 0xFF1A => Class::Cs,
        0x300..=0x36F
        | 0x483..=0x489
        | 0x591..=0x5BD
        | 0x5BF
        | 0x5C1..=0x5C2
        | 0x5C4..=0x5C5
        | 0x5C7
        | 0x610..=0x61A
        | 0x64B..=0x65F
        | 0x670
        | 0x6D6..=0x6DC
        | 0x6DF..=0x6E4
        | 0x6E7..=0x6E8
        | 0x6EA..=0x6ED
        | 0x711
        | 0x730..=0x74A
        | 0x8CA..=0x8E1
        | 0x8E3..=0x8FF
        | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF
        | 0x20D0..=0x20FF
        | 0xFE00..=0xFE0F
        | 0xFE20..=0xFE2F
        | 0xE0100..=0xE01EF => Class::Nsm,
        _ => class_of(c),
    }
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

    /// How many isolates are open at this point.
    pub(crate) fn isolates(&self) -> u8 {
        self.stack.iter().filter(|entry| entry.isolate).count().min(255) as u8
    }

    /// Goes past `c` when it is an explicit formatting character (`rtl`: the direction a first-strong isolate, U+2068,
    /// takes from what it holds); false for any other.
    pub(crate) fn passes(&mut self, c: char, paragraph: u8, rtl: impl FnOnce() -> bool) -> bool {
        let Some(mut formatting) = explicit(c) else { return false };
        if c == '\u{2068}'
            && let Explicit::Open { right_to_left, .. } = &mut formatting
        {
            *right_to_left = rtl();
        }
        self.apply(formatting, paragraph);
        true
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
            UnicodeBidi::Isolate | UnicodeBidi::Plaintext | UnicodeBidi::PlaintextAligned => self.apply(open(false, true), paragraph),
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
            UnicodeBidi::Isolate | UnicodeBidi::Plaintext | UnicodeBidi::PlaintextAligned | UnicodeBidi::IsolateOverride => {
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

/// The search for the first strong character of a paragraph or of an isolate (UAX #9 P2), past what the isolates in it
/// hold.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FirstStrong {
    isolates: usize,
}

/// What a search came upon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Strong {
    LeftToRight,
    RightToLeft,
    /// The end of the isolate searched.
    End,
}

impl FirstStrong {
    /// An inline box that isolates what it holds starts.
    pub(crate) fn enter(&mut self) {
        self.isolates += 1;
    }

    /// One ends: the end of the search when it is the one searched.
    pub(crate) fn leave(&mut self) -> Option<Strong> {
        if self.isolates == 0 {
            return Some(Strong::End);
        }
        self.isolates -= 1;
        None
    }

    pub(crate) fn text(&mut self, text: &str) -> Option<Strong> {
        for c in text.chars() {
            match explicit(c) {
                Some(Explicit::Open { isolate: true, .. }) => self.enter(),
                Some(Explicit::PopIsolate) => {
                    if let Some(end) = self.leave() {
                        return Some(end);
                    }
                }
                Some(_) => {}
                None if self.isolates > 0 => {}
                None => match class_of(c) {
                    Class::L => return Some(Strong::LeftToRight),
                    Class::R | Class::Al => return Some(Strong::RightToLeft),
                    _ => {}
                },
            }
        }
        None
    }
}

/// Whether an inline box's `unicode-bidi` isolates what it holds.
pub(crate) fn isolates(bidi: UnicodeBidi) -> bool {
    matches!(bidi, UnicodeBidi::Isolate | UnicodeBidi::Plaintext | UnicodeBidi::PlaintextAligned | UnicodeBidi::IsolateOverride)
}

/// A word's class: its first strong character's (L, R or AL), else EN or AN when it holds such a number, else N (a
/// line too long to resolve character by character, `inline::CHARACTER_UNITS`, and the tests that resolve whole words).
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
/// False, `levels` to be left, when the memory for it is not there.
pub(crate) fn resolve(classes: &[Class], embedding: &[u8], paragraph: u8, levels: &mut Vec<u8>) -> bool {
    levels.clear();
    if levels.try_reserve(classes.len()).is_err() {
        return false;
    }
    let mut start = 0;
    while start < classes.len() {
        let level = embedding[start];
        let mut end = start + 1;
        while end < classes.len() && embedding[end] == level {
            end += 1;
        }
        let before = if start == 0 { paragraph } else { embedding[start - 1] };
        let after = embedding.get(end).copied().unwrap_or(paragraph);
        if !resolve_run(&classes[start..end], level, level.max(before), level.max(after), levels) {
            return false;
        }
        start = end;
    }
    true
}

/// As `resolve`, with isolates: `isolates` is how many isolates each unit is in. What an isolate holds is resolved on
/// its own, between sides at the level around it, and counts for one neutral in the units around it, which go on past
/// it as one sequence (UAX #9 X10's isolating run sequences). Edge 158 orders `<a dir=ltr>English</a> · <a
/// dir=ltr>Français</a> · עברית` in an `rtl` block right to left, English rightmost: as embeddings the two links
/// would pull the dot between them into one left-to-right run. Two isolates with nothing between them are taken as one.
/// False, `levels` to be left, when the memory for it is not there.
pub(crate) fn resolve_isolated(
    classes: &[Class],
    embedding: &[u8],
    isolates: &[u8],
    paragraph: u8,
    levels: &mut Vec<u8>,
) -> bool {
    levels.clear();
    if levels.try_reserve(classes.len()).is_err() {
        return false;
    }
    levels.resize(classes.len(), paragraph);
    let depth = isolates.iter().copied().min().unwrap_or(0);
    resolve_span(classes, embedding, isolates, 0, classes.len(), depth, paragraph, levels)
}

/// The units `from..to`, `depth` isolates deep, between sides at the level `outer`.
#[allow(clippy::too_many_arguments)]
fn resolve_span(
    classes: &[Class],
    embedding: &[u8],
    isolates: &[u8],
    from: usize,
    to: usize,
    depth: u8,
    outer: u8,
    levels: &mut [u8],
) -> bool {
    // The sequence at this depth: its own units, and one neutral for each isolate in it (`None`), at the level of
    // the unit before it (the side's at the start).
    let mut items: Vec<(Option<usize>, Class, u8)> = Vec::new();
    if items.try_reserve(to - from).is_err() {
        return false;
    }
    let mut at = from;
    while at < to {
        if isolates[at] <= depth {
            items.push((Some(at), classes[at], embedding[at]));
            at += 1;
            continue;
        }
        let start = at;
        while at < to && isolates[at] > depth {
            at += 1;
        }
        let level = items.last().map_or(outer, |item| item.2);
        items.push((None, Class::N, level));
        let inner = isolates[start..at].iter().copied().min().unwrap_or(depth + 1);
        if !resolve_span(classes, embedding, isolates, start, at, inner, level, levels) {
            return false;
        }
    }
    let (mut item_classes, mut item_levels): (Vec<Class>, Vec<u8>) = (Vec::new(), Vec::new());
    if item_classes.try_reserve(items.len()).is_err() || item_levels.try_reserve(items.len()).is_err() {
        return false;
    }
    item_classes.extend(items.iter().map(|item| item.1));
    item_levels.extend(items.iter().map(|item| item.2));
    let mut resolved = Vec::new();
    if !resolve(&item_classes, &item_levels, outer, &mut resolved) {
        return false;
    }
    for (item, level) in items.iter().zip(resolved) {
        if let Some(unit) = item.0 {
            levels[unit] = level;
        }
    }
    true
}

/// How many opening brackets wait for their closing one at most (UAX #9 BD16: past 63, pairing stops for the run).
const BRACKET_STACK: usize = 63;

fn direction(level: u8) -> Class {
    if level % 2 == 0 { Class::L } else { Class::R }
}

/// A run of units at the embedding level `paragraph`, whose start and end sides are at the levels `start` and
/// `end`: its levels, pushed onto `levels`.
fn resolve_run(classes: &[Class], paragraph: u8, start: u8, end: u8, levels: &mut Vec<u8>) -> bool {
    let (sos, eos) = (direction(start), direction(end));
    let mut types: Vec<Class> = Vec::new();
    if types.try_reserve(classes.len()).is_err() {
        return false;
    }
    types.extend_from_slice(classes);
    // W1: a non-spacing mark takes the class of the character before it (the run's start direction at its start).
    let mut before = sos;
    for class in &mut types {
        if *class == Class::Nsm {
            *class = before;
        }
        before = *class;
    }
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
    // W4: one European separator between two European numbers is one too; one common separator between two numbers of
    // one type is of that type (`84.6`, `1,000`, `25/11/2026`).
    for at in 1..types.len().saturating_sub(1) {
        let (left, right) = (types[at - 1], types[at + 1]);
        types[at] = match types[at] {
            Class::Es if left == Class::En && right == Class::En => Class::En,
            Class::Cs if left == right && matches!(left, Class::En | Class::An) => left,
            class => class,
        };
    }
    // W5: a sequence of European terminators next to a European number is one (`11%`, `$100`, `٢٨°` is not: AN).
    let mut at = 0;
    while at < types.len() {
        if types[at] != Class::Et {
            at += 1;
            continue;
        }
        let start = at;
        while at < types.len() && types[at] == Class::Et {
            at += 1;
        }
        let next_to_number =
            start.checked_sub(1).is_some_and(|b| types[b] == Class::En) || types.get(at) == Some(&Class::En);
        if next_to_number {
            types[start..at].fill(Class::En);
        }
    }
    // W6: the separators and terminators left are neutral.
    for class in &mut types {
        if matches!(*class, Class::Es | Class::Et | Class::Cs) {
            *class = Class::N;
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
    let strong = |class: Class| match class {
        Class::L => Some(Class::L),
        Class::R | Class::En | Class::An => Some(Class::R),
        _ => None,
    };
    // N0: a pair of brackets (BD16: each closing one matched with the nearest open one of its kind, 63 deep at most)
    // takes the run's direction when what it holds has a strong type of it, else the other direction when what it
    // holds has that one and so does what comes before its opening bracket (Edge 158: in an `rtl` block,
    // "version (PDF, 2 pages)?" keeps ")" with the Latin, "?" goes left).
    let embedding = direction(paragraph);
    let mut stack: Vec<(u8, usize)> = Vec::new();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let closes = types.iter().filter(|class| matches!(class, Class::Close(_))).count();
    if stack.try_reserve(BRACKET_STACK).is_err() || pairs.try_reserve(closes).is_err() {
        return false;
    }
    for (at, class) in types.iter().enumerate() {
        match *class {
            Class::Open(kind) => {
                if stack.len() == BRACKET_STACK {
                    break;
                }
                stack.push((kind, at));
            }
            Class::Close(kind) => {
                if let Some(depth) = stack.iter().rposition(|&(open, _)| open == kind) {
                    pairs.push((stack[depth].1, at));
                    stack.truncate(depth);
                }
            }
            _ => {}
        }
    }
    pairs.sort_unstable();
    // The strong type before the pair being resolved: read once, left to right, as the pairs come in the order of
    // their opening brackets (those resolved before count, as N0 says), so that a line of pairs costs its length.
    let (mut scanned, mut before) = (0, sos);
    for (open, close) in pairs {
        while scanned < open {
            if let Some(class) = strong(types[scanned]) {
                before = class;
            }
            scanned += 1;
        }
        let mut inside = types[open + 1..close].iter().filter_map(|&class| strong(class));
        let found = if inside.clone().any(|class| class == embedding) {
            Some(embedding)
        } else if let Some(other) = inside.next() {
            Some(if before == other { other } else { embedding })
        } else {
            None
        };
        if let Some(resolved) = found {
            (types[open], types[close]) = (resolved, resolved);
        }
    }
    for class in &mut types {
        if matches!(*class, Class::Open(_) | Class::Close(_)) {
            *class = Class::N;
        }
    }
    // N1, N2: a run of neutrals takes the direction around it when both sides agree (numbers count as R), else the
    // paragraph's.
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
    true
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

    /// Isolated boxes each count for one neutral around them: in an `rtl` block, two left-to-right isolates with a dot
    /// between them, then a Hebrew word (typo-rtl's `<a dir=ltr>English</a> · <a dir=ltr>Français</a> · עברית`), read
    /// right to left as Edge 158 orders them, the first isolate rightmost; as embeddings (no isolates) the dot goes
    /// with them and they stay in their order.
    #[test]
    fn isolates_are_one_neutral_each_in_what_holds_them() {
        use Class::*;
        // English, dot, Français, dot, Hebrew.
        let (classes, embedding) = ([L, N, L, N, R], [2, 1, 2, 1, 1]);
        let order = |isolates: &[u8]| {
            let (mut levels, mut order) = (Vec::new(), Vec::new());
            resolve_isolated(&classes, &embedding, isolates, 1, &mut levels);
            visual_order(&levels, &mut order);
            order
        };
        assert_eq!(order(&[1, 0, 1, 0, 0]), [4, 3, 2, 1, 0]);
        assert_eq!(order(&[0, 0, 0, 0, 0]), [4, 3, 0, 1, 2]);
    }

    /// Hostile lines stay within bounds and cost their length: 100,000 opening brackets never closed (the stack holds
    /// 63, as UAX #9 BD16, then pairing stops), 150,000 pairs with nothing strong in or before them, isolates nested
    /// far past the deepest level (the embeddings refuse them past 125; the resolution takes any count), and a line
    /// of a million characters. Each must end well inside the time a quadratic pass would take (minutes).
    #[test]
    fn hostile_brackets_isolates_and_long_lines_cost_their_length() {
        use Class::*;
        let started = std::time::Instant::now();
        let order = |classes: &[Class], paragraph: u8| {
            let (mut levels, mut order) = (Vec::new(), Vec::new());
            resolve(classes, &vec![paragraph; classes.len()], paragraph, &mut levels);
            visual_order(&levels, &mut order);
            (levels, order)
        };
        // Unclosed opening brackets: all neutral, at the paragraph's level.
        let (levels, _) = order(&vec![Open(0); 100_000], 1);
        assert!(levels.iter().all(|&level| level == 1));
        // Closing brackets with no opening one, then pairs of three kinds interleaved.
        let (levels, _) = order(&vec![Close(1); 100_000], 0);
        assert!(levels.iter().all(|&level| level == 0));
        let pairs: Vec<Class> = (0..150_000u32).flat_map(|i| [Open((i % 3) as u8), Close((i % 3) as u8)]).collect();
        let (levels, _) = order(&pairs, 1);
        assert_eq!(levels.len(), 300_000);
        // Brackets nested past 63: the first 63 pair with the last closing ones, pairing stops there.
        let mut nested = vec![Open(0); 500];
        nested.push(L);
        nested.extend(vec![Close(0); 500]);
        assert_eq!(order(&nested, 1).0.len(), 1001);
        // The embeddings stop at the deepest level: 10,000 isolates opened by characters, then closed.
        let mut embeddings = Embeddings::default();
        let deep = "\u{2067}".repeat(10_000) + "x";
        let (level, _) = embeddings.word(&deep, 0);
        assert!(level <= MAX_DEPTH);
        assert!(embeddings.isolates() <= MAX_DEPTH);
        embeddings.word(&"\u{2069}".repeat(20_000), 0);
        assert_eq!(embeddings.here(0), (0, None));
        // The resolution with isolates nested 200 deep (more than the embeddings ever give), each depth 500 units.
        let depths: Vec<u8> = (0..200u8).flat_map(|depth| vec![depth; 500]).chain((0..200u8).rev()).collect();
        let classes: Vec<Class> = depths.iter().map(|&depth| if depth % 2 == 0 { L } else { R }).collect();
        let embedding: Vec<u8> = depths.iter().map(|&depth| depth.min(MAX_DEPTH)).collect();
        let mut levels = Vec::new();
        resolve_isolated(&classes, &embedding, &depths, 0, &mut levels);
        assert_eq!(levels.len(), depths.len());
        // A line of a million characters, mixed.
        let line: Vec<Class> =
            (0..1_000_000).map(|i| [L, R, En, Cs, En, Et, N, Al, Nsm, Open(0), An, Close(0), Es][i % 13]).collect();
        let (levels, order) = order(&line, 1);
        assert_eq!((levels.len(), order.len()), (1_000_000, 1_000_000));
        assert!(started.elapsed().as_secs() < 60, "took {:?}", started.elapsed());
    }

    /// The bounds hold exactly. Brackets nested 63 deep are paired, 64 deep none is (UAX #9 BD16: the stack holds 63,
    /// then pairing stops for the run): in a left-to-right line, after a Hebrew letter, brackets around another one
    /// take its direction when paired, and the closing ones stay left to right before the Latin letter that follows
    /// them when not. A bracket closed leaves the stack: a second closing one finds no opening one. The embeddings
    /// stop at level 125.
    #[test]
    fn bracket_and_embedding_bounds_are_exact() {
        use Class::*;
        let levels_of = |classes: &[Class]| {
            let mut levels = Vec::new();
            assert!(resolve(classes, &vec![0; classes.len()], 0, &mut levels));
            levels
        };
        for (depth, paired) in [(1, true), (62, true), (63, true), (64, false), (65, false), (500, false)] {
            let mut line = vec![R];
            line.extend(vec![Open(0); depth]);
            line.push(R);
            line.extend(vec![Close(0); depth]);
            line.push(L);
            let levels = levels_of(&line);
            let closing = &levels[depth + 2..2 * depth + 2];
            assert!(closing.iter().all(|&level| level == u8::from(paired)), "{depth} deep: {closing:?}");
        }
        // R ( R ) L ): the pair is right to left; the second closing bracket pairs with nothing and stays with the L.
        assert_eq!(levels_of(&[R, Open(0), R, Close(0), L, Close(0)]), [1, 1, 1, 1, 0, 0]);
        // 200 embeddings, right to left and left to right in turn: the level stops at 125, and 200 pops close them.
        let mut embeddings = Embeddings::default();
        let (level, _) = embeddings.word(&("\u{202B}\u{202A}".repeat(100) + "x"), 0);
        assert_eq!(level, MAX_DEPTH);
        assert_eq!(MAX_DEPTH, 125);
        assert_eq!(BRACKET_STACK, 63);
        embeddings.word(&"\u{202C}".repeat(200), 0);
        assert_eq!(embeddings.here(0), (0, None));
    }

    /// A line resolved character by character reads as Edge 158 draws it (one span per character, in a box wide enough,
    /// the spaces left out of what is compared): the weak rules W1 to W7 and the paired brackets (N0).
    #[test]
    fn characters_are_ordered_as_edge_orders_them() {
        let visual = |text: &str, paragraph: u8| -> String {
            let chars: Vec<char> = text.chars().collect();
            let classes: Vec<Class> = chars.iter().map(|&c| char_class(c)).collect();
            order_of(&classes, paragraph).into_iter().map(|at| chars[at]).filter(|&c| c != ' ').collect()
        };
        for (text, paragraph, edge) in [
            ("abc אבגdef ghi", 0, "abcגבאdefghi"),
            ("אבגdef הוז", 1, "זוהdefגבא"),
            ("٢٨° مشمس", 1, "سمشم°٢٨"),
            ("٢٨° مشمس", 0, "سمشم°٢٨"),
            ("و11% للصحة", 1, "ةحصلل%11و"),
            ("بزيادة 6.2% عن", 1, "نع%6.2ةدايزب"),
            ("الأرض (رمزها: ⊕) هي", 1, "يه)⊕:اهزمر(ضرألا"),
            ("English · Français · עברית", 1, "תירבע·English·Français"),
            ("عام 2027 بإجمالي 84.6 مليار", 1, "رايلم84.6يلامجإب2027ماع"),
            ("version (PDF, 2 pages)?", 1, "?version(PDF,2pages)"),
            ("price 100 ₪ (שקל) end", 0, "price100₪(לקש)end"),
            ("موقع example.com/a?b هنا", 1, "انهexample.com/a?bعقوم"),
            ("التاريخ 25/11/2026 اليوم", 1, "مويلا25/11/2026خيراتلا"),
            ("مرحبا!", 1, "!ابحرم"),
            ("שלום, world!", 0, "םולש,world!"),
        ] {
            assert_eq!(visual(text, paragraph), edge, "{text} in {paragraph}");
        }
    }
}
