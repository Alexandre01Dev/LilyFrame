//! For hosts that shape a complete UTF-16 sequence themselves (Android Paint).
//! Preserve both character offsets and UTF-16 offsets, as the engine's clusters do.
//! A view and its callbacks run on one thread. Never reuse a stand-in while that
//! thread can still draw an older document or hold a glyph in its cache.

use std::{cell::RefCell, collections::HashMap};

thread_local! {
    static TABLE: RefCell<Option<Table>> = const { RefCell::new(None) };
}

const MAX_SEQUENCES: usize = 4096;
const MAX_UNITS: usize = 64;
const BMP: u32 = 0xE800;
const WIDE: u32 = 0x100000;
const CONTINUE: u32 = 0xF8FE;
const WIDE_CONTINUE: u32 = 0x10FFFD;

#[derive(Default)]
struct Table {
    faces: HashMap<String, Face>,
    sequences: Vec<Sequence>,
}

struct Face {
    id: usize,
    tokens: HashMap<String, char>,
}

struct Sequence {
    face: usize,
    token: char,
    units: Box<[u16]>,
}

pub(crate) fn enable() {
    TABLE.with_borrow_mut(|table| { table.get_or_insert_with(Table::default); });
}

pub(crate) fn enabled() -> bool {
    TABLE.with_borrow(Option::is_some)
}

impl Table {
    fn intern(&mut self, file: &str, text: &str, first: char) -> Option<char> {
        if let Some(&known) = self.faces.get(file).and_then(|face| face.tokens.get(text)) {
            return Some(known);
        }
        let index = self.sequences.len();
        if index >= MAX_SEQUENCES || file.len() > 4096 || (self.faces.len() >= 128 && !self.faces.contains_key(file)) {
            return None;
        }
        let base = if first.len_utf16() == 1 { BMP } else { WIDE };
        let code = char::from_u32(base + index as u32)?;
        let units: Vec<u16> = text.encode_utf16().collect();
        if units.len() > MAX_UNITS {
            return None;
        }
        let next = self.faces.len();
        let face = self.faces.entry(file.to_string()).or_insert_with(|| Face { id: next, tokens: HashMap::new() });
        face.tokens.insert(text.to_string(), code);
        self.sequences.push(Sequence { face: face.id, token: code, units: units.into_boxed_slice() });
        Some(code)
    }
}

/// A callback sees one sequence, an empty slice for a continuation, or no
/// sequence for normal text. Single emoji do not use any table space.
pub(crate) fn lookup<T>(file: &str, code: u32, read: impl FnOnce(&[u16]) -> T) -> Option<T> {
    TABLE.with_borrow(|slot| {
        let table = slot.as_ref()?;
        if presentation(code) {
            return Some(read(char::from_u32(code)?.encode_utf16(&mut [0; 2])));
        }
        if !matches!(code, CONTINUE | WIDE_CONTINUE | 0xE800..=0xF7FF | 0x100000..=0x100FFF) {
            return None;
        }
        let face = table.faces.get(file)?;
        if matches!(code, CONTINUE | WIDE_CONTINUE) {
            return Some(read(&[]));
        }
        let index = code.checked_sub(if code < WIDE { BMP } else { WIDE })?;
        let seq = table.sequences.get(index as usize)?;
        // Stand-ins never cross faces, in particular into an icon font.
        (face.id == seq.face && seq.token as u32 == code).then(|| read(&seq.units))
    })
}

// One component, including text/emoji presentation and any modifier.
fn component(text: &str) -> Option<usize> {
    let c = text.chars().next()?;
    if !(presentation(c as u32) || symbol(c as u32)) {
        return None;
    }
    let mut end = c.len_utf8();
    if text[end..].starts_with(['\u{FE0E}', '\u{FE0F}']) {
        end += 3;
    }
    if modifier_base(c as u32) && text[end..].starts_with(|ch| ('\u{1F3FB}'..='\u{1F3FF}').contains(&ch)) {
        end += 4;
    }
    Some(end)
}

fn sequence(text: &str, c: char) -> usize {
    let single = c.len_utf8();
    let rest = &text[single..];
    if ('\u{1F1E6}'..='\u{1F1FF}').contains(&c) {
        return if rest.starts_with(|ch| ('\u{1F1E6}'..='\u{1F1FF}').contains(&ch)) { single + 4 } else { single };
    }
    let Some(mut end) = component(text) else { return single };
    if matches!(c, '#' | '*' | '0'..='9') {
        return if text[end..].starts_with('\u{20E3}') { end + 3 } else { single };
    }
    if c == '\u{1F3F4}' {
        let mut tag = end;
        while tag < 128 && text[tag..].starts_with(|ch| ('\u{E0020}'..='\u{E007E}').contains(&ch)) {
            tag += 4;
        }
        if tag > end && text[tag..].starts_with('\u{E007F}') {
            return tag + 4;
        }
    }
    while end < 192 && text[end..].starts_with('\u{200D}') {
        let Some(len) = component(&text[end + 3..]) else { break };
        end += 3 + len;
    }
    end
}

/// FrogLight's native shaper still consumes real text and a real font file. Only the
/// choice of face changes, before a run is shaped and measured.
pub(super) fn desktop_sequence(text: &str, c: char) -> (usize, bool) {
    let length = sequence(text, c);
    let emoji = (length > c.len_utf8() || presentation(c as u32)) && !text[..length].contains('\u{FE0E}');
    (length, emoji)
}

pub(crate) fn shaped(file: &str, text: &str) -> String {
    if text.is_ascii() || !super::may_shape(text) {
        return text.to_owned();
    }
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let end = sequence(rest, first);
        let part = &rest[..end];
        rest = &rest[end..];
        if end > first.len_utf8()
            && let Some(code) = TABLE.with_borrow_mut(|slot| slot.as_mut()?.intern(file, part, first))
        {
            result.push(code);
            result.extend(part.chars().skip(1).map(|c| if c.len_utf16() == 1 { '\u{F8FE}' } else { '\u{10FFFD}' }));
        } else {
            result.push_str(part);
        }
    }
    result
}

// Unicode 17 binary properties Emoji_Presentation, Emoji minus Emoji_Presentation,
// and Emoji_Modifier_Base, respectively. Text-default symbols require a selector
// or a sequence, so e.g. an unadorned heart or an ordinary digit remains text.
fn presentation(c: u32) -> bool {
    matches!(c, 0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653 | 0x267F)
        || matches!(c, 0x2693 | 0x26A1 | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA)
        || matches!(c, 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E)
        || matches!(c, 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55 | 0x1F004)
        || matches!(c, 0x1F0CF | 0x1F18E | 0x1F191..=0x1F19A | 0x1F1E6..=0x1F1FF | 0x1F201 | 0x1F21A | 0x1F22F | 0x1F232..=0x1F236)
        || matches!(c, 0x1F238..=0x1F23A | 0x1F250..=0x1F251 | 0x1F300..=0x1F320 | 0x1F32D..=0x1F335 | 0x1F337..=0x1F37C)
        || matches!(c, 0x1F37E..=0x1F393 | 0x1F3A0..=0x1F3CA | 0x1F3CF..=0x1F3D3 | 0x1F3E0..=0x1F3F0 | 0x1F3F4 | 0x1F3F8..=0x1F43E)
        || matches!(c, 0x1F440 | 0x1F442..=0x1F4FC | 0x1F4FF..=0x1F53D | 0x1F54B..=0x1F54E | 0x1F550..=0x1F567 | 0x1F57A)
        || matches!(c, 0x1F595..=0x1F596 | 0x1F5A4 | 0x1F5FB..=0x1F64F | 0x1F680..=0x1F6C5 | 0x1F6CC | 0x1F6D0..=0x1F6D2)
        || matches!(c, 0x1F6D5..=0x1F6D8 | 0x1F6DC..=0x1F6DF | 0x1F6EB..=0x1F6EC | 0x1F6F4..=0x1F6FC | 0x1F7E0..=0x1F7EB | 0x1F7F0)
        || matches!(c, 0x1F90C..=0x1F93A | 0x1F93C..=0x1F945 | 0x1F947..=0x1F9FF | 0x1FA70..=0x1FA7C | 0x1FA80..=0x1FA8A)
        || matches!(c, 0x1FA8E..=0x1FAC6 | 0x1FAC8 | 0x1FACD..=0x1FADC | 0x1FADF..=0x1FAEA | 0x1FAEF..=0x1FAF8)
}

fn symbol(c: u32) -> bool {
    matches!(c, 0x23 | 0x2A | 0x30..=0x39 | 0xA9 | 0xAE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x2199 | 0x21A9..=0x21AA)
        || matches!(c, 0x2328 | 0x23CF | 0x23ED..=0x23EF | 0x23F1..=0x23F2 | 0x23F8..=0x23FA | 0x24C2 | 0x25AA..=0x25AB | 0x25B6)
        || matches!(c, 0x25C0 | 0x25FB..=0x25FC | 0x2600..=0x2604 | 0x260E | 0x2611 | 0x2618 | 0x261D | 0x2620 | 0x2622..=0x2623)
        || matches!(c, 0x2626 | 0x262A | 0x262E..=0x262F | 0x2638..=0x263A | 0x2640 | 0x2642 | 0x265F..=0x2660 | 0x2663)
        || matches!(c, 0x2665..=0x2666 | 0x2668 | 0x267B | 0x267E | 0x2692 | 0x2694..=0x2697 | 0x2699 | 0x269B..=0x269C | 0x26A0)
        || matches!(c, 0x26A7 | 0x26B0..=0x26B1 | 0x26C8 | 0x26CF | 0x26D1 | 0x26D3 | 0x26E9 | 0x26F0..=0x26F1 | 0x26F4)
        || matches!(c, 0x26F7..=0x26F9 | 0x2702 | 0x2708..=0x2709 | 0x270C..=0x270D | 0x270F | 0x2712 | 0x2714 | 0x2716 | 0x271D)
        || matches!(c, 0x2721 | 0x2733..=0x2734 | 0x2744 | 0x2747 | 0x2763..=0x2764 | 0x27A1 | 0x2934..=0x2935 | 0x2B05..=0x2B07)
        || matches!(c, 0x3030 | 0x303D | 0x3297 | 0x3299 | 0x1F170..=0x1F171 | 0x1F17E..=0x1F17F | 0x1F202 | 0x1F237 | 0x1F321)
        || matches!(c, 0x1F324..=0x1F32C | 0x1F336 | 0x1F37D | 0x1F396..=0x1F397 | 0x1F399..=0x1F39B | 0x1F39E..=0x1F39F)
        || matches!(c, 0x1F3CB..=0x1F3CE | 0x1F3D4..=0x1F3DF | 0x1F3F3 | 0x1F3F5 | 0x1F3F7 | 0x1F43F | 0x1F441 | 0x1F4FD)
        || matches!(c, 0x1F549..=0x1F54A | 0x1F56F..=0x1F570 | 0x1F573..=0x1F579 | 0x1F587 | 0x1F58A..=0x1F58D | 0x1F590 | 0x1F5A5)
        || matches!(c, 0x1F5A8 | 0x1F5B1..=0x1F5B2 | 0x1F5BC | 0x1F5C2..=0x1F5C4 | 0x1F5D1..=0x1F5D3 | 0x1F5DC..=0x1F5DE | 0x1F5E1)
        || matches!(c, 0x1F5E3 | 0x1F5E8 | 0x1F5EF | 0x1F5F3 | 0x1F5FA | 0x1F6CB | 0x1F6CD..=0x1F6CF | 0x1F6E0..=0x1F6E5 | 0x1F6E9)
        || matches!(c, 0x1F6F0 | 0x1F6F3)
}

fn modifier_base(c: u32) -> bool {
    matches!(c, 0x261D | 0x26F9 | 0x270A..=0x270D | 0x1F385 | 0x1F3C2..=0x1F3C4 | 0x1F3C7 | 0x1F3CA..=0x1F3CC | 0x1F442..=0x1F443)
        || matches!(c, 0x1F446..=0x1F450 | 0x1F466..=0x1F478 | 0x1F47C | 0x1F481..=0x1F483 | 0x1F485..=0x1F487 | 0x1F48F | 0x1F491)
        || matches!(c, 0x1F4AA | 0x1F574..=0x1F575 | 0x1F57A | 0x1F590 | 0x1F595..=0x1F596 | 0x1F645..=0x1F647 | 0x1F64B..=0x1F64F)
        || matches!(c, 0x1F6A3 | 0x1F6B4..=0x1F6B6 | 0x1F6C0 | 0x1F6CC | 0x1F90C | 0x1F90F | 0x1F918..=0x1F91F | 0x1F926)
        || matches!(c, 0x1F930..=0x1F939 | 0x1F93C..=0x1F93E | 0x1F977 | 0x1F9B5..=0x1F9B6 | 0x1F9B8..=0x1F9B9 | 0x1F9BB)
        || matches!(c, 0x1F9CD..=0x1F9CF | 0x1F9D1..=0x1F9DD | 0x1FAC3..=0x1FAC5 | 0x1FAF0..=0x1FAF8)
}
