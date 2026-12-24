//! Where a justified line takes the room it fills (CSS Text 3 §6.4), as Blink's `ShapeResultSpacing`.
use super::{ideographs, ignorable};

/// CSS `text-justify`, and how a ruby's lines take theirs (`ruby-align`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextJustify {
    /// After each space, and before and after each character of Chinese or Japanese.
    #[default]
    Auto,
    /// Nowhere.
    None,
    /// After each space.
    InterWord,
    /// Between all characters, but in the scripts whose letters join.
    InterCharacter,
    /// `ruby-align: space-between`, as `Auto` whatever the line's alignment: centered with nowhere to take it.
    RubyBetween,
    /// `ruby-align: space-around`, as `RubyBetween` with half as much at each end.
    RubyAround,
}

/// A justified line's shares, met character after character: never one at its start or at its end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shares {
    justify: TextJustify,
    /// The last thing met has a share after it (the line's start needs none).
    after: bool,
    met: usize,
    /// The shares there are, and the room each takes: none while they are counted.
    given: usize,
    room: f64,
    /// Those met before the last tab: none of them takes room, a tab goes to its stop (Chromium 152).
    tabbed: usize,
}

impl Shares {
    pub(crate) fn count(justify: TextJustify) -> Shares {
        Shares { justify, after: true, met: 0, given: 0, room: 0.0, tabbed: 0 }
    }

    /// `room` for each of the shares the line was `counted` to have.
    pub(crate) fn give(counted: Shares, room: f64) -> Shares {
        Shares { given: counted.met(), room, tabbed: counted.tabbed, ..Shares::count(counted.justify) }
    }

    /// What follows is in a text of `justify`; a ruby's lines share as the ruby says.
    pub(crate) fn of(&mut self, justify: TextJustify) {
        if !matches!(self.justify, TextJustify::RubyBetween | TextJustify::RubyAround) {
            self.justify = justify;
        }
    }

    /// The space met last holds a tab.
    pub(crate) fn tab(&mut self) {
        if self.given == 0 {
            self.tabbed = self.met;
        }
    }

    /// The shares met: the one after the last thing is past the line's end.
    pub(crate) fn met(&self) -> usize {
        (self.met - self.tabbed).saturating_sub(usize::from(self.after && self.met > 0))
    }

    /// The room of all its shares.
    pub(crate) fn room(&self) -> f64 {
        self.given as f64 * self.room
    }

    fn take(&mut self) -> f64 {
        self.met += 1;
        self.after = true;
        if (self.tabbed + 1..=self.tabbed + self.given).contains(&self.met) { self.room } else { 0.0 }
    }

    /// The room before a cluster that starts with `character`, and after it.
    pub(crate) fn cluster(&mut self, character: char) -> (f64, f64) {
        if self.justify != TextJustify::None && matches!(character, ' ' | '\u{A0}' | '\t' | '\n') {
            return (0.0, self.take());
        }
        if ignorable(character) {
            return (0.0, 0.0);
        }
        let stretches = match self.justify {
            TextJustify::None | TextJustify::InterWord => false,
            TextJustify::InterCharacter => !cursive(character),
            TextJustify::Auto | TextJustify::RubyBetween | TextJustify::RubyAround => ideograph(character),
        };
        if !stretches {
            self.after = false;
            return (0.0, 0.0);
        }
        let before = if self.after { 0.0 } else { self.take() };
        (before, self.take())
    }

    /// Something that is no text: an image, an inline-block.
    pub(crate) fn other(&mut self) {
        self.after = false;
    }
}

/// Whether a line of `text` takes room elsewhere than at the spaces that part its words.
pub(crate) fn stretches(justify: TextJustify, text: &str) -> bool {
    match justify {
        TextJustify::None => false,
        TextJustify::InterCharacter | TextJustify::RubyBetween | TextJustify::RubyAround => true,
        TextJustify::InterWord => text.contains('\u{A0}'),
        TextJustify::Auto => !text.is_ascii() && text.chars().any(|c| c == '\u{A0}' || ideograph(c)),
    }
}

/// The scripts whose letters join (Arabic, Syriac, N'Ko, Mandaic, Mongolian, Phags-pa, Manichaean, Psalter Pahlavi,
/// Hanifi Rohingya, Sogdian, Adlam).
pub(super) fn cursive(c: char) -> bool {
    c >= '\u{600}'
        && matches!(c as u32,
            0x600..=0x74F | 0x750..=0x77F | 0x7C0..=0x7FF | 0x840..=0x86F | 0x870..=0x8FF | 0x1800..=0x18AF
                | 0xA840..=0xA87F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE | 0x10AC0..=0x10AFF | 0x10B80..=0x10BAF
                | 0x10D00..=0x10D3F | 0x10F30..=0x10F6F | 0x11660..=0x1167F | 0x1E900..=0x1E95F)
}

/// Whether room goes on both sides of a character: Blink's `Character::IsCJKIdeographOrSymbol`, each one measured in
/// Chromium 152 (`ideographs.rs`).
pub(crate) fn ideograph(c: char) -> bool {
    let c = c as u32;
    c >= ideographs::RUNS[0].0 && {
        let at = ideographs::RUNS.partition_point(|&(_, last)| last < c);
        ideographs::RUNS.get(at).is_some_and(|&(first, _)| first <= c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shares of a line, as Chromium 152 stretches it: before and after each cluster.
    fn shares(justify: TextJustify, text: &str) -> (usize, String) {
        let mut counted = Shares::count(justify);
        for c in text.chars() {
            counted.cluster(c);
        }
        let mut given = Shares::give(counted, 1.0);
        let mut out = String::new();
        for c in text.chars() {
            let (before, after) = given.cluster(c);
            out.push_str(if before > 0.0 { "|" } else { "" });
            out.push(c);
            out.push_str(if after > 0.0 { "|" } else { "" });
        }
        (counted.met(), out)
    }

    #[test]
    fn a_line_takes_room_after_its_spaces_and_around_its_ideographs() {
        use TextJustify::*;
        for (justify, text, expected) in [
            (Auto, "水水水", "水|水|水"),
            (Auto, "a水a", "a|水|a"),
            (Auto, "a 水 a", "a |水| |a"),
            (Auto, "a b", "a |b"),
            (Auto, "a\u{A0}b", "a\u{A0}|b"),
            (Auto, "ab", "ab"),
            (Auto, "가각간", "가각간"),
            (Auto, "水\u{200B}水", "水|\u{200B}水"),
            (InterWord, "水水 水", "水水 |水"),
            (InterCharacter, "ab c", "a|b| |c"),
            (InterCharacter, "aبa", "a|ب|a"),
            (None, "a b水水", "a b水水"),
        ] {
            assert_eq!(shares(justify, text).1, expected, "{justify:?} {text}");
        }
        assert_eq!(shares(Auto, "水").0, 0);
        assert!(stretches(Auto, "aé水") && !stretches(Auto, "aé b") && stretches(InterWord, "a\u{A0}b") && !stretches(None, "水"));
    }
}
