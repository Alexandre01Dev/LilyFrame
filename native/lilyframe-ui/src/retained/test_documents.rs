//! Test-only builders of small documents (the accessibility, tree walks', focus, input and layout tests): a font of 8 px
//! glyphs, boxes of a fixed size, labels and text leaves appended to a batch's text, and the document a batch of inserts
//! builds, with that font and text or of boxes alone.

use std::sync::Arc;

use super::{Label, Mutation, NodeId, NodeRef, Role, Style, Text, UiDocument};
use crate::flex::{self, Align, BoxSizing, Length};
use crate::text::{Font, FontMetrics, TextStyle};

/// A font of 16 px whose printable ASCII glyphs are 8 px wide.
pub(crate) fn font() -> Arc<Font> {
    let glyphs: Vec<(u32, f64)> = (32u32..127).map(|c| (c, 8.0)).collect();
    let metrics = FontMetrics {
        x_height: 0.0,
        cap_height: 0.0,
        pixel_size: 16.0,
        ascent: 12.0,
        descent: -4.0,
        line_gap: 2.0,
        missing_advance: 0.0,
    };
    Arc::new(Font::new(metrics, &glyphs).unwrap())
}

/// A box of exactly `width` by `height` (border box, no shrinking, its items at the start).
pub(crate) fn sized(width: f64, height: f64) -> Style {
    Style {
        layout: flex::Style {
            width: Length::Points(width),
            height: Length::Points(height),
            shrink: 0.0,
            box_sizing: BoxSizing::BorderBox,
            align_items: Align::FlexStart,
            ..flex::Style::DEFAULT
        },
        ..Style::default()
    }
}

/// A box of 80 by 20 with `role`.
pub(crate) fn with_role(role: Role) -> Style {
    Style {
        role,
        ..sized(80.0, 20.0)
    }
}

/// Appends `string` to the batch's text and returns its label.
pub(crate) fn label(text: &mut String, string: &str) -> Option<Label> {
    let start = text.len() as u32;
    text.push_str(string);
    Some(Label {
        start,
        length: string.len() as u32,
    })
}

/// A text leaf of `string`.
pub(crate) fn words(text: &mut String, string: &str) -> Style {
    let start = text.len() as u32;
    text.push_str(string);
    Style {
        text: Some(Text {
            font: 1,
            style: TextStyle {
                orientation: crate::text::TextOrientation::Mixed,
                combine_upright: false,
                autospace: false,
                hollow: false,
                fit: crate::text::TextFit::NONE,
                hyphen: crate::text::Hyphen::DASH,
                font_size: 16.0,
                line_height: crate::text::LineHeight::Normal,
                letter_spacing: 0.0,
                word_spacing: 0.0,
                indent: crate::text::TextIndent::NONE,
                kerning: crate::text::FontKerning::Auto,
                wrap: crate::text::TextWrap::NORMAL,
                bidi: crate::text::UnicodeBidi::Normal,
                white_space: crate::text::WhiteSpace::Normal,
                align: crate::text::TextAlign::Start,
                align_last: Default::default(),
                justify: Default::default(),
            },
            start,
            length: string.len() as u32,
        }),
        ..Style::default()
    }
}

/// An insert as the last child of the `parent`-th node inserted by the batch (the root for None).
pub(crate) fn insert(parent: Option<usize>, style: Style) -> Mutation {
    Mutation::Insert {
        parent: parent.map(NodeRef::Inserted),
        before: None,
        style,
    }
}

/// A document with `font` as font 1, after the batch: and the nodes it inserted, in order.
pub(crate) fn build(operations: &[Mutation], text: &str) -> (UiDocument, Vec<NodeId>) {
    let mut document = UiDocument::new().unwrap();
    document.add_font(font()).unwrap();
    let ids = document
        .apply_batch_text(0, operations, text, None)
        .unwrap()
        .inserted_ids
        .into_iter()
        .map(Option::unwrap)
        .collect();
    (document, ids)
}

/// The document a batch of inserts builds, of boxes alone (no font, no text): it and the inserted nodes' identifiers.
pub(crate) fn build_boxes(operations: &[Mutation]) -> (UiDocument, Vec<NodeId>) {
    let mut document = UiDocument::new().unwrap();
    let ids = document
        .apply_batch(0, operations)
        .unwrap()
        .inserted_ids
        .into_iter()
        .map(Option::unwrap)
        .collect();
    (document, ids)
}
