//! The misspelled words of a text field: the host asks the user's checker (FrogLight: macOS's), the view keeps what it
//! found, moves it as the text is edited, and draws it under the text as Chromium does on macOS. Nothing here knows a
//! language. `spellcheck="false"` on the field, or around it, and none of this happens.

use std::ops::Range;

use crate::draw::{DrawList, Rect};
use crate::field::Field;
use crate::page::FieldKind;
use crate::selection::is_word_character;
use crate::view::View;

/// A text longer than this is not checked: each key would send all of it to the checker.
const MOST: usize = 50_000;

/// What the checker found in a field's text.
#[derive(Debug, Clone, Default)]
pub struct Spelling {
    /// The text `words` are places of, in characters.
    text: Vec<char>,
    words: Vec<Range<usize>>,
    /// Whether that text was given to the checker.
    asked: bool,
    /// The caret, and whether the text changed since it last moved alone: a word being typed is not marked yet.
    caret: usize,
    typing: bool,
}

impl Spelling {
    /// The words follow an edit: those before and after it stay, those it touches are to be checked again.
    fn follow(&mut self, value: &[char], caret: usize) {
        if self.text == value {
            self.typing &= caret == self.caret;
            self.caret = caret;
            return;
        }
        let before = self.text.iter().zip(value).take_while(|(a, b)| a == b).count();
        let most = self.text.len().min(value.len()) - before;
        let after = self.text.iter().rev().zip(value.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
        let (end, now) = (self.text.len() - after, value.len() - after);
        let letter = |at: usize| value.get(at).copied().is_some_and(is_word_character);
        self.words.retain_mut(|w| {
            if w.start >= end {
                *w = w.start - end + now..w.end - end + now;
            } else if w.end > before {
                return false;
            }
            // (Not one that letters were typed against.)
            !(w.start > 0 && letter(w.start - 1)) && !letter(w.end)
        });
        self.text = value.to_vec();
        (self.asked, self.typing, self.caret) = (false, true, caret);
    }
}

impl Field {
    /// Whether its words are checked: a text for people to read, that the user may write.
    pub fn checked(&self) -> bool {
        matches!(self.spec.kind, FieldKind::Text | FieldKind::Search | FieldKind::TextArea) && !self.spec.spelling_off && self.editable()
    }

    /// The misspelled words to draw, in characters; the one the caret is typing left out.
    pub fn misspelled(&mut self) -> Vec<Range<usize>> {
        if !self.checked() {
            return Vec::new();
        }
        let (caret, anchor) = (self.caret, self.anchor);
        let Some(s) = self.spelling.as_mut() else { return Vec::new() };
        s.follow(&self.value, caret);
        let typed = s.typing && caret == anchor;
        s.words.iter().filter(|w| !(typed && w.start <= caret && caret <= w.end)).cloned().collect()
    }
}

impl View {
    /// The text of the field the user is in, when its words are to be checked: once for each text it has.
    pub fn text_to_check(&mut self) -> Option<String> {
        if let Some(asked) = self.in_focused_frame(|view| view.text_to_check()) {
            return asked;
        }
        let f = self.editing.and_then(|n| self.fields.get_mut(&n)).filter(|f| f.checked() && f.value.len() <= MOST)?;
        let caret = f.caret;
        let s = f.spelling.get_or_insert_default();
        s.follow(&f.value, caret);
        (!std::mem::replace(&mut s.asked, true)).then(|| f.value.iter().collect())
    }

    /// What the checker found in `text`, in characters: nothing is done with it once the field says something else.
    pub fn misspelled_in(&mut self, text: &str, words: &[Range<usize>]) {
        if self.in_focused_frame(|view| view.misspelled_in(text, words)).is_some() {
            return;
        }
        let Some(f) = self.editing.and_then(|n| self.fields.get_mut(&n)).filter(|f| f.checked()) else { return };
        if !f.value.iter().copied().eq(text.chars()) {
            return;
        }
        let caret = f.caret;
        let s = f.spelling.get_or_insert_default();
        s.follow(&f.value, caret);
        s.asked = true;
        let words: Vec<_> = words.iter().filter(|w| w.start < w.end && w.end <= f.value.len()).cloned().collect();
        if words != s.words {
            s.words = words;
            self.wake_now();
        }
    }

    /// Every field's words are to be checked again (the user taught the checker one).
    pub fn check_again(&mut self) {
        if self.in_focused_frame(|view| view.check_again()).is_some() {
            return;
        }
        for s in self.fields.values_mut().filter_map(|f| f.spelling.as_mut()) {
            s.asked = false;
        }
        self.wake_now();
    }
}

/// The mark under a word from `x`, `width` long, as Chromium's on macOS: dots of 3 pixels, one every 4, those that fit, in
/// the middle; under the baseline by 2, or at the bottom of a small font.
pub(crate) fn mark(list: &mut DrawList, x: f32, width: f32, baseline: f32, descent: f32) {
    const SIZE: f32 = 3.0;
    const EVERY: f32 = 4.0;
    const RED: u32 = 0xFB2D_1DFF;
    // (No more than a wide window's: a field's letters can be as far apart as its page likes.)
    let count = (width / EVERY).floor().clamp(1.0, 4096.0);
    let from = x + (width - (count * EVERY - (EVERY - SIZE))) / 2.0;
    let y = baseline + (descent - SIZE).clamp(0.0, 2.0);
    for i in 0..count as usize {
        list.rect(Rect::new(from + i as f32 * EVERY, y, SIZE, SIZE), RED, SIZE / 2.0, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn the_words_found_follow_the_text_as_it_is_edited() {
        let mut s = Spelling { text: chars("un oiseua et une grenouile"), words: vec![3..9, 17..26], asked: true, ..Default::default() };
        s.follow(&chars("un grand oiseua et une grenouile"), 9);
        assert_eq!(s.words, [9..15, 23..32], "typed before them");
        assert!(!s.asked && s.typing);
        s.follow(&chars("un grand oiseau et une grenouile"), 14);
        assert_eq!(s.words, std::slice::from_ref(&(23..32)), "the one corrected is to be checked again");
        s.follow(&chars("un grand oiseau et une grenouile verte"), 38);
        assert_eq!(s.words, std::slice::from_ref(&(23..32)), "typed after it");
        s.follow(&chars("un grand oiseau et une grenouile verte"), 5);
        assert!(!s.typing, "the caret moved alone");
        s.follow(&[], 0);
        assert!(s.words.is_empty());
    }
}
