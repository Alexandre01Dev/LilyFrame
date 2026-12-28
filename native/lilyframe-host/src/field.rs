//! A form field edited as browsers edit them (the C# host's LilyField): its value, caret and selection, typing,
//! deleting by character and word, moving by line, undo and redo (a run of typing undone at once), maxlength,
//! read-only and disabled, a password shown as bullets.

use crate::page::{FieldKind, FieldSpec};
use crate::selection::is_word_character;

#[derive(Debug, Clone)]
pub struct Field {
    pub spec: FieldSpec,
    pub value: Vec<char>,
    pub caret: usize,
    pub anchor: usize,
    undo: Vec<(Vec<char>, usize, usize)>,
    redo: Vec<(Vec<char>, usize, usize)>,
    typing: bool,
    /// Set by every edit; the host clears it once it has shown the new value.
    pub changed: bool,
    /// What the user's checker found in it (spelling.rs).
    pub(crate) spelling: Option<Box<crate::spelling::Spelling>>,
}

fn clean(kind: FieldKind, text: &str) -> Vec<char> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n");
    if kind == FieldKind::TextArea { t.chars().collect() } else { t.chars().filter(|&c| c != '\n').collect() }
}

impl Field {
    pub fn new(spec: FieldSpec) -> Self {
        let value = clean(spec.kind, &spec.value);
        let n = value.len();
        Self { spec, value, caret: n, anchor: n, undo: Vec::new(), redo: Vec::new(), typing: false, changed: false, spelling: None }
    }

    pub fn multiline(&self) -> bool {
        self.spec.kind == FieldKind::TextArea
    }

    pub fn editable(&self) -> bool {
        !self.spec.read_only && !self.spec.disabled
    }

    pub fn selection(&self) -> (usize, usize) {
        (self.anchor.min(self.caret), self.anchor.max(self.caret))
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.caret
    }

    pub fn selected_text(&self) -> String {
        let (a, b) = self.selection();
        self.value[a..b].iter().collect()
    }

    /// The character at `units` UTF-16 units of the value, as the DOM counts.
    pub fn rank(&self, units: usize) -> usize {
        let mut left = units;
        self.value.iter().take_while(|c| left >= c.len_utf16() && { left -= c.len_utf16(); true }).count()
    }

    pub fn value_string(&self) -> String {
        self.value.iter().collect()
    }

    pub fn shows_placeholder(&self) -> bool {
        self.value.is_empty()
    }

    /// What the field's text leaf shows: the placeholder (its Arabic letters in their contextual forms, as the compiler
    /// writes it: `lilyframe_compiler::node::Field::shown`), bullets for a password, or the value.
    pub fn shown(&self) -> String {
        use lilyframe_compiler::node::LAST_LINE;
        if self.value.is_empty() {
            if self.multiline() && self.spec.placeholder.is_empty() {
                return LAST_LINE.into();
            }
            lilyframe_compiler::arabic::shape(&self.spec.placeholder).into_owned()
        } else if self.spec.kind == FieldKind::Password {
            "\u{2022}".repeat(self.value.len())
        } else {
            self.value_string() + if self.multiline() && self.value.last() == Some(&'\n') { LAST_LINE } else { "" }
        }
    }

    pub fn set_value(&mut self, value: &str) {
        self.value = clean(self.spec.kind, value);
        self.caret = self.value.len();
        self.anchor = self.caret;
        self.changed = true;
    }

    pub fn insert(&mut self, text: &str) -> bool {
        self.replace(text, false)
    }

    pub fn type_text(&mut self, text: &str) -> bool {
        self.replace(text, true)
    }

    fn replace(&mut self, text: &str, typing: bool) -> bool {
        if !self.editable() {
            return false;
        }
        let mut text = clean(self.spec.kind, text);
        let (start, end) = self.selection();
        if self.spec.max_length >= 0 {
            let room = (self.spec.max_length as isize - (self.value.len() - (end - start)) as isize).max(0) as usize;
            text.truncate(room.min(text.len()));
        }
        if text.is_empty() && start == end {
            return false;
        }
        self.record(typing);
        let n = text.len();
        self.value.splice(start..end, text);
        self.caret = start + n;
        self.anchor = self.caret;
        self.changed = true;
        true
    }

    fn record(&mut self, typing: bool) {
        if !(typing && self.typing) {
            self.undo.push((self.value.clone(), self.caret, self.anchor));
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.typing = typing;
    }

    pub fn undo(&mut self) -> bool {
        self.step(true)
    }

    pub fn redo(&mut self) -> bool {
        self.step(false)
    }

    fn step(&mut self, undo: bool) -> bool {
        if !self.editable() {
            return false;
        }
        let state = (self.value.clone(), self.caret, self.anchor);
        let (from, to) = if undo { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(previous) = from.pop() else { return false };
        to.push(state);
        (self.value, self.caret, self.anchor) = previous;
        self.typing = false;
        self.changed = true;
        true
    }

    pub fn backspace(&mut self, word: bool) -> bool {
        if !self.editable() {
            return false;
        }
        if !self.has_selection() {
            if self.caret == 0 {
                return false;
            }
            self.anchor = if word { self.word_start_before(self.caret) } else { self.caret - 1 };
        }
        self.insert("")
    }

    pub fn delete(&mut self, word: bool) -> bool {
        if !self.editable() {
            return false;
        }
        if !self.has_selection() {
            if self.caret == self.value.len() {
                return false;
            }
            self.anchor = if word { self.word_end_after(self.caret) } else { self.caret + 1 };
        }
        self.insert("")
    }

    pub fn move_to(&mut self, index: usize, extend: bool) {
        self.caret = index.min(self.value.len());
        if !extend {
            self.anchor = self.caret;
        }
        self.typing = false;
    }

    pub fn move_by(&mut self, direction: i32, word: bool, extend: bool) {
        if self.has_selection() && !extend && !word {
            let (a, b) = self.selection();
            self.move_to(if direction < 0 { a } else { b }, false);
            return;
        }
        let to = if direction < 0 {
            if word { self.word_start_before(self.caret) } else { self.caret.saturating_sub(1) }
        } else if word {
            self.word_end_after(self.caret)
        } else {
            (self.caret + 1).min(self.value.len())
        };
        self.move_to(to, extend);
    }

    pub fn move_to_line_edge(&mut self, direction: i32, extend: bool) {
        if !self.multiline() {
            self.move_to(if direction < 0 { 0 } else { self.value.len() }, extend);
            return;
        }
        let start =
            if self.caret == 0 { 0 } else { self.value[..self.caret].iter().rposition(|&c| c == '\n').map_or(0, |p| p + 1) };
        let end = self.value[self.caret..].iter().position(|&c| c == '\n').map(|p| p + self.caret);
        self.move_to(if direction < 0 { start } else { end.unwrap_or(self.value.len()) }, extend);
    }

    pub fn move_to_edge(&mut self, direction: i32, extend: bool) {
        self.move_to(if direction < 0 { 0 } else { self.value.len() }, extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.value.len();
        self.typing = false;
    }

    pub fn select_word(&mut self, index: usize) {
        if self.value.is_empty() {
            return;
        }
        let i = index.min(self.value.len() - 1);
        let class = |c: char| {
            if is_word_character(c) {
                0
            } else if c.is_whitespace() {
                1
            } else {
                2
            }
        };
        let kind = class(self.value[i]);
        let (mut from, mut to) = (i, i + 1);
        while from > 0 && class(self.value[from - 1]) == kind {
            from -= 1;
        }
        while to < self.value.len() && class(self.value[to]) == kind {
            to += 1;
        }
        self.anchor = from;
        self.caret = to;
    }

    pub fn select_line(&mut self, index: usize) {
        if !self.multiline() {
            self.select_all();
            return;
        }
        let i = index.min(self.value.len());
        let start = if i == 0 { 0 } else { self.value[..i].iter().rposition(|&c| c == '\n').map_or(0, |p| p + 1) };
        let end = self.value[i..].iter().position(|&c| c == '\n').map(|p| p + i).unwrap_or(self.value.len());
        self.anchor = start;
        self.caret = end;
    }

    fn word_start_before(&self, mut i: usize) -> usize {
        while i > 0 && !is_word_character(self.value[i - 1]) {
            i -= 1;
        }
        while i > 0 && is_word_character(self.value[i - 1]) {
            i -= 1;
        }
        i
    }

    fn word_end_after(&self, mut i: usize) -> usize {
        while i < self.value.len() && is_word_character(self.value[i]) {
            i += 1;
        }
        while i < self.value.len() && !is_word_character(self.value[i]) {
            i += 1;
        }
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(kind: FieldKind, value: &str) -> Field {
        Field::new(FieldSpec {
            kind,
            value: value.into(),
            placeholder: "hint".into(),
            name: String::new(),
            read_only: false,
            disabled: false,
            native_look: true,
            spelling_off: false,
            max_length: -1,
            value_rgba: 0,
            placeholder_rgba: 0,
            caret_rgba: 0,
            focus: None,
            leaf: None,
        })
    }

    /// An Arabic placeholder is shown in its contextual forms (beh initial, hah medial, theh final), as the compiler
    /// writes the leaf; a typed value is shown as typed.
    #[test]
    fn an_arabic_placeholder_is_shown_in_its_contextual_forms() {
        let mut f = field(FieldKind::Text, "");
        f.spec.placeholder = "\u{628}\u{62D}\u{62B}".into();
        assert_eq!(f.shown(), "\u{FE91}\u{FEA4}\u{FE9A}");
        f.type_text("\u{628}\u{62D}\u{62B}");
        assert_eq!(f.shown(), "\u{628}\u{62D}\u{62B}");
    }

    #[test]
    fn typing_is_undone_at_once() {
        let mut f = field(FieldKind::Text, "");
        assert_eq!(f.shown(), "hint");
        for c in ["a", "b", "c"] {
            f.type_text(c);
        }
        assert_eq!(f.value_string(), "abc");
        f.backspace(false);
        assert_eq!(f.value_string(), "ab");
        f.undo();
        assert_eq!(f.value_string(), "abc");
        f.undo();
        assert_eq!(f.value_string(), "");
        f.redo();
        assert_eq!(f.value_string(), "abc");
    }

    #[test]
    fn words_lines_and_limits() {
        let mut f = field(FieldKind::Text, "hello big world");
        f.backspace(true);
        assert_eq!(f.value_string(), "hello big ");
        f.move_by(-1, true, false);
        assert_eq!(f.caret, 6);
        f.select_word(1);
        assert_eq!(f.selected_text(), "hello");
        let mut area = field(FieldKind::TextArea, "one\ntwo");
        area.move_to(5, false);
        area.move_to_line_edge(-1, true);
        assert_eq!(area.selection(), (4, 5));
        let mut short = field(FieldKind::Text, "");
        short.spec.max_length = 3;
        short.insert("abcdef");
        assert_eq!(short.value_string(), "abc");
        let mut p = field(FieldKind::Password, "pw");
        assert_eq!(p.shown(), "\u{2022}\u{2022}");
        p.spec.read_only = true;
        assert!(!p.type_text("x"));
        let single = field(FieldKind::Text, "a\nb");
        assert_eq!(single.value_string(), "ab");
    }
}
