//! CSS Scroll Snap 1: what a scroll container and the boxes in it declare of it, computed to their physical sides. The
//! host scrolls: it finds where a container comes to rest once the page is laid out.
use crate::computed::Computed;
use crate::node::{ScrollSnap, SnapAlign};
use crate::ui::UiLengthUnit;
use crate::values::{box_length, logical_to_physical_in, words};

/// Whether a property is one of scroll snapping's.
pub(super) fn is_snap(property: &str) -> bool {
    property.starts_with("scroll-snap-") || property.starts_with("scroll-margin") || property.starts_with("scroll-padding")
}

/// The sides (left, top, right, bottom) a scroll-margin or scroll-padding property names in the element's writing mode, in
/// the order its values go to them (one value: to each of its sides).
fn sides(c: &Computed, property: &str) -> Option<Vec<usize>> {
    let (kind, side) = property.strip_prefix("scroll-")?.split_once('-').unwrap_or((property.strip_prefix("scroll-")?, ""));
    if side.is_empty() {
        return Some(vec![1, 2, 3, 0]);
    }
    let one = |side: &str| {
        let physical = logical_to_physical_in(&format!("{kind}-{side}"), &c.writing_mode, &c.direction);
        ["left", "top", "right", "bottom"].iter().position(|s| physical.strip_prefix(kind).and_then(|p| p.strip_prefix('-')) == Some(s))
    };
    match side {
        "block" | "inline" => Some(vec![one(&format!("{side}-start"))?, one(&format!("{side}-end"))?]),
        _ => Some(vec![one(side)?]),
    }
}

/// A valid value of one of these properties applied, its lengths in pixels; false when it is none.
pub(super) fn apply(c: &mut Computed, property: &str, value: &str) -> bool {
    let words = words(value);
    let mut snap = c.motion.as_ref().and_then(|m| m.snap.clone()).unwrap_or_default();
    match property {
        "scroll-snap-type" => {
            let vertical = !matches!(c.writing_mode.as_str(), "horizontal-tb" | "lr" | "lr-tb" | "rl" | "rl-tb");
            snap.axes = match words.first().copied() {
                Some("none") if words.len() == 1 => [false; 2],
                Some("x") => [true, false],
                Some("y") => [false, true],
                Some("both") => [true; 2],
                Some("inline") => [!vertical, vertical],
                Some("block") => [vertical, !vertical],
                _ => return false,
            };
            snap.mandatory = match words.get(1..) {
                Some(["mandatory"]) => true,
                Some([] | ["proximity"]) => false,
                _ => return false,
            };
        }
        "scroll-snap-align" => {
            let one = |word: &str| match word {
                "none" => Some(SnapAlign::None),
                "start" => Some(SnapAlign::Start),
                "end" => Some(SnapAlign::End),
                "center" => Some(SnapAlign::Center),
                _ => None,
            };
            let ([block] | [block, _]) = words[..] else { return false };
            let (Some(block), Some(inline)) = (one(block), one(words[words.len() - 1])) else { return false };
            snap.align = [block, inline];
        }
        "scroll-snap-stop" => {
            snap.always = value == "always";
            if !matches!(value, "normal" | "always") {
                return false;
            }
        }
        _ => {
            let Some(sides) = sides(c, property) else { return false };
            if words.is_empty() || words.len() > sides.len() {
                return false;
            }
            let padding = property.starts_with("scroll-padding");
            for (i, side) in sides.iter().enumerate() {
                // (Of four sides: the bottom takes the top's value, the left the right's or the top's.)
                let word = words.get(i).or_else(|| words.get(i.wrapping_sub(2))).unwrap_or(&words[0]);
                let Some(length) = box_length(word, padding) else { return false };
                let parts = match length.unit {
                    UiLengthUnit::Auto => [0.0; 2],
                    UiLengthUnit::Points => [length.value, 0.0],
                    UiLengthUnit::Percent => [0.0, length.value],
                    UiLengthUnit::Calc => [length.value, f32::from_bits(length.reserved) as f64],
                    _ => return false,
                };
                if padding {
                    if length.value < 0.0 && length.unit != UiLengthUnit::Calc {
                        return false;
                    }
                    snap.padding[*side] = parts;
                } else if parts[1] == 0.0 {
                    snap.margin[*side] = parts[0];
                } else {
                    return false;
                }
            }
        }
    }
    keep(c, *snap);
    true
}

/// One of these properties as the element `source` has it (`inherit`, or `initial` of the initial values).
pub(super) fn copy(c: &mut Computed, source: &Computed, property: &str) -> bool {
    let from = source.motion.as_ref().and_then(|m| m.snap.clone()).unwrap_or_default();
    let mut snap = c.motion.as_ref().and_then(|m| m.snap.clone()).unwrap_or_default();
    match property {
        "scroll-snap-type" => (snap.axes, snap.mandatory) = (from.axes, from.mandatory),
        "scroll-snap-align" => snap.align = from.align,
        "scroll-snap-stop" => snap.always = from.always,
        _ => {
            let Some(sides) = sides(c, property) else { return false };
            for side in sides {
                if property.starts_with("scroll-padding") {
                    snap.padding[side] = from.padding[side];
                } else {
                    snap.margin[side] = from.margin[side];
                }
            }
        }
    }
    keep(c, *snap);
    true
}

fn keep(c: &mut Computed, snap: ScrollSnap) {
    let own = (snap != ScrollSnap::default()).then(|| Box::new(snap));
    if own.is_some() || c.motion.as_ref().is_some_and(|m| m.snap.is_some()) {
        c.with_motion(|m| m.snap = own);
    }
}

/// What the host snaps by (record SCROLL_SNAP): none for a box that neither snaps what it scrolls nor is snapped to.
pub(super) fn snap_of(c: &Computed) -> Option<Box<ScrollSnap>> {
    let snap = c.motion.as_ref()?.snap.as_ref()?;
    (snap.axes != [false; 2] || snap.align != [SnapAlign::None; 2]).then(|| snap.clone())
}
