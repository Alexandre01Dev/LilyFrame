//! `-webkit-text-stroke` (Compatibility §3.2): a line along the outlines of a text's glyphs, half of it outside them, over their
//! fill or, as `paint-order` says, under it. Drawn by the host; it moves nothing.
use super::emphasis::{color_of, Kept};
use super::paint::{fade, try_color};
use super::Compilation;
use crate::computed::Computed;
use crate::node::{NodeId, TextStroke};
use crate::ui::{UiDisplay, UiFloat, UiLengthUnit, UiPosition};
use crate::validity::WIDE_KEYWORDS;
use std::rc::Rc;

const WIDTH: &str = "-webkit-text-stroke-width";
const COLOR: &str = "-webkit-text-stroke-color";

/// A width, its pixels (none for 0): a length, or a word, so many 48ths of an em (Edge 159).
fn width_of(value: &str, em: f64) -> Option<Kept> {
    let px = match value {
        "thin" => em / 48.0,
        "medium" => em / 16.0,
        "thick" => em * 5.0 / 48.0,
        _ => crate::values::length(value, false).filter(|l| l.unit == UiLengthUnit::Points && l.value >= 0.0)?.value,
    };
    Some((px > 0.0).then(|| px.to_string()))
}

impl Compilation {
    /// How thick an element's lines are, in pixels: as it says, or as its font does (`from-font`); None for a tenth of its size.
    pub(super) fn decoration_thickness_in(&self, c: &Computed) -> Option<f64> {
        if c.text_other.get("text-decoration-thickness").is_some_and(|said| said == "from-font") {
            return crate::site::underline_thickness(&self.face_of(c)).map(|share| share * c.font_size);
        }
        super::build::decoration_thickness_of(c)
    }

    /// The shorthand or one of its longhands, inherited.
    pub(super) fn apply_text_stroke(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str) {
        let longhands: &[&str] = match property {
            WIDTH => &[WIDTH],
            COLOR => &[COLOR],
            _ => &[WIDTH, COLOR],
        };
        let resolved = crate::values::resolve_math(&self.resolve_units(value, c.font_size, self.root_font_size, c));
        let value = if property == COLOR { value } else { resolved.trim() };
        let kept: Option<Vec<Kept>> = if WIDE_KEYWORDS.contains(&value) {
            Some(longhands.iter().map(|name| if value == "initial" { None } else { parent.text_other.get(*name).cloned() }).collect())
        } else {
            match property {
                WIDTH => width_of(value, c.font_size).map(|width| vec![width]),
                COLOR => color_of(value).map(|color| vec![color]),
                _ => {
                    // Each once at most, in either order; what is left out is initial.
                    let (mut width, mut color) = (None, None);
                    let words = super::paint::tokens(value);
                    let read = words.iter().all(|word| match width_of(word, c.font_size) {
                        Some(px) => width.replace(px).is_none(),
                        None => color_of(word).is_some_and(|said| color.replace(said).is_none()),
                    });
                    (read && !words.is_empty()).then(|| vec![width.flatten(), color.flatten()])
                }
            }
        };
        let Some(kept) = kept else {
            self.invalid(property, value);
            return;
        };
        for (name, kept) in longhands.iter().zip(kept) {
            if c.text_other.get(*name) == kept.as_ref() {
                continue;
            }
            let map = Rc::make_mut(&mut c.text_other);
            match kept {
                Some(kept) => map.insert(name.to_string(), kept),
                None => map.remove(*name),
            };
        }
    }
}

/// The stroke of an element's text, its colour before any opacity; None for none.
fn stroke_of(c: &Computed) -> Option<(f32, u32)> {
    let width: f32 = c.text_other.get(WIDTH)?.parse().ok()?;
    let color = c.text_other.get(COLOR).and_then(|color| try_color(color)).flatten().unwrap_or(c.color);
    Some((width, color)).filter(|(width, color)| *width > 0.0 && color & 0xFF != 0)
}

/// The colour of a line under or over the text that says none: its stroke's where it has one (Blink's
/// `ComputedStyle::VisitedDependentColor`).
pub(crate) fn line_color(c: &Computed) -> Option<u32> {
    stroke_of(c).map(|(_, color)| color)
}

impl Compilation {
    /// The insets of the lines an element draws on its text (`text-decoration-inset`): what is cut of the first text's, on its first
    /// line, and of the last's, on its last (`box-decoration-break: slice`), or given to them.
    pub(super) fn inset_lines(&mut self, node: NodeId, c: &Computed) {
        let Some(value) = c.decoration_inset.as_deref().filter(|_| c.own_lines() != [false; 3]) else { return };
        // (Pixels, and a share of the width of all its lines together: Edge 159.)
        let length = |word: &str| -> Option<[f64; 2]> {
            Some(match word {
                "auto" => [c.font_size / 20.0, 0.0],
                _ if word.contains('%') => match word.strip_suffix('%').and_then(|share| share.parse::<f64>().ok()) {
                    Some(share) => [0.0, share / 100.0],
                    None => crate::values::pixels_and_percent(word).map(|(px, share)| [px, share / 100.0])?,
                },
                _ => [super::build::font_length(word, c)?, 0.0],
            })
        };
        let words = crate::values::words(value);
        let Some(start) = words.first().and_then(|word| length(word)) else { return };
        let end = words.get(1).map_or(Some(start), |word| length(word)).unwrap_or(start);
        // (Its texts in their order: those of the boxes in its lines, not of a box laid out by itself.)
        let (mut texts, mut walk) = (Vec::new(), vec![node]);
        while let Some(id) = walk.pop() {
            let n = &self.tree[id];
            if n.text.is_some() {
                texts.push(id);
                continue;
            }
            let apart = id != node && (n.style.position != UiPosition::Static && n.style.position != UiPosition::Relative || n.style.float != UiFloat::None || !matches!(n.style.display, UiDisplay::Inline | UiDisplay::Contents | UiDisplay::Block));
            if !apart {
                walk.extend(n.children.iter().rev().copied());
            }
        }
        let (Some(&first), Some(&last)) = (texts.first(), texts.last()) else { return };
        // (The start of a right-to-left one is on its right.)
        let rtl = usize::from(c.direction == "rtl");
        // (`box-decoration-break: clone`: at both ends of each line, whichever text is there.)
        let each = c.multicol_flags & crate::ui::multicol_flags::DECORATION_CLONE != 0;
        let ends: Vec<(NodeId, usize, usize, [f64; 2])> = if each { texts } else { vec![first, last] }.into_iter().enumerate().flat_map(|(at, id)| {
            let [from, to] = [(id, 0, rtl, start), (id, 1, 1 - rtl, end)];
            [from, to].into_iter().enumerate().filter(move |(which, _)| each || *which == at).map(|(_, end)| end)
        }).collect();
        for (id, line, side, cut) in ends {
            let up = std::iter::successors(Some(id), |&n| self.tree[n].parent).position(|n| n == node).unwrap_or(0);
            let look = &mut self.tree[id].text_style;
            let mut inset = look.inset.as_deref().copied().unwrap_or_default();
            inset.cut[line][side] = cut.map(|part| part as f32);
            inset.up = up.min(255) as u8;
            inset.each = each;
            look.inset = Some(Box::new(inset));
        }
    }
}

/// The same as the text's leaf has it, faded as the text is.
pub(super) fn text_stroke_of(c: &Computed, opacity: f64) -> Option<Box<TextStroke>> {
    let (width, color) = stroke_of(c)?;
    let under = c.text_other.get("paint-order").is_some_and(|order| {
        let at = |name: &str| order.split_ascii_whitespace().position(|word| word == name);
        at("stroke").is_some_and(|stroke| at("fill").is_none_or(|fill| stroke < fill))
    });
    Some(Box::new(TextStroke { width, rgba: fade(color, opacity), under }))
}
