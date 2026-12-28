//! border-image (CSS Backgrounds 3 §6): its shorthand and its longhands read into the computed values, and the picture
//! an element's border is drawn with in place of its styles and colours (npm's rainbow bar, a 10 px top border under
//! `border-image: linear-gradient(...) 3`, was drawn black, its border's colour).

use super::build::FILL_MARKER;
use super::paint::{split_top_level, tokens};
use super::Compilation;
use crate::computed::{BorderImageValues, Computed};
use crate::node::{
    BorderImage, BorderImageLength, BORDER_IMAGE_REPEAT, BORDER_IMAGE_ROUND, BORDER_IMAGE_SPACE, BORDER_IMAGE_STRETCH,
};
use crate::number::parse_double;
use crate::ui::UiStyle;
use crate::validity::WIDE_KEYWORDS;
use std::collections::HashSet;
use std::rc::Rc;

/// What a list of lengths allows beside pixels.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    /// border-image-slice: numbers and percentages.
    Slice,
    /// border-image-width: numbers, lengths, percentages, auto.
    Width,
    /// border-image-outset: numbers and lengths.
    Outset,
}

/// One to four values as top, right, bottom, left (a missing one is its opposite's, or the first's).
fn four<T: Copy>(values: &[T]) -> Option<[T; 4]> {
    match *values {
        [a] => Some([a; 4]),
        [a, b] => Some([a, b, a, b]),
        [a, b, c] => Some([a, b, c, b]),
        [a, b, c, d] => Some([a, b, c, d]),
        _ => None,
    }
}

fn repeat_of(token: &str) -> Option<u8> {
    match token {
        "stretch" => Some(BORDER_IMAGE_STRETCH),
        "repeat" => Some(BORDER_IMAGE_REPEAT),
        "round" => Some(BORDER_IMAGE_ROUND),
        "space" => Some(BORDER_IMAGE_SPACE),
        _ => None,
    }
}

fn is_picture(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.starts_with("url(") || lower.contains("gradient(")
}

impl Compilation {
    /// `border-image`, its -webkit- alias or one of its longhands applied to the computed values.
    pub(crate) fn apply_border_image(&mut self, c: &mut Computed, parent: &Computed, property: &str, value: &str, cased: &str) {
        let shorthand = matches!(property, "border-image" | "-webkit-border-image");
        let wide = WIDE_KEYWORDS.contains(&value);
        if wide && shorthand {
            c.border_image = if value == "inherit" { parent.border_image.clone() } else { None };
            return;
        }
        let from = match (&parent.border_image, value) {
            (Some(p), "inherit") => p.as_ref().clone(),
            _ => BorderImageValues::default(),
        };
        let mut image = c.border_image.as_deref().cloned().unwrap_or_default();
        let read = match property {
            "border-image-source" => {
                image.source = if wide {
                    from.source
                } else {
                    Some(super::between::most_of(cased.trim()).to_string()).filter(|v| is_picture(v))
                };
                wide || value == "none" || image.source.is_some()
            }
            "border-image-slice" if wide => {
                (image.slice, image.fill) = (from.slice, from.fill);
                true
            }
            "border-image-width" if wide => {
                image.width = from.width;
                true
            }
            "border-image-outset" if wide => {
                image.outset = from.outset;
                true
            }
            "border-image-repeat" if wide => {
                image.repeat = from.repeat;
                true
            }
            "border-image-slice" => {
                image.fill = false;
                self.border_image_slice(value, &mut image, c)
            }
            "border-image-width" => self.border_image_lengths(value, Of::Width, c).map(|v| image.width = v).is_some(),
            "border-image-outset" => self.border_image_lengths(value, Of::Outset, c).map(|v| image.outset = v).is_some(),
            "border-image-repeat" => {
                let words: Option<Vec<u8>> = tokens(value).iter().map(|t| repeat_of(t)).collect();
                match words.as_deref() {
                    Some([one]) => image.repeat = [*one; 2],
                    Some([across, down]) => image.repeat = [*across, *down],
                    _ => {}
                }
                words.is_some_and(|w| matches!(w.len(), 1 | 2))
            }
            _ => match self.border_image_shorthand(cased, c) {
                Some(mut read) => {
                    // The prefixed property draws its middle, as Chromium keeps it.
                    read.fill |= property == "-webkit-border-image";
                    image = read;
                    true
                }
                None => false,
            },
        };
        if read {
            c.border_image = (image != BorderImageValues::default()).then(|| Rc::new(image));
        } else {
            self.invalid(property, value);
        }
    }

    /// `<source> || <slice> [ / <width>? [ / <outset> ]? ]? || <repeat>`, in any order.
    fn border_image_shorthand(&mut self, value: &str, c: &Computed) -> Option<BorderImageValues> {
        let mut image = BorderImageValues::default();
        let (mut slice, mut repeats): (Vec<String>, Vec<u8>) = (Vec::new(), Vec::new());
        // Between slashes: the slices, the widths, the outsets; the picture and the repeats before or after them.
        let parts = split_top_level(value, '/');
        if parts.len() > 3 {
            return None;
        }
        let mut lists: [Vec<String>; 2] = Default::default();
        for (i, part) in parts.iter().enumerate() {
            for token in tokens(part) {
                let lower = token.to_ascii_lowercase();
                if is_picture(&token) {
                    if image.source.is_some() {
                        return None;
                    }
                    image.source = Some(token);
                } else if lower == "none" {
                    continue;
                } else if let Some(repeat) = repeat_of(&lower) {
                    repeats.push(repeat);
                } else if i == 0 {
                    slice.push(lower);
                } else {
                    lists[i - 1].push(lower);
                }
            }
        }
        if !slice.is_empty() && !self.border_image_slice(&slice.join(" "), &mut image, c) || slice.is_empty() && parts.len() > 1 {
            return None;
        }
        if !lists[0].is_empty() {
            image.width = self.border_image_lengths(&lists[0].join(" "), Of::Width, c)?;
        }
        if !lists[1].is_empty() {
            image.outset = self.border_image_lengths(&lists[1].join(" "), Of::Outset, c)?;
        }
        image.repeat = match repeats[..] {
            [] => image.repeat,
            [one] => [one; 2],
            [across, down] => [across, down],
            _ => return None,
        };
        Some(image)
    }

    /// border-image-slice: one to four numbers or percentages, and `fill`.
    fn border_image_slice(&mut self, value: &str, image: &mut BorderImageValues, c: &Computed) -> bool {
        let all = tokens(value);
        let sides: Vec<&str> = all.iter().map(String::as_str).filter(|t| *t != "fill").collect();
        image.fill = sides.len() < all.len();
        match self.border_image_lengths(&sides.join(" "), Of::Slice, c) {
            Some(slice) => image.slice = slice,
            None => return false,
        }
        true
    }

    fn border_image_lengths(&mut self, value: &str, of: Of, c: &Computed) -> Option<[BorderImageLength; 4]> {
        let mut sides = Vec::new();
        for token in tokens(value) {
            let side = if token == "auto" {
                (of == Of::Width).then_some(BorderImageLength::Auto)
            } else if let Some(number) = parse_double(&token) {
                Some(BorderImageLength::Number(number as f32))
            } else {
                let px = self.units(&token, c);
                if let Some(percent) = px.strip_suffix('%').and_then(parse_double) {
                    (of != Of::Outset).then_some(BorderImageLength::Percent(percent as f32))
                } else {
                    px.strip_suffix("px").and_then(parse_double).filter(|_| of != Of::Slice).map(|v| BorderImageLength::Px(v as f32))
                }
            }?;
            let value = match side {
                BorderImageLength::Auto => 0.0,
                BorderImageLength::Number(v) | BorderImageLength::Px(v) | BorderImageLength::Percent(v) => v,
            };
            if !(value >= 0.0 && value.is_finite()) {
                return None;
            }
            sides.push(side);
        }
        four(&sides)
    }

    /// The picture an element's border is drawn with (None: its styles and colours). They stay on the node, for a picture
    /// that is not there; the core paints the border whatever they are: `border: 4px solid transparent` under a
    /// border-image is how most pages write one, and the core draws no border in a transparent colour.
    pub(crate) fn border_image_of(&mut self, c: &Computed, s: &mut UiStyle, paint: &mut HashSet<String>) -> Option<BorderImage> {
        let values = c.border_image.clone()?;
        let source = values.source.clone()?;
        let mut image = self.layer_image(&source, c, paint)?;
        image.alpha = if c.visible { c.group_opacity() } else { 0.0 };
        if s.border_rgba & 0xFF == 0 && image.alpha > 0.0 {
            s.border_rgba = FILL_MARKER;
        }
        Some(BorderImage {
            image,
            slice: values.slice,
            fill: values.fill,
            width: values.width,
            outset: values.outset,
            repeat: values.repeat,
        })
    }
}
