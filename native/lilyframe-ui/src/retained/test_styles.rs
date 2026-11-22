//! Test-only adapter: the fixed boxes of the document before flexbox, written as flexbox styles.
//!
//! A `Fixed` box has exactly its size (border box, `flex-shrink: 0`, `align-items: flex-start`, so
//! nothing shrinks or stretches), and its children are placed from its padding edge with `gap`
//! between them, along its direction. Whenever the children fit, this is exactly the old fixed-box
//! layout, so the transaction, identity, revision, display-list and pointer tests written for it
//! keep their expectations. What differs is what the old model refused: a child that overflows its
//! parent is laid out (and may be hit) instead of being a `GeometryLimit`.

use super::{Style, StylePatch, fields};
use crate::flex::{self, Align, BoxSizing, EdgeLengths, FlexDirection, Length};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fixed {
    pub width: f64,
    pub height: f64,
    pub padding: f64,
    pub gap: f64,
    pub direction: Direction,
    pub rgba: u32,
}

/// A fixed box of `width` by `height`, no padding or gap, in a row, with a test color.
pub(crate) fn style(width: f64, height: f64) -> Fixed {
    Fixed {
        width,
        height,
        padding: 0.0,
        gap: 0.0,
        direction: Direction::Row,
        rgba: 0x1122_3344,
    }
}

impl Fixed {
    /// The same box for the stateless fixed-box layout (`crate::layout`), the document's former oracle.
    pub(crate) fn as_node(self, parent_index: u32) -> crate::UiNode {
        crate::UiNode {
            parent_index,
            direction: match self.direction {
                Direction::Row => crate::ROW,
                Direction::Column => crate::COLUMN,
            },
            width: self.width,
            height: self.height,
            padding: self.padding,
            gap: self.gap,
            rgba: self.rgba,
            reserved: 0,
        }
    }
}

fn direction(direction: Direction) -> FlexDirection {
    match direction {
        Direction::Row => FlexDirection::Row,
        Direction::Column => FlexDirection::Column,
    }
}

impl From<Fixed> for Style {
    fn from(fixed: Fixed) -> Style {
        Style {
            layout: flex::Style {
                width: Length::Points(fixed.width),
                height: Length::Points(fixed.height),
                padding: EdgeLengths::all(Length::Points(fixed.padding)),
                row_gap: Length::Points(fixed.gap),
                column_gap: Length::Points(fixed.gap),
                direction: direction(fixed.direction),
                box_sizing: BoxSizing::BorderBox,
                shrink: 0.0,
                align_items: Align::FlexStart,
                ..flex::Style::DEFAULT
            },
            rgba: fixed.rgba,
            content: None,
            ..Style::default()
        }
        .canonicalized()
    }
}

/// The old field-wise patch of a fixed box.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Patch {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub padding: Option<f64>,
    pub gap: Option<f64>,
    pub direction: Option<Direction>,
    pub rgba: Option<u32>,
}

impl From<Patch> for StylePatch {
    fn from(patch: Patch) -> StylePatch {
        let mut result = StylePatch::default();
        let layout = &mut result.style.layout;
        if let Some(value) = patch.width {
            result.fields |= fields::WIDTH;
            layout.width = Length::Points(value);
        }
        if let Some(value) = patch.height {
            result.fields |= fields::HEIGHT;
            layout.height = Length::Points(value);
        }
        if let Some(value) = patch.padding {
            result.fields |= fields::PADDING;
            layout.padding = EdgeLengths::all(Length::Points(value));
        }
        if let Some(value) = patch.gap {
            result.fields |= fields::ROW_GAP | fields::COLUMN_GAP;
            layout.row_gap = Length::Points(value);
            layout.column_gap = Length::Points(value);
        }
        if let Some(value) = patch.direction {
            result.fields |= fields::DIRECTION;
            layout.direction = direction(value);
        }
        if let Some(value) = patch.rgba {
            result.fields |= fields::RGBA;
            result.style.rgba = value;
        }
        result
    }
}
