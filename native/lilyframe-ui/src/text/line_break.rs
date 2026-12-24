//! Where a line may break between two characters that touch, one of them past ASCII: UAX #14's rules as ICU 78 has them
//! in Chromium 152 (all of `Intl.v8BreakIterator`'s answers over 60,000 strings of 2 to 6 characters of every class),
//! then what `line-break` and `word-break` change of them, read pair by pair from Chromium's own lines.
//!
//! Scripts written without spaces that need a dictionary (Thai, Lao, Khmer, Burmese) are whole words here.

use super::line_class::RUNS;
use super::{LineBreak, TextWrap};

/// UAX #14's classes, those of East Asian width apart (`W`), as the rules on quotes and brackets ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[rustfmt::skip]
pub(super) enum Class {
    /// Letters and symbols (AL, and what is taken as such: AI, SG, XX, the scripts of a dictionary).
    Al, AlW,
    /// An unassigned pictograph: a letter, but a skin tone holds to it.
    Ep,
    Hl, Nu, Id, IdW, Op, OpW, Cl, ClW, Cp,
    /// Straight quotes, opening ones, closing ones.
    Qu, QuI, QuF,
    Ex, ExW, Is, Sy, Pr, PrW, Po, PoW, Hy, Hh, Ba, BaW, Bb, B2, NsW, In, Gl, GlW, Wj, Zwj, Cm, Ri, Eb, EbW, EmW,
    JlW, Jv, Jt, H2W, H3W, Ak, Ap, As, Vf, Vi, Cb,
    /// The dotted circle, a letter an aksara's signs hold to.
    Dc,
    Sp, Zw,
    /// The end of a line of the text.
    Bk,
}

use Class::*;

impl Class {
    /// In the order of `RUNS`.
    #[rustfmt::skip]
    const ALL: [Class; 55] = [
        Al, AlW, Ep, Hl, Nu, Id, IdW, Op, OpW, Cl, ClW, Cp, Qu, QuI, QuF, Ex, ExW, Is, Sy, Pr, PrW, Po, PoW, Hy, Hh, Ba,
        BaW, Bb, B2, NsW, In, Gl, GlW, Wj, Zwj, Cm, Ri, Eb, EbW, EmW, JlW, Jv, Jt, H2W, H3W, Ak, Ap, As, Vf, Vi, Cb, Dc,
        Sp, Zw, Bk,
    ];

    pub(super) fn of(character: char) -> Class {
        let code = character as u32;
        match code {
            0x61..=0x7A | 0x41..=0x5A => return Al,
            0x4E00..=0x9FFF => return IdW,
            // What the host puts for a cluster a font draws as one glyph (`font_shape_clusters`): an emoji of several
            // characters, and the rest of a cluster.
            0x100000..=0x107FFF => return Id,
            0xF8FE | 0x10FFFD => return Cm,
            0xAC00..=0xD7A3 => return if (code - 0xAC00).is_multiple_of(28) { H2W } else { H3W },
            _ => {}
        }
        let run = RUNS.partition_point(|run| run >> 8 <= code);
        Class::ALL[(RUNS[run - 1] & 0xFF) as usize]
    }

    /// Of East Asian width.
    fn wide(self) -> bool {
        matches!(self, AlW | IdW | OpW | ClW | ExW | PrW | PoW | BaW | NsW | GlW | EbW | EmW | JlW | H2W | H3W)
    }

    fn letter(self) -> bool {
        matches!(self, Al | AlW | Ep | Hl | Dc)
    }

    fn ideograph(self) -> bool {
        matches!(self, Id | IdW | Eb | EbW | EmW)
    }

    fn hangul(self) -> bool {
        matches!(self, JlW | Jv | Jt | H2W | H3W)
    }

    fn aksara(self) -> bool {
        matches!(self, Ak | Dc | As)
    }

    /// A sign before or after a number: a currency, a percentage.
    fn sign(self) -> bool {
        matches!(self, Pr | PrW | Po | PoW)
    }

    fn quote(self) -> bool {
        matches!(self, Qu | QuI | QuF)
    }

    fn space(self) -> bool {
        matches!(self, Sp | Zw | Bk)
    }
}

/// The classes of `characters` read away from the break, a mark taken with the character it is on (LB9), or as a letter
/// where it has none (LB10). `before`: from the last character to the first.
struct Bases<I: Iterator<Item = char>> {
    characters: std::iter::Peekable<I>,
    before: bool,
}

impl<I: Iterator<Item = char>> Iterator for Bases<I> {
    type Item = Class;

    fn next(&mut self) -> Option<Class> {
        let marks = |characters: &mut std::iter::Peekable<I>| {
            let mut any = false;
            while characters.next_if(|&c| matches!(Class::of(c), Cm | Zwj)).is_some() {
                any = true;
            }
            any
        };
        if self.before {
            let marked = marks(&mut self.characters);
            return match self.characters.peek().map(|&c| Class::of(c)) {
                Some(class) if !(marked && class.space()) => {
                    self.characters.next();
                    Some(class)
                }
                _ => marked.then_some(Al),
            };
        }
        let class = Class::of(self.characters.next()?);
        match class {
            Cm | Zwj => {
                marks(&mut self.characters);
                Some(Al)
            }
            _ => {
                if !class.space() {
                    marks(&mut self.characters);
                }
                Some(class)
            }
        }
    }
}

/// Whether a line may break between `before` and `after`, two texts that touch and are not empty: at the end of the one,
/// at the start of the other, as the style has it.
pub(super) fn breaks(before: &str, after: &str, wrap: TextWrap) -> bool {
    let (Some(last), Some(next)) = (before.chars().next_back(), after.chars().next()) else { return false };
    if wrap.keeps_all() && holds_whole(before) && holds_whole_start(next) {
        return false;
    }
    // A hyphen that a line starts with holds to the word after it.
    if starts_word(before, last, next, wrap) {
        return false;
    }
    if wrap.breaks_all() && breaks_letters(before, last, next) || breaks_before_dash(before, last, next, wrap) {
        return true;
    }
    allowed(before, after, last, next, wrap.line_break)
}

/// Whether `line-break: loose` breaks before a hyphen or an en dash: after an ideograph or a kana in a CJK language, with `word-break:
/// break-all` in any one, and then after a letter or a digit too; not after Hangul, a sign or a bracket (Edge 159, probed: 845
/// strings of three characters, each way; Chromium 152 for six of them).
fn breaks_before_dash(before: &str, last: char, next: char, wrap: TextWrap) -> bool {
    let (loose, cjk) = (matches!(wrap.line_break, LineBreak::Loose | LineBreak::LooseCjk), wrap.line_break == LineBreak::LooseCjk);
    if !matches!(next, '\u{2010}' | '\u{2013}') || !loose || !cjk && !wrap.breaks_all() {
        return false;
    }
    let class = match Class::of(last) {
        Cm => before.chars().rev().map(Class::of).find(|&class| class != Cm),
        class => Some(class),
    };
    class.is_some_and(|class| matches!(class, Id | IdW) || wrap.breaks_all() && (class.letter() || class == Nu))
}

/// Whether a line breaks before the hyphen that ends `before`, `last`, and `next` is a letter, which it then holds to (UAX #14, LB20a).
fn starts_word(before: &str, last: char, next: char, wrap: TextWrap) -> bool {
    let hyphen = matches!(last, '\u{2010}' | '\u{2013}') || last == '-' && wrap.breaks_all() && !next.is_ascii();
    if !hyphen || !Class::of(next).letter() {
        return false;
    }
    let earlier = &before[..before.len() - last.len_utf8()];
    earlier.chars().next_back().is_some_and(|c| {
        breaks_before_dash(earlier, c, last, wrap) || last == '-' && breaks_letters(earlier, c, last)
    })
}

/// An emoji, or the stand-in of a cluster of them (`Class::of`): what a zero width joiner joins to another (UAX #29, GB11).
pub(super) fn pictograph(c: char) -> bool {
    c >= '\u{A9}'
        && matches!(c as u32,
            0xA9 | 0xAE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x21AA | 0x231A..=0x23FF | 0x24C2 | 0x25AA..=0x25FE
                | 0x2600..=0x27BF | 0x2934..=0x2935 | 0x2B05..=0x2B55 | 0x3030 | 0x303D | 0x3297 | 0x3299
                | 0x1F000..=0x1F1E5 | 0x1F200..=0x1F3FA | 0x1F400..=0x1FAFF | 0x100000..=0x107FFF)
}

/// A letter or a digit for `word-break: keep-all`, but in a script that has a dictionary.
fn holds_whole_start(character: char) -> bool {
    character.is_alphanumeric() && !dictionary(character)
}

/// `holds_whole_start` of the character that ends `before`, under its marks.
fn holds_whole(before: &str) -> bool {
    before.chars().rev().find(|&c| Class::of(c) != Cm).is_some_and(holds_whole_start)
}

/// UAX #14 LB8 to LB31, with what `line-break` changes.
fn allowed(before: &str, after: &str, last: char, next: char, strictness: LineBreak) -> bool {
    let (ends, starts) = (Class::of(last), Class::of(next));
    if starts.space() {
        return false;
    }
    if ends == Zw {
        return true;
    }
    if ends == Zwj || matches!(starts, Cm | Zwj) && ends != Sp {
        return false;
    }
    let mut back = Bases { characters: before.chars().rev().peekable(), before: true };
    let mut ahead = Bases { characters: after.chars().peekable(), before: false };
    let (Some(mut a), Some(mut b)) = (back.next(), ahead.next()) else { return false };
    if strictness != LineBreak::Auto {
        match tailored(last, next, &mut a, &mut b, strictness) {
            Some(breaks) => return breaks,
            None => {}
        }
    }
    let previous = back.next();
    let following = ahead.next();
    match (a, b) {
        (Zw, _) => return true,
        // LB11 to LB14: joiners, no-break spaces, what closes, what opens.
        (Wj | Gl | GlW, _) | (_, Wj) => return false,
        (_, Gl | GlW) => return matches!(a, Ba | BaW | Hy | Hh | Sp),
        (_, Cl | ClW | Cp | Ex | ExW | Sy | Is) | (Op | OpW, _) => return false,
        _ => {}
    }
    // LB15a: an opening quote that opens; LB15b: a closing one that closes.
    if a == QuI && previous.is_none_or(|p| p.quote() || p.space() || matches!(p, Op | OpW | Gl | GlW)) {
        return false;
    }
    let closes = |n: Class| n.quote() || n.space() || matches!(n, Gl | GlW | Wj | Cl | ClW | Cp | Ex | ExW | Is | Sy);
    if b == QuF && following.is_none_or(closes) || a == B2 && b == B2 {
        return false;
    }
    if a == Sp {
        return true;
    }
    // LB19 and LB19a: quotes hold to what they are on, but between two characters of East Asian width.
    let wide = |class: Option<Class>| class.is_some_and(Class::wide);
    if matches!(b, Qu | QuF)
        || matches!(a, Qu | QuI)
        || b == QuI && !(a.wide() && wide(following))
        || a == QuF && !(b.wide() && wide(previous))
    {
        return false;
    }
    if a == Cb || b == Cb {
        return true;
    }
    // LB20a and LB21: a hyphen that starts a word holds to it; none before a hyphen or a non-starter.
    let hyphen = matches!(a, Hy | Hh);
    if hyphen && b.letter() && previous.is_none_or(|p| p.space() || matches!(p, Cb | Gl | GlW)) {
        return false;
    }
    if matches!(b, Ba | BaW | Hh | Hy | NsW | In) || a == Bb || hyphen && previous == Some(Hl) && b != Hl || a == Sy && b == Hl {
        return false;
    }
    // LB23 to LB25: words, numbers and their signs.
    if a.letter() && b == Nu || a == Nu && b.letter() {
        return false;
    }
    if matches!(a, Pr | PrW) && (b.ideograph() || b.hangul()) || (a.ideograph() || a.hangul()) && matches!(b, Po | PoW) {
        return false;
    }
    if a.sign() && b.letter() || a.letter() && b.sign() {
        return false;
    }
    let number = |skip: usize| {
        let mut classes = Bases { characters: before.chars().rev().peekable(), before: true }.skip(skip);
        classes.find(|class| !matches!(class, Sy | Is)) == Some(Nu)
    };
    if b.sign() && (number(0) || matches!(a, Cl | ClW | Cp) && number(1)) {
        return false;
    }
    if a.sign()
        && (b == Nu
            || matches!(b, Op | OpW) && (following == Some(Nu) || following == Some(Is) && ahead.next() == Some(Nu)))
    {
        return false;
    }
    if b == Nu && (matches!(a, Hy | Is) || number(0)) {
        return false;
    }
    match (a, b) {
        // LB26: a Hangul syllable's letters.
        (JlW, JlW | Jv | H2W | H3W) | (Jv | H2W, Jv | Jt) | (Jt | H3W, Jt) => return false,
        // LB29 and LB30.
        (Is, _) if b.letter() => return false,
        (_, Op) if a.letter() || a == Nu => return false,
        (Cp, _) if b.letter() || b == Nu => return false,
        // LB30a: flags are pairs.
        (Ri, Ri) => {
            let count = Bases { characters: before.chars().rev().peekable(), before: true }.take_while(|&c| c == Ri).count();
            return count % 2 == 0;
        }
        (Eb | EbW | Ep, EmW) => return false,
        _ => {}
    }
    // LB28 and LB28a: words, and the aksaras of Brahmic scripts.
    !(a.letter() && b.letter()
        || a == Ap && b.aksara()
        || a.aksara() && matches!(b, Vf | Vi)
        || a == Vi && previous.is_some_and(Class::aksara) && matches!(b, Ak | Dc)
        || a.aksara() && b.aksara() && following == Some(Vf))
}

/// What a `line-break` changes: the classes of the characters around the break, or its answer. The Chinese, Japanese and
/// Korean rules (`LooseCjk`, `NormalCjk`) are those of a text in one of these languages.
fn tailored(last: char, next: char, a: &mut Class, b: &mut Class, strictness: LineBreak) -> Option<bool> {
    let loose = matches!(strictness, LineBreak::Loose | LineBreak::LooseCjk);
    let cjk = matches!(strictness, LineBreak::LooseCjk | LineBreak::NormalCjk);
    if strictness == LineBreak::Strict {
        for (character, class) in [(last, &mut *a), (next, &mut *b)] {
            if small_kana(character) {
                *class = NsW;
            }
        }
    }
    if cjk {
        for class in [&mut *a, &mut *b] {
            match class {
                QuI => *class = Op,
                QuF => *class = Cl,
                _ => {}
            }
        }
        // What starts no line of its own but here: the wave dash and the double hyphen.
        if matches!(next, '\u{301C}' | '\u{30A0}') {
            *b = Ak;
        }
    }
    if loose {
        // (Two exclamation marks in one have the class of an ellipsis here: they are a non-starter.)
        if *a == In && *b == In && last != '\u{203C}' && next != '\u{203C}' {
            return Some(true);
        }
        if iterates(next) {
            *b = Ak;
        }
    }
    if strictness == LineBreak::LooseCjk {
        // Centred punctuation, fullwidth marks, double exclamations.
        if matches!(next as u32, 0x30FB | 0xFF1A | 0xFF1B | 0xFF65 | 0xFF01 | 0xFF1F | 0x203C | 0x2047..=0x2049) {
            *b = Ak;
        }
        let han = matches!(a, Id | IdW);
        if han && *b == Hh {
            return Some(true);
        }
        // Postfixes after an ideograph, prefixes around letters.
        if postfix(next) && (a.ideograph() || a.hangul() || *a == Nu && next != '\u{B0}') || prefix(next) && a.letter() {
            return Some(true);
        }
        if prefix(last) {
            *a = NsW;
        } else if matches!(last, '\u{A4}' | '\u{B1}') {
            *a = Po;
        }
    }
    None
}

/// The iteration marks, which `line-break: loose` lets start a line (CSS Text 3 §5.3).
fn iterates(c: char) -> bool {
    matches!(c, '\u{3005}' | '\u{303B}' | '\u{309D}' | '\u{309E}' | '\u{30FD}' | '\u{30FE}')
}

/// The small kana and the prolonged sound marks (UAX #14 class CJ), which `line-break: strict` keeps from a line's start.
fn small_kana(c: char) -> bool {
    matches!(c as u32,
        0x3041 | 0x3043 | 0x3045 | 0x3047 | 0x3049 | 0x3063 | 0x3083 | 0x3085 | 0x3087 | 0x308E | 0x3095 | 0x3096
            | 0x30A1 | 0x30A3 | 0x30A5 | 0x30A7 | 0x30A9 | 0x30C3 | 0x30E3 | 0x30E5 | 0x30E7 | 0x30EE | 0x30F5 | 0x30F6
            | 0x30FC
            | 0x31F0..=0x31FF
            | 0xFF67..=0xFF70)
}

/// The postfixes a loose line may start with, after an ideograph: degrees, percentages.
fn postfix(c: char) -> bool {
    matches!(c as u32, 0xB0 | 0x2030 | 0x2032 | 0x2033 | 0x2035 | 0x2103 | 0x2109 | 0xFE6A | 0xFF05 | 0xFFE0)
}

/// The prefixes a loose line may end or start with: the euro and numero signs, the fullwidth currencies.
fn prefix(c: char) -> bool {
    matches!(c as u32, 0x20AC | 0x2116 | 0xFE69 | 0xFF04 | 0xFFE1 | 0xFFE5 | 0xFFE6)
}

/// The scripts whose words only a dictionary tells (UAX #14 class SA).
fn dictionary(c: char) -> bool {
    c >= '\u{E01}'
        && matches!(c as u32,
            0xE01..=0xE4E | 0xE81..=0xEDF | 0x1000..=0x103F | 0x1050..=0x108F | 0x109A..=0x109F | 0x1780..=0x17DD
                | 0x1950..=0x19DF | 0x1A20..=0x1AAD | 0xA9E0..=0xA9EF | 0xA9FA..=0xA9FE | 0xAA60..=0xAADF
                | 0x11700..=0x1173F)
}

/// Whether a character is never apart from the one before it: a combining mark, a variation selector, a joiner, a skin
/// tone. (The marks of the scripts of a dictionary have the class of their letters.)
pub(super) fn holds_on(c: char) -> bool {
    match Class::of(c) {
        Cm | Zwj | EmW => !matches!(c as u32, 0x200B..=0x200C | 0x200E..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F),
        _ => {
            c >= '\u{E01}'
                && matches!(c as u32,
                    0xE31 | 0xE33..=0xE3A | 0xE47..=0xE4E | 0xEB1 | 0xEB3..=0xEBC | 0xEC8..=0xECE | 0x102B..=0x103E
                        | 0x1056..=0x1059 | 0x105E..=0x1060 | 0x1062..=0x1064 | 0x1067..=0x106D | 0x1071..=0x1074
                        | 0x1082..=0x108D | 0x109A..=0x109D | 0x17B4..=0x17D3 | 0x17DD | 0x19B0..=0x19C0 | 0x19C8..=0x19C9
                        | 0x1A55..=0x1A7C)
        }
    }
}

/// Whether `word-break: break-all` breaks after `before`'s `last` character: Chromium's `kBreakAllLineBreakClassTable`,
/// where letters, digits and symbols are ideographs, not punctuation (`aa.a` breaks after its first letter only).
pub(super) fn breaks_letters(before: &str, last: char, next: char) -> bool {
    // (A plus is a letter there.)
    let of = |c: char| if c == '+' { Al } else { Class::of(c) };
    let a = match of(last) {
        Cm => match before.chars().rev().map(of).find(|&class| class != Cm) {
            Some(class) => class,
            // (Marks on no letter.)
            None => return false,
        },
        class => class,
    };
    let b = of(next);
    let complex = dictionary(next);
    let word = b.letter() && !complex || b == Nu;
    let dash = matches!(next, '-' | '|');
    let prefix = matches!(b, Pr | PrW);
    match a {
        Al | AlW | Ep | Dc | Hl | Nu | Ba => word || complex || dash || prefix || matches!(b, Op | OpW),
        Cl | Cp => word || complex || dash || prefix,
        Sy => word || complex || dash || prefix || matches!(b, Op | OpW),
        Ex => word || dash || prefix || matches!(b, Po | PoW),
        Is => word || dash,
        Po | PoW => word || dash || prefix || matches!(b, Po | PoW),
        Pr | PrW => matches!(b, Po | PoW),
        Hy => b == Nu,
        ClW | ExW | BaW => dash,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{WordBreak, breaks_after, breaks_touching};
    use super::*;

    const CHROMIUM: &str = include_str!("line_break_chromium.txt");

    fn character(hexadecimal: &str) -> char {
        char::from_u32(u32::from_str_radix(hexadecimal, 16).unwrap()).unwrap()
    }

    /// 1,500 texts of 2 to 6 characters of every class.
    #[test]
    fn texts_break_where_chromium_breaks_them() {
        let mut wrong = Vec::new();
        for line in CHROMIUM.lines().filter_map(|line| line.strip_prefix("T ")) {
            let (text, expected) = line.split_once(' ').unwrap();
            let characters: Vec<char> = text.split(',').map(character).collect();
            for (at, expected) in expected.chars().enumerate() {
                let before: String = characters[..=at].iter().collect();
                let after: String = characters[at + 1..].iter().collect();
                if breaks(&before, &after, TextWrap::NORMAL) != (expected == '1') {
                    wrong.push(format!("{text} after {at}: {expected}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {:?}", wrong.len(), &wrong[..wrong.len().min(20)]);
    }

    /// Each pair of 50 characters under each style.
    #[test]
    fn pairs_break_as_the_style_has_it() {
        let followers: Vec<char> =
            CHROMIUM.lines().find_map(|line| line.strip_prefix("C ")).unwrap().split(',').map(character).collect();
        let mut wrong = Vec::new();
        for line in CHROMIUM.lines().filter_map(|line| line.strip_prefix("P ")) {
            let mut parts = line.split(' ');
            let (style, first, row) = (parts.next().unwrap(), character(parts.next().unwrap()), parts.next().unwrap());
            let (line_break, word_break) = match style {
                "normal" => (LineBreak::Auto, WordBreak::Normal),
                "breakall" => (LineBreak::Auto, WordBreak::BreakAll),
                "keepall" => (LineBreak::Auto, WordBreak::KeepAll),
                "strict" => (LineBreak::Strict, WordBreak::Normal),
                "normalcj" => (LineBreak::NormalCjk, WordBreak::Normal),
                "loosecj" => (LineBreak::LooseCjk, WordBreak::Normal),
                "loose" => (LineBreak::Loose, WordBreak::Normal),
                _ => panic!("{style}"),
            };
            let wrap = TextWrap { line_break, word_break, ..TextWrap::NORMAL };
            for (&next, expected) in followers.iter().zip(row.chars()) {
                let found = breaks_after(None, first, next)
                    || breaks_touching(&first.to_string(), &next.to_string(), first, next, wrap);
                // (Before an ellipsis, `loose` goes by what is before it too.)
                if found != (expected == '1') && (style, first, next) != ("loosecj", '‼', '…') {
                    wrong.push(format!("{style} {first:?} {next:?} {expected}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {:?}", wrong.len(), &wrong[..wrong.len().min(60)]);
    }
}
