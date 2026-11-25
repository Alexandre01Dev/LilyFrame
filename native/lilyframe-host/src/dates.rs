//! Date and time inputs edited as in Edge 158 (Chromium's DateTimeEditElement), as the C# host's
//! `LilyFrameView.Dates`: a press on a field focuses it (elsewhere in the box, the first one); Tab enters the first field,
//! then goes to the picker indicator, then on (Shift+Tab from the indicator back to the first field, from a field out);
//! the left and right arrows move between the fields; digits, letters, the up and down arrows, Backspace and Delete
//! change the focused one (`lilyframe_compiler::dates::DateInput`). The focused field is painted in the system's
//! highlight (#0078D7, its text white), the box has the focus ring (the indicator its own, inside it, when it has the
//! focus). Each change of the element's value is queued for the page's scripts (an input and a change event).

use crate::input::keys;
use crate::view::View;

const HIGHLIGHT_RGBA: u32 = 0x0078D7FF;
const HIGHLIGHT_TEXT_RGBA: u32 = 0xFFFFFFFF;
const INDICATOR: &str = "::-webkit-calendar-picker-indicator";

impl View {
    /// The date input `n` is in (itself or an ancestor), if any.
    fn date_input_of(&self, mut n: Option<usize>) -> Option<usize> {
        while let Some(i) = n {
            if self.page.nodes[i].date_input.is_some() {
                return Some(i);
            }
            n = self.page.nodes[i].parent;
        }
        None
    }

    /// Its picker indicator, when it shows one (not disabled nor read-only).
    pub(crate) fn date_indicator(&self, input: usize) -> Option<usize> {
        self.page.nodes[input].children.iter().copied().find(|&c| self.page.nodes[c].name.as_deref() == Some(INDICATOR) && self.page.nodes[c].image.is_some())
    }

    /// The focus reached or left a date input: its first field highlighted (its indicator when reached backwards).
    pub(crate) fn sync_date_focus(&mut self, backwards: bool) {
        let focused = self.doc.focused().0.filter(|&f| self.page.nodes[f].date_input.is_some());
        if focused == self.date_node {
            return;
        }
        if let Some(old) = self.date_node {
            self.show_date_part(old, self.date_part, false);
            self.date_typing.forget();
            // Its picker goes with the focus.
            if self.date_picker_input() == Some(old) {
                self.close_date_picker();
            }
        }
        self.date_node = focused;
        let Some(n) = focused else { return };
        self.date_part = self.date_pressed_part.take().unwrap_or(if backwards && self.date_indicator(n).is_some() { -1 } else { 0 });
        self.show_date_part(n, self.date_part, true);
    }

    /// Highlights field `part` of `n`, or puts its look back.
    fn show_date_part(&mut self, n: usize, part: i32, on: bool) {
        self.paint_date_part(n, part, on, true);
    }

    /// The highlight on or off, the text's own colour kept first when `save` (not when it is put back after a restyle).
    fn paint_date_part(&mut self, n: usize, part: i32, on: bool, save: bool) {
        if !self.dates_touched.contains(&n) {
            self.dates_touched.push(n);
        }
        if part < 0 {
            return;
        }
        let Some(field) = self.page.nodes[n].date_input.as_ref().and_then(|d| d.fields.get(part as usize)).and_then(|f| f.node) else { return };
        let rgba = if on { HIGHLIGHT_RGBA } else { 0 };
        self.page.nodes[field].style.set_rgba(rgba);
        self.doc.set_background(field, rgba);
        if let Some(leaf) = self.page.nodes[field].children.iter().copied().find(|&c| self.page.nodes[c].text.is_some()) {
            if on && save {
                self.date_text_rgba = self.page.nodes[leaf].text_style.rgba;
            }
            self.page.nodes[leaf].text_style.rgba = if on { HIGHLIGHT_TEXT_RGBA } else { self.date_text_rgba };
            self.doc.text_changed(&self.page, leaf);
        }
    }

    fn move_date_part(&mut self, part: i32) {
        let Some(n) = self.date_node else { return };
        if part == self.date_part {
            return;
        }
        self.show_date_part(n, self.date_part, false);
        self.date_typing.forget();
        self.date_part = part;
        self.show_date_part(n, part, true);
    }

    /// A press in a date input: the field under it focused (its first field elsewhere, its indicator on it). True when
    /// it took the press.
    pub(crate) fn date_press(&mut self, x: f32, y: f32) -> bool {
        let deepest = self.deepest_at(x, y);
        let Some(input) = self.date_input_of(deepest).filter(|&i| !self.page.nodes[i].disabled) else { return false };
        let mut part = 0;
        let mut at = deepest;
        while let Some(n) = at.filter(|&n| n != input) {
            if self.page.nodes[n].name.as_deref() == Some(INDICATOR) && self.page.nodes[n].image.is_some() {
                part = -1;
                break;
            }
            if let Some(i) = self.page.nodes[input].date_input.as_ref().and_then(|d| d.fields.iter().position(|f| f.node == Some(n))) {
                part = i as i32;
                break;
            }
            at = self.page.nodes[n].parent;
        }
        if self.date_node == Some(input) {
            self.move_date_part(part);
        } else {
            self.date_pressed_part = Some(part);
            self.doc.focus(&self.page, Some(input), false);
            self.sync_date_focus(false);
        }
        // A press on the indicator opens the picker (Edge 158).
        if part < 0 {
            self.open_date_picker_for(input);
        }
        true
    }

    /// A character typed into the focused field (a digit, a symbol's letter); true when it took it.
    pub(crate) fn date_text(&mut self, c: char) -> bool {
        let Some(n) = self.date_node else { return false };
        if self.date_part < 0 || (c as u32) < 0x20 {
            return false;
        }
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let now = START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64();
        let part = self.date_part as usize;
        let Some(next) = (match self.page.nodes[n].date_input.as_deref_mut() {
            Some(date) => date.type_into(&mut self.date_typing, part, c, now),
            None => None,
        }) else {
            return false;
        };
        self.date_changed(n);
        let count = self.page.nodes[n].date_input.as_ref().map_or(0, |d| d.fields.len());
        if next && part + 1 < count {
            self.move_date_part(self.date_part + 1);
        }
        true
    }

    /// A key in a focused date input; true when it took it.
    pub(crate) fn date_key(&mut self, key: i32, mods: i32) -> bool {
        use keys::*;
        let Some(n) = self.date_node.filter(|&n| self.doc.focused().0 == Some(n)) else { return false };
        let shift = mods & MOD_SHIFT != 0;
        let count = self.page.nodes[n].date_input.as_ref().map_or(0, |d| d.fields.len()) as i32;
        let part = self.date_part;
        // Alt+Down, F4, Space (and Enter on the indicator) open the picker, as Edge's.
        if key == F4 || key == DOWN && mods & MOD_ALT != 0 || key == SPACE || matches!(key, ENTER | KP_ENTER) && part < 0 {
            self.open_date_picker_for(n);
            self.swallow_text = true;
            return true;
        }
        match key {
            TAB if !shift && part >= 0 && self.date_indicator(n).is_some() => self.move_date_part(-1),
            TAB if shift && part < 0 => self.move_date_part(0),
            TAB => return false,
            LEFT if part > 0 => self.move_date_part(part - 1),
            RIGHT if part >= 0 && part + 1 < count => self.move_date_part(part + 1),
            UP | DOWN if part >= 0 && mods & MOD_ALT == 0 => {
                let year = current_year();
                if let Some(date) = self.page.nodes[n].date_input.as_deref_mut() {
                    date.step(&mut self.date_typing, part as usize, if key == UP { 1 } else { -1 }, year);
                }
                self.date_changed(n);
            }
            BACKSPACE | DELETE if part >= 0 => {
                if let Some(date) = self.page.nodes[n].date_input.as_deref_mut() {
                    date.clear(&mut self.date_typing, part as usize);
                }
                self.date_changed(n);
            }
            // The keys a field takes as characters, and the arrows at an end: nothing else (the page does not scroll).
            LEFT | RIGHT | UP | DOWN | SPACE | HOME | END | PAGE_UP | PAGE_DOWN => {}
            _ => return false,
        }
        true
    }

    /// A field of `n` changed: its text shown again, the element's value, the scripts told.
    pub(crate) fn date_changed(&mut self, n: usize) {
        let Some(date) = self.page.nodes[n].date_input.as_deref() else { return };
        let shown: Vec<(usize, String)> = date.fields.iter().filter_map(|f| f.node.map(|b| (b, f.text()))).collect();
        let value = date.value_of_fields();
        let changed = value != date.value;
        for (b, text) in shown {
            if let Some(leaf) = self.page.nodes[b].children.iter().copied().find(|&c| self.page.nodes[c].text.is_some())
                && self.page.nodes[leaf].text.as_deref() != Some(text.as_str())
            {
                self.page.nodes[leaf].text = Some(text);
                self.doc.text_changed(&self.page, leaf);
            }
        }
        if changed {
            if let Some(date) = self.page.nodes[n].date_input.as_deref_mut() {
                date.value = value.clone();
            }
            self.form_inputs.push((n, value));
        }
    }

    /// The page's states restyled it (live states compile its elements' records again: a date input's fields back to
    /// their compiled text and look): the fields' texts and the focused one's highlight put back.
    pub(crate) fn redo_dates(&mut self) {
        for n in self.dates_touched.clone() {
            let Some(date) = self.page.nodes[n].date_input.as_deref() else { continue };
            let shown: Vec<(usize, String)> = date.fields.iter().filter_map(|f| f.node.map(|b| (b, f.text()))).collect();
            for (b, text) in shown {
                if let Some(leaf) = self.page.nodes[b].children.iter().copied().find(|&c| self.page.nodes[c].text.is_some())
                    && self.page.nodes[leaf].text.as_deref() != Some(text.as_str())
                {
                    self.page.nodes[leaf].text = Some(text);
                    self.doc.text_changed(&self.page, leaf);
                }
            }
        }
        if let Some(n) = self.date_node {
            self.paint_date_part(n, self.date_part, true, false);
        }
    }

    /// The values the user gave controls since the last call (a date input's), for the page's scripts: each an input
    /// and a change event, its value set as by the user.
    pub fn take_form_inputs(&mut self) -> Vec<(usize, String)> {
        std::mem::take(&mut self.form_inputs)
    }

    /// The part of the focused date input that has the focus: a field's index, -1 for its indicator; None when no date
    /// input has it.
    pub fn date_focus(&self) -> Option<(usize, i32)> {
        self.date_node.filter(|&n| self.doc.focused().0 == Some(n)).map(|n| (n, self.date_part))
    }
}

/// This year, from the system's clock (UTC days to a civil year; a field stepped from empty starts there).
fn current_year() -> i32 {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86400) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32
}
